//! Search: iterative deepening alpha-beta with a transposition table, null-move
//! pruning, late-move reductions, killer moves, the history heuristic, MVV-LVA
//! move ordering, check extensions, futility pruning, aspiration windows and a
//! quiescence search with SEE pruning.
//!
//! Everything here is written from first principles (classic alpha-beta
//! textbook material); no code from other engines is referenced.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::eval::evaluate_for_side;
use crate::position::Position;
use crate::types::*;

/// Score reported for mating the opponent (adjusted by ply when reported).
pub const MATE: i32 = 32_000;
/// Scores with |score| >= MATE_BOUND are mate scores; TT cutoffs and the
/// null-move prune are skipped for them to avoid horizon effects.
const MATE_BOUND: i32 = MATE - 1_000;
/// A value that is always larger than any real score.
const INF: i32 = MATE + 1_000;

/// Maximum search depth in plies (guards against infinite check chains).
const MAX_PLY: usize = 96;

const TT_BITS: usize = 20;
const TT_SIZE: usize = 1 << TT_BITS;
const TT_MASK: u64 = (TT_SIZE as u64) - 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TtFlag {
    /// The stored score is exact for this position.
    Exact,
    /// The stored score is a lower bound (failed high).
    Lower,
    /// The stored score is an upper bound (failed low).
    Upper,
}

#[derive(Clone, Copy)]
struct TtEntry {
    /// Zobrist key of the stored position; 0 marks an empty slot.
    key: u64,
    score: i32,
    depth: i32,
    flag: TtFlag,
    best: Move,
}

impl TtEntry {
    const EMPTY: TtEntry = TtEntry {
        key: 0,
        score: 0,
        depth: 0,
        flag: TtFlag::Exact,
        best: Move(0),
    };
}

/// Options parsed from a UCI `go` command.
#[derive(Default, Clone)]
pub struct GoOptions {
    pub movetime: Option<u64>,
    pub wtime: Option<u64>,
    pub btime: Option<u64>,
    pub winc: u64,
    pub binc: u64,
    pub depth: Option<u32>,
    pub infinite: bool,
}

/// Result of one completed `go` (or an aborted one, with partial data).
#[derive(Clone)]
pub struct SearchResult {
    pub best_move: Move,
    pub score: i32,
    pub depth: u32,
    pub nodes: u64,
    pub time_ms: u64,
    pub pv: Vec<Move>,
}

pub struct Searcher {
    tt: Vec<TtEntry>,
    killers: [[Move; 2]; MAX_PLY],
    history: [[i32; 64]; 64],
    nodes: u64,
    start: Instant,
    budget_ms: u64,
    stop: Arc<AtomicBool>,
    root_best: Move,
    aborted: bool,
}

impl Searcher {
    pub fn new() -> Searcher {
        Searcher {
            tt: vec![TtEntry::EMPTY; TT_SIZE],
            killers: [[Move(0); 2]; MAX_PLY],
            history: [[0; 64]; 64],
            nodes: 0,
            start: Instant::now(),
            budget_ms: 0,
            stop: Arc::new(AtomicBool::new(false)),
            root_best: Move(0),
            aborted: false,
        }
    }

    /// Handle the UCI main thread can use to signal this search to stop.
    pub fn stop_handle(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    /// Reset everything (used for `ucinewgame`).
    pub fn clear(&mut self) {
        for e in self.tt.iter_mut() {
            *e = TtEntry::EMPTY;
        }
        for k in self.killers.iter_mut() {
            *k = [Move(0); 2];
        }
        for h in self.history.iter_mut() {
            *h = [0; 64];
        }
        self.nodes = 0;
        self.root_best = Move(0);
        self.aborted = false;
        self.stop.store(false, Ordering::Relaxed);
    }

    fn compute_budget(opts: &GoOptions, side: u8) -> u64 {
        if opts.infinite {
            return 0;
        }
        if let Some(mt) = opts.movetime {
            return mt.max(1);
        }
        let (remaining, inc) = if side == WHITE {
            (opts.wtime, opts.winc)
        } else {
            (opts.btime, opts.binc)
        };
        match remaining {
            Some(rt) => {
                // Classic simple allocation: think 1/30 of the remaining time
                // plus the increment, but never run past the clock.
                let think = rt / 30 + inc;
                think.min(rt.saturating_sub(100)).max(1)
            }
            None => 0, // no time control: search to the depth cap
        }
    }

    /// Run an iterative-deepening search and return the result.
    pub fn go(&mut self, pos: &mut Position, opts: &GoOptions, verbose: bool) -> SearchResult {
        self.stop.store(false, Ordering::Relaxed);
        self.aborted = false;
        self.nodes = 0;
        self.root_best = Move(0);
        self.start = Instant::now();
        self.budget_ms = Self::compute_budget(opts, pos.side);

        let legal = pos.generate_legal_moves();
        if legal.is_empty() {
            // Checkmate or stalemate right away.
            let score = if pos.in_check(pos.side) {
                -MATE
            } else {
                0
            };
            return SearchResult {
                best_move: Move(0),
                score,
                depth: 0,
                nodes: 0,
                time_ms: 0,
                pv: Vec::new(),
            };
        }

        let max_depth = opts.depth.map(|d| d as i32).unwrap_or(64);

        let mut best = SearchResult {
            best_move: legal[0],
            score: 0,
            depth: 0,
            nodes: 0,
            time_ms: 0,
            pv: Vec::new(),
        };
        let mut aspiration: Option<i32> = None;

        let mut depth = 1i32;
        while depth <= max_depth {
            // Aspiration windows around the previous iteration's score.
            let (mut alpha, mut beta) = (-INF, INF);
            if depth >= 5 {
                if let Some(prev) = aspiration {
                    if prev.abs() < MATE_BOUND {
                        alpha = (prev - 40).max(-INF);
                        beta = (prev + 40).min(INF);
                    }
                }
            }

            let mut score;
            loop {
                score = self.pv_search(pos, depth, alpha, beta, 0);
                if self.stop.load(Ordering::Relaxed) {
                    self.aborted = true;
                    break;
                }
                if score <= alpha {
                    // Failed low: widen and re-search.
                    alpha = (alpha - 100).max(-INF);
                    continue;
                }
                if score >= beta {
                    // Failed high: widen and re-search.
                    beta = (beta + 100).min(INF);
                    continue;
                }
                break;
            }
            if self.aborted {
                break;
            }

            best.score = score;
            best.depth = depth as u32;
            best.best_move = if self.root_best != Move(0) {
                self.root_best
            } else {
                legal[0]
            };
            best.nodes = self.nodes;
            best.time_ms = self.start.elapsed().as_millis() as u64;
            best.pv = self.collect_pv(pos, 12);
            aspiration = Some(score);

            if verbose {
                self.print_info(&best);
            }

            // A forced mate was found: no point searching further.
            if score.abs() >= MATE_BOUND {
                break;
            }
            if self.budget_ms > 0 && best.time_ms >= self.budget_ms {
                break;
            }
            depth += 1;
        }

        if self.root_best != Move(0) {
            best.best_move = self.root_best;
        }
        best.nodes = self.nodes;
        best.time_ms = self.start.elapsed().as_millis() as u64;
        best
    }

    fn print_info(&self, r: &SearchResult) {
        let nps = if r.time_ms > 0 {
            r.nodes * 1000 / r.time_ms
        } else {
            r.nodes.saturating_mul(1000)
        };
        let score_str = if r.score.abs() >= MATE_BOUND {
            let moves_to_mate = (MATE - r.score.abs() + 1) / 2;
            if r.score > 0 {
                format!("mate {}", moves_to_mate)
            } else {
                format!("mate -{}", moves_to_mate)
            }
        } else {
            format!("cp {}", r.score)
        };
        let pv_str: Vec<String> = r.pv.iter().map(|m| move_to_uci(*m)).collect();
        println!(
            "info depth {} score {} nodes {} time {} nps {} pv {}",
            r.depth,
            score_str,
            r.nodes,
            r.time_ms,
            nps,
            pv_str.join(" ")
        );
    }

    /// Walk the TT from the root position and collect a principal variation.
    /// TT moves are validated (they can be stale) and the walk stops on a
    /// repetition or the fifty-move rule.
    fn collect_pv(&self, pos: &Position, max: usize) -> Vec<Move> {
        let mut pv = Vec::new();
        let mut scratch = pos.clone();
        let mut key = pos.key;
        for _ in 0..max {
            let idx = (key as usize) & (TT_SIZE - 1);
            let entry = self.tt[idx];
            if entry.key != key || entry.best == Move(0) {
                break;
            }
            let m = entry.best;
            let undo = scratch.make_move(m);
            if scratch.in_check(other(scratch.side)) {
                // Illegal TT move (stale entry): stop here.
                scratch.unmake_move(m, undo);
                break;
            }
            pv.push(m);
            key = scratch.key;
            if scratch.is_repetition() || scratch.is_fifty_move() {
                break;
            }
        }
        pv
    }

    fn time_up(&self) -> bool {
        if self.stop.load(Ordering::Relaxed) {
            return true;
        }
        if self.budget_ms > 0 && self.start.elapsed().as_millis() as u64 >= self.budget_ms {
            self.stop.store(true, Ordering::Relaxed);
            return true;
        }
        false
    }

    /// Main alpha-beta recursion (fail-soft). Returns a side-relative score.
    fn pv_search(
        &mut self,
        pos: &mut Position,
        mut depth: i32,
        mut alpha: i32,
        mut beta: i32,
        ply: usize,
    ) -> i32 {
        self.nodes += 1;
        if (self.nodes & 4095) == 0 && self.time_up() {
            return 0;
        }
        if ply >= MAX_PLY {
            return evaluate_for_side(pos);
        }

        // Draw detection (the root is handled by the caller).
        if ply > 0 && (pos.is_repetition() || pos.is_fifty_move()) {
            return 0;
        }

        let in_check = pos.in_check(pos.side);
        if in_check {
            depth += 1; // check extension
        }

        if depth <= 0 {
            if in_check {
                // Never quiescence-search a position in check: at least
                // search the check evasions one ply deep.
                return self.pv_search(pos, 1, alpha, beta, ply);
            }
            return self.quiescence(pos, alpha, beta, ply);
        }

        // Transposition table probe.
        let idx = (pos.key as usize) & (TT_MASK as usize);
        let entry = self.tt[idx];
        let mut tt_move = Move(0);
        if entry.key == pos.key {
            tt_move = entry.best;
            if entry.depth >= depth && entry.score.abs() < MATE_BOUND {
                match entry.flag {
                    TtFlag::Exact => return entry.score,
                    TtFlag::Lower => {
                        if entry.score > alpha {
                            alpha = entry.score;
                            if alpha >= beta {
                                return entry.score;
                            }
                        }
                    }
                    TtFlag::Upper => {
                        if entry.score < beta {
                            beta = entry.score;
                            if alpha >= beta {
                                return entry.score;
                            }
                        }
                    }
                }
            }
        }

        // Mate distance pruning: at this ply no score outside
        // [-(MATE - ply), MATE - ply] is achievable, and the window can be
        // clamped without changing the outcome of the parent's decision.
        let mp = MATE - ply as i32;
        if alpha >= mp {
            return alpha;
        }
        if beta <= -mp {
            return beta;
        }

        let pv_node = beta - alpha > 1;

        // Null-move pruning (Zugzwang-ignored; guarded so it cannot fire in
        // check, against a mate score, or with only pawns left).
        if !in_check && depth >= 3 && beta < MATE_BOUND && Self::has_non_pawn_material(pos, pos.side)
        {
            let r = 2 + depth / 4;
            let null_depth = (depth - 1 - r).max(1);
            let undo = pos.make_null();
            let score = -self.pv_search(pos, null_depth, -beta, -beta + 1, ply + 1);
            pos.unmake_null(undo);
            if self.time_up() {
                return 0;
            }
            if score >= beta {
                return score;
            }
        }

        let alpha_orig = alpha;
        let beta_orig = beta;

        let mut moves = pos.generate_legal_moves();
        if moves.is_empty() {
            // Checkmate or stalemate.
            return if in_check {
                -(MATE - ply as i32)
            } else {
                0
            };
        }
        self.order_moves(&mut moves, pos, tt_move, ply);

        let stand = evaluate_for_side(pos);
        let futility = !pv_node && !in_check && depth <= 5;
        let futility_margin = 120 + 60 * depth;

        let mut best_score = -INF;
        let mut best_move = Move(0);
        let mut searched = 0u32;

        for &m in moves.iter() {
            let from = m.from();
            let to = m.to();
            let mover = pos.board[from as usize];
            let victim = pos.board[to as usize];
            let is_ep = victim == EMPTY && m.special() && piece_type(mover) == PAWN;
            let is_promo = m.promo() != 0;
            let is_tactical = victim != EMPTY || is_ep || is_promo;

            // Futility: skip quiet moves that cannot plausibly reach alpha.
            if futility && !is_tactical && stand + futility_margin < alpha {
                continue;
            }

            // Late move reduction: quiet late moves are searched shallowly
            // first and re-searched at full depth if they beat alpha.
            let mut reduction = 0;
            if !pv_node && searched >= 2 && depth >= 3 && !is_tactical && !in_check && m != tt_move
            {
                reduction = 1;
                if searched >= 5 && depth >= 5 {
                    reduction = 2;
                }
            }

            let undo = pos.make_move(m);
            let mut score;
            if searched == 0 {
                score = -self.pv_search(pos, depth - 1, -beta, -alpha, ply + 1);
            } else if reduction > 0 {
                score = -self.pv_search(pos, depth - 1 - reduction, -alpha - 1, -alpha, ply + 1);
                if score > alpha {
                    score = -self.pv_search(pos, depth - 1, -beta, -alpha, ply + 1);
                }
            } else {
                // PVS: null-window search first, full re-search if it beats
                // alpha.
                score = -self.pv_search(pos, depth - 1, -alpha - 1, -alpha, ply + 1);
                if score > alpha {
                    score = -self.pv_search(pos, depth - 1, -beta, -alpha, ply + 1);
                }
            }
            pos.unmake_move(m, undo);

            if self.time_up() {
                break;
            }

            if score > best_score {
                best_score = score;
                best_move = m;
                if score > alpha {
                    alpha = score;
                    if score >= beta {
                        // Beta cutoff: remember quiet moves via killers and
                        // the history table.
                        if !is_tactical {
                            if self.killers[ply][0] != m {
                                self.killers[ply][1] = self.killers[ply][0];
                                self.killers[ply][0] = m;
                            }
                            let h = &mut self.history[from as usize][to as usize];
                            *h += depth * depth;
                            if *h > 1 << 20 {
                                *h >>= 1;
                            }
                        }
                        break;
                    }
                }
            }
            searched += 1;
        }

        if self.time_up() {
            // Interrupted: do not store an incomplete node in the TT.
            return best_score;
        }

        if best_move == Move(0) {
            // Nothing was searched: either futility pruned every move (the
            // node fails low) or there were no moves at all (mate/stalemate,
            // though generate_legal_moves should have caught that earlier).
            if in_check {
                return -(MATE - ply as i32);
            }
            return stand;
        }

        if ply == 0 {
            self.root_best = best_move;
        }

        // Transposition table store.
        let flag = if best_score <= alpha_orig {
            TtFlag::Upper
        } else if best_score >= beta_orig {
            TtFlag::Lower
        } else {
            TtFlag::Exact
        };
        let old = self.tt[idx];
        if old.key == 0 || old.key == pos.key || depth >= old.depth {
            self.tt[idx] = TtEntry {
                key: pos.key,
                score: best_score,
                depth,
                flag,
                best: best_move,
            };
        }

        best_score
    }

    /// Quiescence search: captures, en passant and promotions only, with SEE
    /// filtering of losing captures. Positions in check search all legal
    /// moves instead (so checks are never "frozen" at the horizon).
    fn quiescence(&mut self, pos: &mut Position, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        self.nodes += 1;
        if (self.nodes & 4095) == 0 && self.time_up() {
            return 0;
        }
        if ply >= MAX_PLY {
            return evaluate_for_side(pos);
        }
        if pos.is_repetition() || pos.is_fifty_move() {
            return 0;
        }

        let in_check = pos.in_check(pos.side);
        let stand = evaluate_for_side(pos);

        let mut best = if in_check { -INF } else { stand };
        if !in_check {
            if stand >= beta {
                return stand;
            }
            if stand > alpha {
                alpha = stand;
            }
        }

        let mut moves = pos.generate_legal_moves();
        if !in_check {
            // Keep only captures (including en passant) and promotions, and
            // drop captures that lose material by SEE.
            moves.retain(|&m| {
                let to = m.to();
                let mover = pos.board[m.from() as usize];
                if m.promo() != 0 {
                    return true;
                }
                let is_cap = pos.board[to as usize] != EMPTY
                    || (m.special() && piece_type(mover) == PAWN && pos.board[to as usize] == EMPTY);
                is_cap && pos.see(m) >= 0
            });
        }

        // MVV-LVA ordering, promotions first.
        moves.sort_by(|a, b| {
            let score = |m: &Move| -> i32 {
                let victim = pos.board[m.to() as usize];
                let attacker = pos.board[m.from() as usize];
                let v = if victim != EMPTY {
                    piece_value(victim)
                } else {
                    piece_value(PAWN) // en passant target
                };
                10 * v - piece_value(attacker) + if m.promo() != 0 { 1_000 } else { 0 }
            };
            score(b).cmp(&score(a))
        });

        for &m in moves.iter() {
            let undo = pos.make_move(m);
            let score = -self.quiescence(pos, -beta, -alpha, ply + 1);
            pos.unmake_move(m, undo);

            if self.time_up() {
                return best;
            }

            if score > best {
                best = score;
                if score > alpha {
                    alpha = score;
                    if alpha >= beta {
                        break; // cutoff
                    }
                }
            }
        }

        best
    }

    fn order_moves(&self, moves: &mut Vec<Move>, pos: &Position, tt_move: Move, ply: usize) {
        if moves.len() <= 1 {
            return;
        }
        let mut scored: Vec<(i32, Move)> = moves
            .iter()
            .map(|&m| (self.move_score(m, pos, tt_move, ply), m))
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        moves.clear();
        moves.extend(scored.into_iter().map(|(_, m)| m));
    }

    fn move_score(&self, m: Move, pos: &Position, tt_move: Move, ply: usize) -> i32 {
        if m == tt_move {
            return 1_000_000;
        }
        let from = m.from();
        let to = m.to();
        let attacker = pos.board[from as usize];
        let victim = pos.board[to as usize];
        let is_ep = victim == EMPTY && m.special() && piece_type(attacker) == PAWN;
        if victim != EMPTY || is_ep {
            let v = if victim != EMPTY {
                piece_value(victim)
            } else {
                piece_value(PAWN)
            };
            return 100_000 + 10 * v - piece_value(attacker);
        }
        if m.promo() != 0 {
            return 90_000 + piece_value(m.promo());
        }
        if ply < MAX_PLY {
            if self.killers[ply][0] == m {
                return 80_000;
            }
            if self.killers[ply][1] == m {
                return 70_000;
            }
        }
        self.history[from as usize][to as usize]
    }

    fn has_non_pawn_material(pos: &Position, color: u8) -> bool {
        for &t in &[KNIGHT, BISHOP, ROOK, QUEEN] {
            if pos.piece_bb[make_piece(t, color) as usize] != 0 {
                return true;
            }
        }
        false
    }
}