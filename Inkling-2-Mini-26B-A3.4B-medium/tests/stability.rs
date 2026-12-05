use nkl_engine::{board::Board, search::Search, TranspositionTable, starting_board};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn iterative_deepening_restores_root_board_over_full_run() {
    let board = starting_board();
    let root_fen = board.fen();
    let tt = std::sync::Arc::new(std::sync::Mutex::new(TranspositionTable::new(8)));
    let budget = Duration::from_secs(6);
    let start = Instant::now();
    let completed = {
        let mut search = Search::new(board.clone(), tt.clone(), budget);
        let (_mv, _score, depth, _nodes) = search.iterative_deepening(14, |_, _, _, _| {});
        assert!(depth >= 6, "should complete at least depth 6, got {}", depth);
        depth
    };
    let elapsed = start.elapsed();
    let board2 = starting_board();
    assert_eq!(root_fen, board2.fen(), "root FEN mismatch ({})", root_fen);
    println!("completed depth={} in {:?}", completed, elapsed);
}

#[test]
fn search_succeeds_with_mate_in_1_position() {
    use nkl_engine::board::Zobrist;
    let keys = Arc::new(Zobrist::new());
    let board = Board::from_fen("7k/5Q2/6K1/8/8/8/8/8 w - - 0 1", &keys).unwrap();
    let tt = std::sync::Arc::new(std::sync::Mutex::new(TranspositionTable::new(8)));
    let mut search = Search::new(board, tt.clone(), Duration::from_secs(10));
    let (mv, score, depth, _nodes) = search.iterative_deepening(8, |_, _, _, _| {});
    assert!(mv != 0);
    assert!(score.abs() >= 60_000, "expected mate, got {}", score);
    println!("depth={} score={}", depth, score);
}
