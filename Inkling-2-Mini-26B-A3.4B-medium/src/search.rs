//! Search: iterative deepening alpha-beta with transposition table, quiescence
//! search, SEE, MVV-LVA ordering, killers and history heuristic.

use crate::board::{
    self, Board, KING, QUEEN, ROOK, BISHOP, KNIGHT, PAWN, WHITE,
    material_value, move_from, move_to, move_promo, promo_piece, lsb,
    knight_attacks_sq, bishop_attacks_sq, rook_attacks_sq, queen_attacks_sq,
    material_is_insufficient, pawn_attacks,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const INF: i32 = 1_000_000;

const TT_FLAGS_EXACT: u8 = 0;
const TT_FLAGS_LOWER: u8 = 1;
const TT_FLAGS_UPPER: u8 = 2;

const MAX_PLY: usize = 128;
const NODE_CHECK_FREQ: u64 = 1024;
const MATE_SCORE: i32 = 65_000;

#[derive(Clone, Copy)]
pub struct Entry {
    pub hash: u64,
    pub depth: u8,
    pub flag: u8,
    pub score: i32,
    pub best_move: u16,
}

impl Entry {
    const EMPTY: Entry = Entry { hash: 0, depth: 0, flag: 255, score: 0, best_move: 0 };
}

pub struct TranspositionTable {
    pub entries: Vec<Entry>,
}

impl TranspositionTable {
    pub fn new(size_mb: usize) -> Self {
        let bytes_per_entry = 20; // 8+8*? keep simple
        let size_entries = ((size_mb.max(1) * 1_000_000) / bytes_per_entry)
            .next_power_of_two()
            .max(1024);
        TranspositionTable {
            entries: vec![Entry::EMPTY; size_entries],
        }
    }

    #[inline]
    fn idx(&self, hash: u64) -> usize {
        (hash as usize) & (self.entries.len() - 1)
    }

    #[inline]
    pub fn probe(&self, hash: u64, depth: i32) -> Option<(i32, u8, u16)> {
        let e = &self.entries[self.idx(hash)];
        if e.hash == hash && e.depth as i32 >= depth && e.flag != 255 {
            Some((e.score, e.flag, e.best_move))
        } else {
            None
        }
    }

    #[inline]
    pub fn store(&mut self, hash: u64, depth: i32, score: i32, flag: u8, move_: u16) {
        let idx = self.idx(hash);
        let keep = self.entries[idx];
        if keep.hash != hash || (keep.depth as i32) < depth {
            self.entries[idx] = Entry {
                hash,
                depth: depth.max(0) as u8,
                flag,
                score,
                best_move: move_,
            };
        }
    }
}

pub struct Search {
    pub board: Board,
    pub tt: Arc<Mutex<TranspositionTable>>,
    pub killers: Vec<[u16; 2]>,
    pub history: Vec<u32>,
    pub hash_stack: Vec<u64>,
    pub nodes: u64,
    pub start: Instant,
    pub budget: Duration,
    pub stop: bool,
    /// External stop signal (e.g. the `stop` command from the UCI loop).
    pub stop_flag: Option<Arc<AtomicBool>>,
}

impl Search {
    fn tt(&self) -> MutexGuard<'_, TranspositionTable> {
        self.tt.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn new(board: Board, tt: Arc<Mutex<TranspositionTable>>, budget: Duration) -> Self {
        let killers = vec![[0u16; 2]; MAX_PLY];
        let history = vec![0u32; 64 * 64];
        Search {
            board,
            tt,
            killers,
            history,
            hash_stack: Vec::with_capacity(MAX_PLY + 4),
            nodes: 0,
            start: Instant::now(),
            budget,
            stop: false,
            stop_flag: None,
        }
    }

    #[inline]
    fn time_up(&self) -> bool {
        self.start.elapsed() > self.budget
    }

    #[inline]
    fn external_stop(&self) -> bool {
        self.stop_flag
            .as_ref()
            .map(|f| f.load(Ordering::Relaxed))
            .unwrap_or(false)
    }

    #[inline]
    fn should_stop(&self) -> bool {
        self.time_up() || self.external_stop()
    }

    #[inline]
    fn repetition_count(&self) -> usize {
        let mut count = 0usize;
        for &h in self.hash_stack.iter() {
            if h == self.board.zobrist {
                count += 1;
            }
        }
        count
    }

    // ---------------- SEE ----------------

    pub fn see(&self, from: usize, to: usize) -> i32 {
        let attacker = self.board.side;
        let victim = self.board.piece_at(to);
        if victim == board::EMPTY || victim == KING {
            return 0;
        }
        let val = material_value as fn(u8) -> i32;
        let mut work = self.board.clone();
        // remove victim, place capturing piece at `to`
        let from_piece = work.piece_at(from);
        work.pieces[attacker as usize * 7 + from_piece as usize] &= !(1u64 << from);
        work.pieces[attacker as usize * 7 + from_piece as usize] |= 1u64 << to;
        work.pieces[(1 - attacker) as usize * 7 + victim as usize] &= !(1u64 << to);

        let mut total = val(victim);
        let mut turn = 1 - attacker;
        let mut depth = 0;

        loop {
            // find cheapest piece of `turn` attacking `to` (exclude king)
            let mut cheapest: u8 = board::EMPTY;
            let mut best_val = i32::MAX;
            let mut best_sq = 0usize;
            for p in 1..=QUEEN {
                // collect pieces of this type
                let bb = work.pieces[turn as usize * 7 + p as usize];
                let mut b = bb;
                while b != 0 {
                    let s = lsb(b);
                    b &= b - 1;
                    let atk = match p {
                        PAWN => pawn_attacks(1u64 << s, turn == WHITE),
                        KNIGHT => knight_attacks_sq(s),
                        BISHOP => bishop_attacks_sq(work.occupied(), s),
                        ROOK => rook_attacks_sq(work.occupied(), s),
                        QUEEN => queen_attacks_sq(work.occupied(), s),
                        _ => 0u64,
                    };
                    if atk & (1u64 << to) != 0 {
                        let v = val(p);
                        if v < best_val {
                            best_val = v;
                            cheapest = p;
                            best_sq = s;
                        }
                    }
                }
            }
            if cheapest == board::EMPTY {
                break;
            }
            // the piece being captured this turn sits on `to`
            let piece_at_target = work.piece_at(to);
            // gain for the original attacker
            let delta = val(piece_at_target);
            if turn == attacker {
                total += delta;
            } else {
                total -= delta;
            }
            // simulate the recapture
            work.pieces[turn as usize * 7 + cheapest as usize] &= !(1u64 << best_sq);
            work.pieces[turn as usize * 7 + cheapest as usize] |= 1u64 << to;
            work.pieces[(1 - turn) as usize * 7 + piece_at_target as usize] &= !(1u64 << to);
            turn = 1 - turn;
            depth += 1;
            if depth > 32 {
                break;
            }
        }
        total
    }

    // ---------------- ordering ----------------

    fn move_score(&self, m: u16, tt_move: u16, ply: usize) -> i32 {
        let from = move_from(m);
        let to = move_to(m);
        let promo = move_promo(m);
        let mut score = 0i32;
        if m == tt_move {
            score += 1_000_000;
        }
        let victim = self.board.piece_at(to);
        if victim != board::EMPTY || promo != crate::board::NO_PROMO {
            let victim_val = if promo != crate::board::NO_PROMO {
                material_value(promo_piece(promo))
            } else {
                material_value(victim)
            };
            let attacker_val = material_value(self.board.piece_at(from));
            score += 10_000 + 10 * victim_val - attacker_val;
        }
        if ply < self.killers.len() {
            if self.killers[ply][0] == m {
                score += 600_000;
            } else if self.killers[ply][1] == m {
                score += 500_000;
            }
        }
        score += self.history[from * 64 + to] as i32 / 8;
        score
    }

    fn ordered_moves(&self, moves: Vec<u16>, tt_move: u16, ply: usize) -> Vec<u16> {
        let mut scored: Vec<(u16, i32)> = moves
            .into_iter()
            .map(|m| (m, self.move_score(m, tt_move, ply)))
            .collect();
        scored.sort_by(|a, b| b.1.cmp(&a.1));
        scored.into_iter().map(|(m, _)| m).collect()
    }

    // ---------------- main search ----------------

    pub fn search(&mut self, depth: i32, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        if (self.stop || self.external_stop()) && ply > 0 {
            return alpha;
        }
        self.nodes += 1;
        if self.nodes & (NODE_CHECK_FREQ - 1) == 0 && self.should_stop() {
            self.stop = true;
            return alpha;
        }

        // draws
        if self.board.halfmove >= 100 {
            return 0;
        }
        if material_is_insufficient(&self.board) {
            return 0;
        }
        if self.repetition_count() >= 3 {
            return 0;
        }

        let in_check = self.board.is_in_check(self.board.side);
        let mut moves = Vec::with_capacity(64);
        self.board.legal_moves(&mut moves);
        if in_check && moves.is_empty() {
            return -MATE_SCORE + ply as i32;
        }
        if moves.is_empty() {
            return 0;
        }

        // TT probe
        let tt_hit = self.tt().probe(self.board.zobrist, depth);
        if let Some((score, flag, _)) = tt_hit {
            if flag == TT_FLAGS_EXACT {
                return score;
            }
            if flag == TT_FLAGS_LOWER && score >= beta {
                return score;
            }
            if flag == TT_FLAGS_UPPER && score <= alpha {
                return score;
            }
        }
        if depth == 0 {
            return self.quiescence(alpha, beta, ply);
        }

        // stand pat pruning at deeper depths
        if !in_check && depth >= 4 {
            let stand_pat = self.eval_side();
            if stand_pat >= beta {
                return stand_pat;
            }
        }

        let tt_move = tt_hit.map(|(_, _, m)| m).unwrap_or(0);
        let moves = self.ordered_moves(moves, tt_move, ply);

        let orig_alpha = alpha;
        let mut best = -INF;
        let mut best_move = moves[0];

        for &m in moves.iter() {
            let undo = self.board.make(m);
            self.hash_stack.push(self.board.zobrist);
            let score = -self.search(depth - 1, -beta, -alpha, ply + 1);
            self.hash_stack.pop();
            self.board.unmake(m, undo);

            if self.stop || self.external_stop() {
                return alpha;
            }
            if score > best {
                best = score;
                best_move = m;
            }
            if score > alpha {
                alpha = score;
            }
            if alpha >= beta {
                // cutoff: save killer and history
                self.record_killer(m, ply);
                let idx = move_from(m) * 64 + move_to(m);
                self.history[idx] = self.history[idx].saturating_add((depth * depth).max(1) as u32);
                self.tt().store(self.board.zobrist, depth, score, TT_FLAGS_LOWER, best_move);
                return score;
            }
        }

        let flag = if best >= beta {
            TT_FLAGS_LOWER
        } else if best <= orig_alpha {
            TT_FLAGS_UPPER
        } else {
            TT_FLAGS_EXACT
        };
        self.tt().store(self.board.zobrist, depth, best, flag, best_move);
        best
    }

    /// Depth-0 quiescence.
    pub fn quiescence(&mut self, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        if (self.stop || self.external_stop()) && ply > 0 {
            return alpha;
        }
        self.nodes += 1;
        if self.nodes & (NODE_CHECK_FREQ - 1) == 0 && self.should_stop() {
            self.stop = true;
            return alpha;
        }

        if self.board.halfmove >= 100 {
            return 0;
        }
        if material_is_insufficient(&self.board) {
            return 0;
        }

        let in_check = self.board.is_in_check(self.board.side);
        let stand_pat = self.eval_side();

        // no-capture shortcut handled by caller (search), only checkmate here
        if !in_check && stand_pat >= beta {
            return stand_pat;
        }

        // legal moves via legality filter (reuse pseudo-legal + king-safety)
        let mut moves = Vec::with_capacity(32);
        self.board.legal_moves(&mut moves);

        if in_check {
            if moves.is_empty() {
                return -MATE_SCORE + ply as i32;
            }
        } else {
            if stand_pat > alpha {
                alpha = stand_pat;
            }
        }

        // capture + promotion filtering (all moves in check)
        let mut captures = Vec::with_capacity(16);
        for &m in moves.iter() {
            let to = move_to(m);
            let from = move_from(m);
            let promo = move_promo(m);
            let capture = self.board.piece_at(to) != board::EMPTY
                || promo != crate::board::NO_PROMO
                || (self.board.ep >= 0 && to == self.board.ep as usize);
            if in_check {
                captures.push((m, 0i32));
            } else if capture {
                if promo == crate::board::NO_PROMO {
                    let see = self.see(from, to);
                    if see <= 0 {
                        continue;
                    }
                }
                let victim_val = if promo != crate::board::NO_PROMO {
                    material_value(promo_piece(promo))
                } else {
                    material_value(self.board.piece_at(to))
                };
                let attacker_val = material_value(self.board.piece_at(from));
                captures.push((m, 10_000 + 10 * victim_val - attacker_val));
            }
        }
        captures.sort_by(|a, b| b.1.cmp(&a.1));

        for (m, _) in captures.into_iter() {
            let undo = self.board.make(m);
            self.hash_stack.push(self.board.zobrist);
            let score = -self.quiescence(-beta, -alpha, ply + 1);
            self.hash_stack.pop();
            self.board.unmake(m, undo);
            if self.stop || self.external_stop() {
                return alpha;
            }
            if score >= beta {
                return score;
            }
            if score > alpha {
                alpha = score;
            }
        }
        alpha
    }

    fn eval_side(&self) -> i32 {
        let e = crate::eval::evaluate(&self.board);
        if self.board.side == WHITE {
            e
        } else {
            -e
        }
    }

    fn record_killer(&mut self, m: u16, ply: usize) {
        if ply < self.killers.len() {
            if self.killers[ply][0] != m {
                self.killers[ply][1] = self.killers[ply][0];
                self.killers[ply][0] = m;
            }
        }
    }

    // ---------------- iterative deepening ----------------

    /// Returns (best_move, best_score, completed_depth, nodes).
    /// `on_iteration(depth, best_score, nodes, best_move)` fires after each
    /// completed iteration.
    pub fn iterative_deepening<F: FnMut(i32, i32, u64, u16)>(
        &mut self,
        max_depth: i32,
        mut on_iteration: F,
    ) -> (u16, i32, i32, u64) {
        let mut root_moves = Vec::new();
        self.board.legal_moves(&mut root_moves);
        if root_moves.is_empty() {
            if self.board.is_in_check(self.board.side) {
                return (0, -MATE_SCORE, 0, self.nodes);
            }
            return (0, 0, 0, self.nodes);
        }
        self.hash_stack.clear();
        self.hash_stack.push(self.board.zobrist);

        let mut best_move = root_moves[0];
        let mut best_score = 0i32;
        let mut completed_iterations = 0i32;

        let mut tt_move = 0u16;
        if let Some((_, _, m)) = self.tt().probe(self.board.zobrist, 0) {
            tt_move = m;
        }

        let mut depth = 1;
        while depth <= max_depth {
            if self.stop || self.should_stop() {
                break;
            }

            // Aspiration window: +/-60cp around the previous iteration's score.
            let mut alpha = -INF;
            let mut beta = INF;
            if completed_iterations > 0 && std::env::var("NKL_NO_ASPIRATION").is_err() {
                alpha = best_score - 60;
                beta = best_score + 60;
                if beta <= alpha {
                    alpha = -INF;
                    beta = INF;
                }
            }

            let root_moves_ordered = self.ordered_moves(root_moves.clone(), tt_move, 0);
            let mut window_widened = false;

            // Search loop with aspiration-window widening.
            loop {
                let trial = self.root_search(depth, alpha, beta, &root_moves_ordered);
                match trial {
                    RootResult::Stopped => {
                        // keep previous iteration's best; do not advance
                        break;
                    }
                    RootResult::Complete(local_best, local_best_move, fail_low, fail_high) => {
                        if (fail_low || fail_high) && !window_widened {
                            // window too tight -- redo with full window once
                            alpha = -INF;
                            beta = INF;
                            window_widened = true;
                            continue;
                        }
                        best_move = local_best_move;
                        best_score = local_best;
                        completed_iterations = depth;
                        tt_move = local_best_move;
                        on_iteration(depth, best_score, self.nodes, local_best_move);
                        break;
                    }
                }
            }

            if self.stop || self.external_stop() {
                break;
            }
            depth += 1;
        }

        self.hash_stack.clear();
        if completed_iterations == 0 {
            // no iteration completed; bail out with a legal move
            return (root_moves[0], 0, 0, self.nodes);
        }
        (best_move, best_score, completed_iterations, self.nodes)
    }

    /// One-depth root search over ordered moves with a given window.
    fn root_search(
        &mut self,
        depth: i32,
        alpha: i32,
        beta: i32,
        ordered: &[u16],
    ) -> RootResult {
        let mut local_best = -INF;
        let mut local_best_move = ordered[0];
        let mut a = alpha;
        for &m in ordered.iter() {
            let undo = self.board.make(m);
            self.hash_stack.push(self.board.zobrist);
            let score = -self.search(depth - 1, -beta, -a, 1);
            self.hash_stack.pop();
            self.board.unmake(m, undo);
            if self.stop || self.external_stop() {
                return RootResult::Stopped;
            }
            if score > local_best {
                local_best = score;
                local_best_move = m;
            }
            if score > a {
                a = score;
            }
        }
        RootResult::Complete(
            local_best,
            local_best_move,
            local_best <= alpha,
            local_best >= beta,
        )
    }
}

enum RootResult {
    Stopped,
    Complete(i32, u16, bool, bool),
}


/// Perft helper (not search; no transposition table).
pub fn perft(board: &Board, depth: i32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let mut moves = Vec::with_capacity(80);
    board.legal_moves(&mut moves);
    if depth == 1 {
        return moves.len() as u64;
    }
    let mut nodes = 0u64;
    for &m in moves.iter() {
        let mut scratch = board.clone();
        scratch.make(m);
        nodes += perft(&scratch, depth - 1);
    }
    nodes
}

/// Format a move as UCI (lowercase algebraic like "e2e4").
pub fn move_to_uci(_board: &Board, m: u16) -> String {
    let from = move_from(m);
    let to = move_to(m);
    let promo = move_promo(m);
    let f = |s: usize| -> char { (b'a' + (s % 8) as u8) as char };
    let r = |s: usize| -> char { (b'1' + (s / 8) as u8) as char };
    let mut s = String::new();
    s.push(f(from));
    s.push(r(from));
    s.push(f(to));
    s.push(r(to));
    if promo != crate::board::NO_PROMO {
        let p = promo_piece(promo);
        s.push(match p {
            QUEEN => 'q',
            ROOK => 'r',
            BISHOP => 'b',
            KNIGHT => 'n',
            _ => 'q',
        });
    }
    s
}
