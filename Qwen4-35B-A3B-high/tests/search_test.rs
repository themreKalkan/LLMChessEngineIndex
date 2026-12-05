//! Search/eval sanity tests: mate detection, stalemate, and evaluation
//! sanity.

use qwen_chess::eval::evaluate;
use qwen_chess::position::Position;
use qwen_chess::search::{GoOptions, Searcher, MATE};
use qwen_chess::types::{move_to_uci, Move};

const STARTPOS: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

fn opts(depth: u32) -> GoOptions {
    GoOptions {
        depth: Some(depth),
        ..Default::default()
    }
}

#[test]
fn mate_in_one() {
    // Ra8# is the only mate in one.
    let mut pos = Position::from_fen("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1");
    let mut s = Searcher::new();
    let res = s.go(&mut pos, &opts(4), false);
    assert_eq!(move_to_uci(res.best_move), "a1a8");
    assert!(
        res.score >= MATE - 1_000,
        "expected a mate score, got {}",
        res.score
    );
}

#[test]
fn stalemate_is_draw() {
    // Black king h8 has no legal move and is not in check.
    let mut pos = Position::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1");
    let mut s = Searcher::new();
    let res = s.go(&mut pos, &opts(4), false);
    assert_eq!(res.score, 0);
    assert_eq!(res.best_move, Move(0));
}

#[test]
fn checkmate_detected() {
    // Fool's mate: Black just played Qh4#; White has no legal move.
    let mut pos =
        Position::from_fen("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3");
    let mut s = Searcher::new();
    let res = s.go(&mut pos, &opts(4), false);
    assert_eq!(res.score, -MATE);
    assert_eq!(res.best_move, Move(0));
}

#[test]
fn eval_startpos_symmetric() {
    let pos = Position::from_fen(STARTPOS);
    assert_eq!(evaluate(&pos), 0);
}

#[test]
fn eval_material() {
    // White is up a whole rook (R+K vs K): clearly ahead in endgame terms.
    let pos = Position::from_fen("4k3/8/8/8/8/8/8/R3K3 w - - 0 1");
    let score = evaluate(&pos);
    assert!(score > 400, "expected White advantage, got {}", score);
}