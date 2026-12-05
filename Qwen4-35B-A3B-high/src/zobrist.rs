//! Zobrist hashing keys (hand-rolled splitmix64, fixed seed).

use crate::rng::Rng;
use std::sync::OnceLock;

pub struct Zobrist {
    /// pieces[piece][square]; piece values 1..=6 (white) and 9..=14 (black).
    pub pieces: [[u64; 64]; 15],
    /// Xors in when black is to move.
    pub side: u64,
    /// Indexed by castling-right bitmask (0..15).
    pub castles: [u64; 16],
    /// Indexed by en-passant file (0..7).
    pub ep: [u64; 8],
}

impl Zobrist {
    fn new() -> Zobrist {
        let mut rng = Rng::new(0xC0FFEE_1234_5678);
        let mut pieces = [[0u64; 64]; 15];
        for p in 1..=14usize {
            for s in 0..64usize {
                pieces[p][s] = rng.next_u64();
            }
        }
        let mut castles = [0u64; 16];
        for c in 0..16usize {
            castles[c] = rng.next_u64();
        }
        let mut ep = [0u64; 8];
        for f in 0..8usize {
            ep[f] = rng.next_u64();
        }
        Zobrist {
            pieces,
            side: rng.next_u64(),
            castles,
            ep,
        }
    }
}

static ZOBRIST: OnceLock<Zobrist> = OnceLock::new();

pub fn zobrist() -> &'static Zobrist {
    ZOBRIST.get_or_init(Zobrist::new)
}