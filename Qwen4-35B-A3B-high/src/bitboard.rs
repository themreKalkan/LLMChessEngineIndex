//! Bitboard utilities: file/rank masks, least-significant-bit helpers,
//! pawn attack maps, and small popcounts.

use crate::types::{file_of, rank_of, Square};

pub const FILE_A: u64 = 0x0101010101010101;
pub const FILE_B: u64 = FILE_A << 1;
pub const FILE_C: u64 = FILE_A << 2;
pub const FILE_D: u64 = FILE_A << 3;
pub const FILE_E: u64 = FILE_A << 4;
pub const FILE_F: u64 = FILE_A << 5;
pub const FILE_G: u64 = FILE_A << 6;
pub const FILE_H: u64 = FILE_A << 7;

pub const FILE_ABC: u64 = FILE_A | FILE_B | FILE_C;
pub const FILE_ABC_D: u64 = FILE_ABC | FILE_D;
pub const FILE_EFG_H: u64 = FILE_E | FILE_F | FILE_G | FILE_H;
pub const FILE_D_EFG: u64 = FILE_D | FILE_EFG_H;

pub const RANK_1: u64 = 0xFF;
pub const RANK_2: u64 = RANK_1 << 8;
pub const RANK_3: u64 = RANK_1 << 16;
pub const RANK_4: u64 = RANK_1 << 24;
pub const RANK_5: u64 = RANK_1 << 32;
pub const RANK_6: u64 = RANK_1 << 40;
pub const RANK_7: u64 = RANK_1 << 48;
pub const RANK_8: u64 = RANK_1 << 56;

pub const NOT_FILE_A: u64 = !FILE_A;
pub const NOT_FILE_H: u64 = !FILE_H;

#[inline]
pub fn file_bb(f: u32) -> u64 {
    FILE_A << f
}

#[inline]
pub fn rank_bb(r: u32) -> u64 {
    RANK_1 << (r * 8)
}

/// Index of the least significant set bit (0..63). Undefined for bb == 0.
#[inline]
pub fn lsb(bb: u64) -> Square {
    bb.trailing_zeros()
}

/// Remove and return the least significant set bit.
#[inline]
pub fn pop_lsb(bb: &mut u64) -> Square {
    let s = bb.trailing_zeros();
    *bb &= *bb - 1;
    s
}

#[inline]
pub fn bit_count(bb: u64) -> u32 {
    bb.count_ones()
}

/// Parity of (file + rank) for a square; 1 means a light square.
/// Derivation: (sq >> 3) ^ sq has low bit == (rank ^ file) low bit... verified:
/// a1(0)->0 dark, b1(1)->1 light, a2(8)->1 light, b2(9)->0 dark.
#[inline]
pub const fn is_light_square(s: Square) -> bool {
    (((s >> 3) ^ s) & 1) == 1
}

/// True if the two squares have opposite square colors.
#[inline]
pub const fn opposite_colors(a: Square, b: Square) -> bool {
    is_light_square(a) != is_light_square(b)
}

#[inline]
pub const fn same_color(a: Square, b: Square) -> bool {
    is_light_square(a) == is_light_square(b)
}

/// Squares attacked by white pawns standing on `bb`.
#[inline]
pub fn white_pawn_attacks(bb: u64) -> u64 {
    ((bb << 7) & !FILE_H) | ((bb << 9) & !FILE_A)
}

/// Squares attacked by black pawns standing on `bb`.
#[inline]
pub fn black_pawn_attacks(bb: u64) -> u64 {
    ((bb >> 7) & !FILE_A) | ((bb >> 9) & !FILE_H)
}

/// Distance between two files (0..7).
#[inline]
pub fn file_distance(a: Square, b: Square) -> u32 {
    (file_of(a) as i32 - file_of(b) as i32).unsigned_abs()
}

/// Manhattan-ish distance helper used by king safety / passed pawn logic.
#[inline]
pub fn square_distance(a: Square, b: Square) -> u32 {
    let df = file_distance(a, b);
    let dr = (rank_of(a) as i32 - rank_of(b) as i32).unsigned_abs();
    df.max(dr)
}