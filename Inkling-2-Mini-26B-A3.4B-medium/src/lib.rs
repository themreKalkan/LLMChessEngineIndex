pub mod board;
pub mod eval;
pub mod search;

pub use board::{Board, Zobrist, encode_move, move_from, move_to, move_promo};
pub use search::{perft, Search, TranspositionTable, move_to_uci};

pub fn default_fen() -> &'static str {
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"
}

pub fn starting_board() -> Board {
    use std::sync::Arc;
    let keys = Arc::new(Zobrist::new());
    Board::from_fen(default_fen(), &keys).expect("startpos FEN must parse")
}
