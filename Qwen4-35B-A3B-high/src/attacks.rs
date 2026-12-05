//! Precomputed attack tables for leapers (knights, kings), plus ray-walking
//! helpers used to build the magic bitboard sliding attacks.

use crate::types::{file_of, rank_of, sq_bb, Square};

const fn build_knight_atks() -> [u64; 64] {
    let mut t = [0u64; 64];
    let mut i = 0usize;
    while i < 64 {
        let f = (i % 8) as i32;
        let r = (i / 8) as i32;
        let deltas = [
            (1i32, 2i32),
            (2, 1),
            (2, -1),
            (1, -2),
            (-1, -2),
            (-2, -1),
            (-2, 1),
            (-1, 2),
        ];
        let mut d = 0;
        while d < 8 {
            let nf = f + deltas[d].0;
            let nr = r + deltas[d].1;
            if nf >= 0 && nf < 8 && nr >= 0 && nr < 8 {
                t[i] |= 1u64 << ((nr as u32) * 8 + nf as u32);
            }
            d += 1;
        }
        i += 1;
    }
    t
}

const fn build_king_atks() -> [u64; 64] {
    let mut t = [0u64; 64];
    let mut i = 0usize;
    while i < 64 {
        let f = (i % 8) as i32;
        let r = (i / 8) as i32;
        let deltas = [
            (1i32, 0i32),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ];
        let mut d = 0;
        while d < 8 {
            let nf = f + deltas[d].0;
            let nr = r + deltas[d].1;
            if nf >= 0 && nf < 8 && nr >= 0 && nr < 8 {
                t[i] |= 1u64 << ((nr as u32) * 8 + nf as u32);
            }
            d += 1;
        }
        i += 1;
    }
    t
}

pub const KNIGHT_ATKS: [u64; 64] = build_knight_atks();
pub const KING_ATKS: [u64; 64] = build_king_atks();

/// Bitboard of squares attacked by a pawn of `color` standing on `s`.
/// White moves toward higher ranks (s+7 / s+9); black toward lower (s-7 / s-9).
#[inline]
pub fn pawn_attacks(s: Square, color: u8) -> u64 {
    let f = file_of(s);
    let mut atk = 0u64;
    if color == 0 {
        if f > 0 {
            atk |= sq_bb(s + 7);
        }
        if f < 7 {
            atk |= sq_bb(s + 9);
        }
    } else {
        if f > 0 {
            atk |= sq_bb(s - 9);
        }
        if f < 7 {
            atk |= sq_bb(s - 7);
        }
    }
    atk
}

/// Ray directions as (file_delta, rank_delta) pairs.
pub const ROOK_DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
pub const BISHOP_DIRS: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

/// Sliding attack from `s` along one ray direction, stopping after an
/// occupied square (which is included in the attack set).
#[inline]
fn ray_attack(s: Square, df: i32, dr: i32, occ: u64) -> u64 {
    let mut atk = 0u64;
    let mut f = file_of(s) as i32 + df;
    let mut r = rank_of(s) as i32 + dr;
    while f >= 0 && f < 8 && r >= 0 && r < 8 {
        let ss = (r as u32) * 8 + f as u32;
        atk |= sq_bb(ss);
        if occ & sq_bb(ss) != 0 {
            break;
        }
        f += df;
        r += dr;
    }
    atk
}

/// Full rook attacks for occupancy `occ` (ray-walked; used by magic setup
/// and by direct-attack queries).
pub fn rook_attacks(s: Square, occ: u64) -> u64 {
    let mut atk = 0u64;
    for &(df, dr) in ROOK_DIRS.iter() {
        atk |= ray_attack(s, df, dr, occ);
    }
    atk
}

/// Full bishop attacks for occupancy `occ`.
pub fn bishop_attacks(s: Square, occ: u64) -> u64 {
    let mut atk = 0u64;
    for &(df, dr) in BISHOP_DIRS.iter() {
        atk |= ray_attack(s, df, dr, occ);
    }
    atk
}

/// Queen attacks = rook + bishop.
#[inline]
pub fn queen_attacks(s: Square, occ: u64) -> u64 {
    rook_attacks(s, occ) | bishop_attacks(s, occ)
}