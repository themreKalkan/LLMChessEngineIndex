//! QwenChess — a chess engine written from scratch in Rust with zero external
//! dependencies.
//!
//! Module overview:
//!
//! - [`types`]: pieces, squares, colors and the packed u16 move encoding
//! - [`bitboard`]: 64-bit board masks and square arithmetic helpers
//! - [`attacks`]: knight/king/pawn attack tables and ray-based attacks
//! - [`rng`]: hand-rolled splitmix64 PRNG (no crates)
//! - [`magic`]: magic-bitboard sliding attack lookup tables
//! - [`zobrist`]: Zobrist hashing keys
//! - [`position`]: board state, move generation, make/unmake, FEN/UCI parsing
//! - [`eval`]: tapered piece-square-table evaluation
//! - [`search`]: iterative-deepening alpha-beta with TT, null move, LMR and
//!   quiescence search
//! - [`uci`]: the UCI protocol frontend

pub mod types;
pub mod bitboard;
pub mod attacks;
pub mod rng;
pub mod magic;
pub mod zobrist;
pub mod position;
pub mod eval;
pub mod search;
pub mod uci;