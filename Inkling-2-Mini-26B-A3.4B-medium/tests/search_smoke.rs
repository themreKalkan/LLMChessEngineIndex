use nkl_engine::{board::{Board, Zobrist}, search::{move_to_uci, Search, TranspositionTable}, starting_board};
use std::sync::Arc;
use std::time::Duration;

#[test]
fn mate_in_one_is_found() {
    let keys = Arc::new(Zobrist::new());
    // White to move: Qh7# (queen f7 -> h7, king h8, white king g6)
    let board = Board::from_fen("7k/5Q2/6K1/8/8/8/8/8 w - - 0 1", &keys).unwrap();
    let tt = std::sync::Arc::new(std::sync::Mutex::new(TranspositionTable::new(8)));
    let mut search = Search::new(board, tt.clone(), Duration::from_secs(30));
    let (mv, score, depth, _nodes) = search.iterative_deepening(6, |_, _, _, _| {});
    let mv_uci = move_to_uci(&search.board, mv);
    println!("move={} score={} depth={}", mv_uci, score, depth);
    assert!(mv != 0, "should return a move");
    assert!(score.abs() >= 60_000, "expected mate score, got {}", score);
}

#[test]
fn mate_in_one_detects_a_mate_move() {
    let keys = Arc::new(Zobrist::new());
    let board = Board::from_fen("7k/5Q2/6K1/8/8/8/8/8 w - - 0 1", &keys).unwrap();
    let tt = std::sync::Arc::new(std::sync::Mutex::new(TranspositionTable::new(8)));
    let mut search = Search::new(board, tt.clone(), Duration::from_secs(30));
    let (mv, _score, _depth, _nodes) = search.iterative_deepening(6, |_, _, _, _| {});
    let mv_uci = move_to_uci(&search.board, mv);
    assert!(
        mv_uci == "f7h7" || mv_uci == "f7g7",
        "expected a mate in 1 move (f7h7 or f7g7), got {}", mv_uci
    );
}

#[test]
fn search_startpos_finds_reasonable_move() {
    let board = starting_board();
    let tt = std::sync::Arc::new(std::sync::Mutex::new(TranspositionTable::new(8)));
    let mut search = Search::new(board, tt.clone(), Duration::from_secs(30));
    let (mv, score, depth, _nodes) = search.iterative_deepening(7, |_, _, _, _| {});
    assert!(mv != 0, "should return a move");
    assert!(depth >= 4, "should complete at least depth 4, got {}", depth);
    assert!(search.board.fen().contains("rnbqkbnr"), "root board restored");
    println!("move={:?} score={} depth={}", mv, score, depth);
}
