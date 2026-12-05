//! Minimal UCI protocol frontend.
//!
//! The main thread reads commands from stdin and owns the `Position`. When
//! `go` arrives, a search thread is spawned with the current position and
//! search state; it prints `info` lines and the final `bestmove` itself, then
//! hands the state back over a channel so the next command can reuse it.
//! `stop` sets an atomic flag observed by the search.

use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;

use crate::eval::evaluate;
use crate::position::{parse_uci_move, Position};
use crate::search::{GoOptions, Searcher};
use crate::types::{move_to_uci, Move};

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// Bookkeeping for a search currently running on another thread.
struct Pending {
    rx: mpsc::Receiver<(Searcher, Position)>,
    stop: Arc<AtomicBool>,
}

/// Run the UCI event loop until `quit` or EOF.
pub fn run() {
    let stdin = io::stdin();
    let mut searcher: Option<Searcher> = Some(Searcher::new());
    // Start from the standard initial position so a bare `go` (with no
    // preceding `position` command) searches a real board. Starting from an
    // empty board left the search with zero legal moves and it printed the
    // null sentinel `bestmove 0000`.
    let mut pos: Option<Position> = Some(Position::from_fen(START_FEN));
    let mut pending: Option<Pending> = None;

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();

        // Reclaim search state if a finished search has been handed back.
        if let Some(p) = pending.as_ref() {
            if let Ok((s, po)) = p.rx.try_recv() {
                searcher = Some(s);
                pos = Some(po);
                pending = None;
            }
        }

        match tokens[0] {
            "uci" => {
                println!("id name QwenChess 0.1");
                println!("id author QwenChess");
                println!("uciok");
            }
            "isready" => {
                println!("readyok");
            }
            // Non-standard convenience commands for manual/console use.
            "eval" | "d" => {
                if let Some(p) = pos.as_ref() {
                    let e = evaluate(p);
                    let side = if p.side == crate::types::WHITE {
                        "white"
                    } else {
                        "black"
                    };
                    println!("eval {} cp (from {} to move, white-positive)", e, side);
                } else {
                    println!("eval n/a (no position loaded)");
                }
            }
            "ucinewgame" => {
                // Wait for any running search, then reset everything.
                if let Some(p) = pending.take() {
                    p.stop.store(true, Ordering::Relaxed);
                    if let Ok((s, _)) = p.rx.recv() {
                        searcher = Some(s);
                    }
                }
                if let Some(mut s) = searcher.take() {
                    s.clear();
                    searcher = Some(s);
                }
                let mut np = Position::empty();
                np.set_fen(START_FEN);
                pos = Some(np);
            }
            "position" => {
                if let Some(p) = pending.take() {
                    p.stop.store(true, Ordering::Relaxed);
                    if let Ok((s, po)) = p.rx.recv() {
                        searcher = Some(s);
                        pos = Some(po);
                    }
                }
                let mut np = Position::empty();
                let moves: &[&str];
                if tokens.get(1) == Some(&"startpos") {
                    np.set_fen(START_FEN);
                    moves = skip_moves(&tokens[2..]);
                } else if tokens.get(1) == Some(&"fen") {
                    let fen: Vec<&str> = tokens[2..]
                        .iter()
                        .take_while(|t| **t != "moves")
                        .copied()
                        .collect();
                    np.set_fen(&fen.join(" "));
                    moves = skip_moves(&tokens[2..]);
                } else {
                    continue;
                }
                for &mv in moves {
                    match legal_move_from_uci(&mut np, mv) {
                        Some(m) => {
                            np.make_move(m);
                        }
                        None => {
                            eprintln!("info string illegal move ignored: {}", mv);
                            break;
                        }
                    }
                }
                pos = Some(np);
            }
            "go" => {
                // Wait for any running search before starting a new one.
                if let Some(p) = pending.take() {
                    p.stop.store(true, Ordering::Relaxed);
                    if let Ok((s, po)) = p.rx.recv() {
                        searcher = Some(s);
                        pos = Some(po);
                    }
                }
                let opts = parse_go(&tokens[1..]);
                let Some(mut s) = searcher.take() else { continue };
                let Some(mut p) = pos.take() else { continue };
                let stop = s.stop_handle();
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let result = s.go(&mut p, &opts, true);
                    if result.best_move == Move(0) {
                        println!("bestmove 0000");
                    } else {
                        println!("bestmove {}", move_to_uci(result.best_move));
                    }
                    let _ = tx.send((s, p));
                });
                pending = Some(Pending { rx, stop });
            }
            "stop" => {
                if let Some(p) = pending.as_ref() {
                    p.stop.store(true, Ordering::Relaxed);
                }
            }
            "quit" => {
                if let Some(p) = pending.take() {
                    p.stop.store(true, Ordering::Relaxed);
                    let _ = p.rx.recv(); // let the search print its bestmove
                }
                break;
            }
            // setoption, debug, etc.: accept and ignore.
            _ => {}
        }

        let _ = io::stdout().flush();
    }
}

/// Return the tokens after an optional `moves` keyword.
fn skip_moves<'a, 'b>(tokens: &'b [&'a str]) -> &'b [&'a str] {
    match tokens.iter().position(|t| *t == "moves") {
        Some(i) => &tokens[i + 1..],
        None => &[],
    }
}

/// Parse a UCI move string against the position's legal moves. This handles
/// castling (where `parse_uci_move` cannot know the special flag) and
/// promotions by exact match.
fn legal_move_from_uci(pos: &mut Position, s: &str) -> Option<Move> {
    let m = parse_uci_move(s)?;
    let legal = pos.generate_legal_moves();
    if m.promo() != 0 {
        legal.into_iter().find(|&lm| lm == m)
    } else {
        legal
            .into_iter()
            .find(|&lm| lm.from() == m.from() && lm.to() == m.to())
    }
}

fn parse_go(tokens: &[&str]) -> GoOptions {
    let mut opts = GoOptions::default();
    let mut i = 0;
    while i < tokens.len() {
        match tokens[i] {
            "movetime" => {
                opts.movetime = tokens.get(i + 1).and_then(|v| v.parse().ok());
                i += 2;
            }
            "wtime" => {
                opts.wtime = tokens.get(i + 1).and_then(|v| v.parse().ok());
                i += 2;
            }
            "btime" => {
                opts.btime = tokens.get(i + 1).and_then(|v| v.parse().ok());
                i += 2;
            }
            "winc" => {
                opts.winc = tokens.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                i += 2;
            }
            "binc" => {
                opts.binc = tokens.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                i += 2;
            }
            "depth" => {
                opts.depth = tokens.get(i + 1).and_then(|v| v.parse().ok());
                i += 2;
            }
            "infinite" => {
                opts.infinite = true;
                i += 1;
            }
            _ => i += 1,
        }
    }

    // A bare `go` carries no depth / movetime / clock, which would otherwise
    // mean "search to the depth cap with no time limit" (i.e. run forever and
    // never print a bestmove). For direct console use we give it a finite,
    // sensible default so it always returns a move. Explicit `go` forms are
    // left exactly as specified.
    if !opts.infinite
        && opts.depth.is_none()
        && opts.movetime.is_none()
        && opts.wtime.is_none()
        && opts.btime.is_none()
    {
        opts.movetime = Some(DEFAULT_GO_MS);
    }

    opts
}

/// Time budget (ms) used when the user issues a bare `go` with no options.
const DEFAULT_GO_MS: u64 = 1000;