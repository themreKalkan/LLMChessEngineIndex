//! Sliding-attack tables for rooks and bishops.
//!
//! Instead of searching random "magic" multipliers — which can take
//! effectively forever for the 12-bit corner rook masks — the tables are
//! indexed with a *parallel bit extract* (pext): the occupancy bits that sit
//! at the mask's set positions are packed into a dense index in `[0, 2^n)`
//! where `n` is the number of relevant occupancy bits. For `occ ⊆ mask` this
//! is a bijection, so the table is collision-free by construction: no search,
//! and initialization is guaranteed to finish in microseconds per square.
//!
//! On x86-64 with BMI2 the hardware `pext` instruction (3 cycles) is used;
//! otherwise a small software fallback runs. Either way a lookup is one index
//! computation plus one table access.

use crate::attacks::{bishop_attacks, rook_attacks, BISHOP_DIRS, ROOK_DIRS};
use crate::bitboard::bit_count;
use crate::types::{file_of, rank_of, sq_bb, Square};
use std::sync::OnceLock;

/// Extract the bits of `v` that lie at the set positions of `mask`, packing
/// them into the low bits of the result. For `v ⊆ mask` this is a bijection
/// onto `[0, 2^popcount(mask))`, which is exactly what a collision-free
/// attack-table index needs.
#[inline]
fn pext(v: u64, mask: u64) -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        if std::is_x86_feature_detected!("bmi2") {
            // SAFETY: guarded by the runtime feature check above.
            return unsafe { pext_hw(v, mask) };
        }
    }
    pext_software(v, mask)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "bmi2")]
unsafe fn pext_hw(v: u64, mask: u64) -> u64 {
    // SAFETY: `pext_hw` is an `unsafe fn` only ever called behind the runtime
    // BMI2 check in `pext`, and the `#[target_feature]` attribute guarantees
    // the instruction is available, so no extra `unsafe` block is needed here.
    core::arch::x86_64::_pext_u64(v, mask)
}

/// Portable pext: walk the set bits of `mask` from the LSB, and for each one
/// that is also set in `v`, set the next low output bit.
fn pext_software(v: u64, mask: u64) -> u64 {
    let mut result = 0u64;
    let mut m = mask;
    let mut bit = 0u32;
    while m != 0 {
        let lb = m & m.wrapping_neg(); // lowest set bit of mask
        if v & lb != 0 {
            result |= 1u64 << bit;
        }
        bit += 1;
        m &= m.wrapping_sub(1); // clear lowest set bit of mask
    }
    result
}

#[derive(Debug)]
pub struct Magic {
    mask: u64,
    table: Vec<u64>,
}

impl Magic {
    #[inline]
    pub fn attack(&self, occ: u64) -> u64 {
        let idx = pext(occ & self.mask, self.mask) as usize;
        debug_assert!(idx < self.table.len());
        self.table[idx]
    }
}

pub struct MagicBoard {
    pub rook: [Magic; 64],
    pub bishop: [Magic; 64],
}

/// Relevant-occupancy mask for a rook on `s`: every square on its rank/file
/// except the board-edge square at the end of each ray.
fn rook_mask(s: Square) -> u64 {
    let mut m = 0u64;
    for &(df, dr) in ROOK_DIRS.iter() {
        m |= ray_mask(s, df, dr);
    }
    m
}

/// Relevant-occupancy mask for a bishop on `s`.
fn bishop_mask(s: Square) -> u64 {
    let mut m = 0u64;
    for &(df, dr) in BISHOP_DIRS.iter() {
        m |= ray_mask(s, df, dr);
    }
    m
}

/// Squares along one ray from `s`, excluding the edge square (a piece there
/// never changes the attack set beyond itself being the ray's end).
fn ray_mask(s: Square, df: i32, dr: i32) -> u64 {
    let mut m = 0u64;
    let mut f = file_of(s) as i32 + df;
    let mut r = rank_of(s) as i32 + dr;
    while f >= 0 && f < 8 && r >= 0 && r < 8 {
        let nf = f + df;
        let nr = r + dr;
        if nf < 0 || nf >= 8 || nr < 0 || nr >= 8 {
            break; // current square is the ray's edge -> exclude
        }
        m |= sq_bb((r as u32) * 8 + f as u32);
        f = nf;
        r = nr;
    }
    m
}

/// Build the attack table for one slider square: enumerate every occupancy
/// subset of `mask`, ray-walk its attack bitboard, and store it at the pext
/// index. O(2^n) ray walks with n <= 12 — microseconds, no search.
fn build_table(s: Square, mask: u64, is_rook: bool) -> Magic {
    let n = bit_count(mask);
    let mut table = vec![0u64; 1usize << n];
    let mut occ = mask;
    loop {
        let atk = if is_rook {
            rook_attacks(s, occ)
        } else {
            bishop_attacks(s, occ)
        };
        table[pext(occ, mask) as usize] = atk;
        if occ == 0 {
            break;
        }
        occ = (occ - 1) & mask;
    }
    Magic { mask, table }
}

impl MagicBoard {
    pub fn new() -> MagicBoard {
        let rook: Vec<Magic> = (0..64u32)
            .map(|s| build_table(s, rook_mask(s), true))
            .collect();
        let bishop: Vec<Magic> = (0..64u32)
            .map(|s| build_table(s, bishop_mask(s), false))
            .collect();
        MagicBoard {
            rook: rook.try_into().expect("64 rook tables"),
            bishop: bishop.try_into().expect("64 bishop tables"),
        }
    }

    #[inline]
    pub fn rook_attack(&self, s: Square, occ: u64) -> u64 {
        self.rook[s as usize].attack(occ)
    }

    #[inline]
    pub fn bishop_attack(&self, s: Square, occ: u64) -> u64 {
        self.bishop[s as usize].attack(occ)
    }

    #[inline]
    pub fn queen_attack(&self, s: Square, occ: u64) -> u64 {
        self.rook_attack(s, occ) | self.bishop_attack(s, occ)
    }
}

static MAGICS: OnceLock<MagicBoard> = OnceLock::new();

/// Process-wide sliding attack tables (generated once, on first use).
pub fn magics() -> &'static MagicBoard {
    MAGICS.get_or_init(MagicBoard::new)
}