use nkl_engine::board::{Board, Zobrist, move_from, move_to, move_promo, encode_move};
use nkl_engine::perft;
use std::sync::Arc;

fn start_pos() -> Board {
    let keys = Arc::new(Zobrist::new());
    Board::from_fen(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        &keys,
    )
    .unwrap()
}

#[test]
fn startpos_perft() {
    let board = start_pos();
    assert_eq!(perft(&board, 1), 20);
    assert_eq!(perft(&board, 2), 400);
    assert_eq!(perft(&board, 3), 8902);
}

#[test]
fn kiwipete_perft() {
    let keys = Arc::new(Zobrist::new());
    let board = Board::from_fen(
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        &keys,
    )
    .unwrap();
    assert_eq!(perft(&board, 1), 48);
    assert_eq!(perft(&board, 2), 2039);
    assert_eq!(perft(&board, 3), 97862);
}

#[test]
fn hash_roundtrip() {
    let keys = Arc::new(Zobrist::new());
    let mut board = Board::from_fen(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        &keys,
    )
    .unwrap();
    let orig_hash = board.zobrist;
    let mut moves = Vec::new();
    board.legal_moves(&mut moves);
    for &m in moves.iter().take(10) {
        // find the natural encoding
        let from = move_from(m);
        let to = move_to(m);
        let promo = move_promo(m);
        assert_eq!(encode_move(from, to, promo), m);
        let undo = board.make(m);
        let hash_after = board.zobrist;
        assert_ne!(hash_after, orig_hash);
        board.unmake(m, undo);
        assert_eq!(board.zobrist, orig_hash);
        assert_eq!(board.fen(), "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
    }
}
