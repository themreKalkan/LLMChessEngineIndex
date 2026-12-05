//! Classic tapered evaluation: material + piece-square tables (midgame and
//! endgame), tapered by game phase, plus bishop pair, pawn structure
//! (doubled / isolated / passed), rook files, light mobility and a king
//! pawn-shield safety term. All tables written from scratch in the
//! textbook "simplified evaluation" style.
//!
//! PST layout: index 0 = a8 (top-left from White's view) ... 63 = h1,
//! i.e. board reading order. White pieces index the table directly
//! (mirrored so rank 8 is row 0), black pieces use the vertical mirror.

use crate::attacks::KNIGHT_ATKS;
use crate::bitboard::{file_bb, pop_lsb};
use crate::magic::magics;
use crate::position::Position;
use crate::types::*;

// --------------------------------------------------------------------------
// Piece-square tables (a8 first). Midgame / endgame per piece type.
// --------------------------------------------------------------------------

const PAWN_MG: [i32; 64] = [
     0,  0,  0,  0,  0,  0,  0,  0,
    50, 50, 50, 50, 50, 50, 50, 50,
    10, 10, 20, 30, 30, 20, 10, 10,
     5,  5, 10, 25, 25, 10,  5,  5,
     0,  0,  0, 20, 20,  0,  0,  0,
     5, -5,-10,  0,  0,-10, -5,  5,
     5, 10, 10,-20,-20, 10, 10,  5,
     0,  0,  0,  0,  0,  0,  0,  0,
];

const PAWN_EG: [i32; 64] = [
     0,   0,   0,   0,   0,   0,   0,   0,
    75,  75,  75,  75,  75,  75,  75,  75,
    50,  50,  50,  50,  50,  50,  50,  50,
    25,  25,  25,  25,  25,  25,  25,  25,
    10,  10,  10,  20,  20,  10,  10,  10,
     5,   5,   5,  15,  15,   5,   5,   5,
     5,   5,   5,   5,   5,   5,   5,   5,
     0,   0,   0,   0,   0,   0,   0,   0,
];

const KNIGHT_MG: [i32; 64] = [
    -50, -40, -30, -30, -30, -30, -40, -50,
    -40, -20,   0,   0,   0,   0, -20, -40,
    -30,   0,  10,  15,  15,  10,   0, -30,
    -30,   5,  15,  20,  20,  15,   5, -30,
    -30,   0,  15,  20,  20,  15,   0, -30,
    -30,   5,  10,  15,  15,  10,   5, -30,
    -40, -20,   0,   5,   5,   0, -20, -40,
    -50, -40, -30, -30, -30, -30, -40, -50,
];

const KNIGHT_EG: [i32; 64] = [
    -50, -40, -30, -30, -30, -30, -40, -50,
    -40, -20,   0,   0,   0,   0, -20, -40,
    -30,   0,   5,  10,  10,   5,   0, -30,
    -30,   5,  10,  15,  15,  10,   5, -30,
    -30,   0,  10,  15,  15,  10,   0, -30,
    -30,   5,  10,  10,  10,  10,   5, -30,
    -40, -20,   0,   0,   0,   0, -20, -40,
    -50, -40, -30, -30, -30, -30, -40, -50,
];

const BISHOP_MG: [i32; 64] = [
    -20, -10, -10, -10, -10, -10, -10, -20,
    -10,   0,   0,   0,   0,   0,   0, -10,
    -10,   0,   5,  10,  10,   5,   0, -10,
    -10,   5,   5,  10,  10,   5,   5, -10,
    -10,   0,  10,  10,  10,  10,   0, -10,
    -10,  10,  10,  10,  10,  10,  10, -10,
    -10,   5,   0,   0,   0,   0,   5, -10,
    -20, -10, -10, -10, -10, -10, -10, -20,
];

const BISHOP_EG: [i32; 64] = [
    -20, -10, -10, -10, -10, -10, -10, -20,
    -10,   0,   0,   0,   0,   0,   0, -10,
    -10,   0,   5,   5,   5,   5,   0, -10,
    -10,   5,   5,   5,   5,   5,   5, -10,
    -10,   0,   5,   5,   5,   5,   0, -10,
    -10,   0,   5,   5,   5,   5,   0, -10,
    -10,   0,   0,   0,   0,   0,   0, -10,
    -20, -10, -10, -10, -10, -10, -10, -20,
];

const ROOK_MG: [i32; 64] = [
     0,  0,  0,  0,  0,  0,  0,  0,
     5, 10, 10, 10, 10, 10, 10,  5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
     0,  0,  0,  5,  5,  0,  0,  0,
];

const ROOK_EG: [i32; 64] = [
     0,  0,  0,  0,  0,  0,  0,  0,
     5,  5,  5,  5,  5,  5,  5,  5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
     0,  0,  0,  0,  0,  0,  0,  0,
];

const QUEEN_MG: [i32; 64] = [
    -20, -10, -10, -5, -5,-10,-10,-20,
    -10,   0,   0,  0,  0,  0,  0, -10,
    -10,   0,   5,  5,  5,  5,  0, -10,
     -5,   0,   5,  5,  5,  5,  0,  -5,
      0,   0,   5,  5,  5,  5,  0,  -5,
    -10,   5,   5,  5,  5,  5,  0, -10,
    -10,   0,   5,  0,  0,  0,  0, -10,
    -20, -10, -10, -5, -5,-10,-10,-20,
];

const QUEEN_EG: [i32; 64] = QUEEN_MG;

const KING_MG: [i32; 64] = [
    -30, -40, -40, -50, -50, -40, -40, -30,
    -30, -40, -40, -50, -50, -40, -40, -30,
    -30, -40, -40, -50, -50, -40, -40, -30,
    -30, -40, -40, -50, -50, -40, -40, -30,
    -20, -30, -30, -40, -40, -30, -30, -20,
    -10, -20, -20, -20, -20, -20, -20, -10,
     20,  20,   0,  0,  0,  0,  0, 20,
     20,  30,  10,  0,  0, 10, 30, 20,
];

const KING_EG: [i32; 64] = [
    -50, -40, -30, -20, -20, -30, -40, -50,
    -30, -20, -10,   0,   0, -10, -20, -30,
    -30, -10,  20,  30,  30,  20, -10, -30,
    -30, -10,  30,  40,  40,  30, -10, -30,
    -30, -10,  30,  40,  40,  30, -10, -30,
    -30, -10,  20,  30,  30,  20, -10, -30,
    -30, -30,   0,   0,   0,   0, -30, -30,
    -50, -30, -30, -30, -30, -30, -30, -50,
];

/// Game-phase increment per piece type (index = piece type).
const PHASE_INC: [u32; 7] = [0, 0, 1, 1, 2, 4, 0];
const MAX_PHASE: i32 = 24;

/// Mobility weights per piece type (index = piece type), [mg, eg].
const MOBILITY_W: [(i32, i32); 7] = [(0, 0), (0, 0), (2, 2), (3, 3), (2, 3), (1, 1), (0, 0)];

#[inline]
fn pst_index(s: Square, color: u8) -> usize {
    let f = file_of(s);
    let r = rank_of(s);
    if color == WHITE {
        ((7 - r) * 8 + f) as usize
    } else {
        (r * 8 + f) as usize
    }
}

/// Full static evaluation in centipawns, from White's perspective.
pub fn evaluate(pos: &Position) -> i32 {
    let mut mg = 0i32;
    let mut eg = 0i32;
    let mut phase = 0i32;

    for color in [WHITE, BLACK] {
        let sign = if color == WHITE { 1 } else { -1 };
        let own_pawns = pos.piece_bb[make_piece(PAWN, color) as usize];

        // --- Pawns -------------------------------------------------------
        let mut bb = own_pawns;
        while bb != 0 {
            let s = pop_lsb(&mut bb);
            let idx = pst_index(s, color);
            mg += sign * piece_value(PAWN);
            eg += sign * piece_value(PAWN);
            mg += sign * PAWN_MG[idx];
            eg += sign * PAWN_EG[idx];
        }

        // --- Pawn structure ---------------------------------------------
        // File counts and isolated/doubled penalties.
        let mut file_counts = [0u32; 8];
        let mut pb = own_pawns;
        while pb != 0 {
            let s = pop_lsb(&mut pb);
            file_counts[file_of(s) as usize] += 1;
        }
        for f in 0..8 {
            if file_counts[f] > 1 {
                mg += sign * -10 * (file_counts[f] - 1) as i32;
                eg += sign * -18 * (file_counts[f] - 1) as i32;
            }
        }
        let mut pb = own_pawns;
        while pb != 0 {
            let s = pop_lsb(&mut pb);
            let f = file_of(s);
            let mut adjacent = 0u64;
            if f > 0 {
                adjacent |= file_bb(f - 1);
            }
            if f < 7 {
                adjacent |= file_bb(f + 1);
            }
            if own_pawns & adjacent == 0 {
                mg += sign * -12;
                eg += sign * -14;
            }
            // Passed pawn: no enemy pawn on the three nearby files ahead.
            let enemy_pawns = pos.piece_bb[make_piece(PAWN, other(color)) as usize];
            let r = rank_of(s);
            let mut ahead = 0u64;
            if f > 0 {
                ahead |= file_bb(f - 1);
            }
            ahead |= file_bb(f);
            if f < 7 {
                ahead |= file_bb(f + 1);
            }
            let ranks_ahead = if color == WHITE {
                // ranks strictly above r
                if r >= 7 {
                    0
                } else {
                    !0u64 << ((r + 1) * 8)
                }
            } else {
                // ranks strictly below r
                (1u64 << (r * 8)) - 1
            };
            if enemy_pawns & ahead & ranks_ahead == 0 {
                let rank_bonus = if color == WHITE { r as i32 } else { 7 - r as i32 };
                mg += sign * (5 + rank_bonus * 8);
                eg += sign * (10 + rank_bonus * 15);
            }
        }

        // --- Knights / bishops -------------------------------------------
        let mut bb = pos.piece_bb[make_piece(KNIGHT, color) as usize];
        while bb != 0 {
            let s = pop_lsb(&mut bb);
            let idx = pst_index(s, color);
            mg += sign * piece_value(KNIGHT);
            eg += sign * piece_value(KNIGHT);
            mg += sign * KNIGHT_MG[idx];
            eg += sign * KNIGHT_EG[idx];
            mg += sign * MOBILITY_W[KNIGHT as usize].0 * mobility(pos, s, color, knight_atks(s));
            eg += sign * MOBILITY_W[KNIGHT as usize].1 * mobility(pos, s, color, knight_atks(s));
        }
        let mut bb = pos.piece_bb[make_piece(BISHOP, color) as usize];
        while bb != 0 {
            let s = pop_lsb(&mut bb);
            let idx = pst_index(s, color);
            mg += sign * piece_value(BISHOP);
            eg += sign * piece_value(BISHOP);
            mg += sign * BISHOP_MG[idx];
            eg += sign * BISHOP_EG[idx];
            let occ = pos.occupancy();
            let atk = magics().bishop_attack(s, occ);
            mg += sign * MOBILITY_W[BISHOP as usize].0 * mobility(pos, s, color, atk);
            eg += sign * MOBILITY_W[BISHOP as usize].1 * mobility(pos, s, color, atk);
        }
        // Bishop pair.
        if pos.piece_bb[make_piece(BISHOP, color) as usize].count_ones() >= 2 {
            mg += sign * 30;
            eg += sign * 50;
        }

        // --- Rooks ---------------------------------------------------------
        let mut bb = pos.piece_bb[make_piece(ROOK, color) as usize];
        while bb != 0 {
            let s = pop_lsb(&mut bb);
            let idx = pst_index(s, color);
            mg += sign * piece_value(ROOK);
            eg += sign * piece_value(ROOK);
            mg += sign * ROOK_MG[idx];
            eg += sign * ROOK_EG[idx];
            let occ = pos.occupancy();
            let atk = magics().rook_attack(s, occ);
            mg += sign * MOBILITY_W[ROOK as usize].0 * mobility(pos, s, color, atk);
            eg += sign * MOBILITY_W[ROOK as usize].1 * mobility(pos, s, color, atk);
            // File openness.
            let f = file_of(s);
            let file = file_bb(f);
            let own_on_file = own_pawns & file;
            let enemy_on_file = pos.piece_bb[make_piece(PAWN, other(color)) as usize] & file;
            if enemy_on_file == 0 {
                if own_on_file == 0 {
                    mg += sign * 18; // open file
                    eg += sign * 8;
                } else {
                    mg += sign * 8; // semi-open
                    eg += sign * 4;
                }
            }
            // Rook on the 7th rank (enemy back ranks).
            let seventh_rank = if color == WHITE { 6 } else { 1 };
            if rank_of(s) == seventh_rank {
                mg += sign * 12;
                eg += sign * 8;
            }
        }

        // --- Queen ---------------------------------------------------------
        let mut bb = pos.piece_bb[make_piece(QUEEN, color) as usize];
        while bb != 0 {
            let s = pop_lsb(&mut bb);
            let idx = pst_index(s, color);
            mg += sign * piece_value(QUEEN);
            eg += sign * piece_value(QUEEN);
            mg += sign * QUEEN_MG[idx];
            eg += sign * QUEEN_EG[idx];
            let occ = pos.occupancy();
            let atk = magics().queen_attack(s, occ);
            mg += sign * MOBILITY_W[QUEEN as usize].0 * mobility(pos, s, color, atk);
            eg += sign * MOBILITY_W[QUEEN as usize].1 * mobility(pos, s, color, atk);
        }

        // --- King ------------------------------------------------------------
        let k = pos.king_sq[color as usize];
        if k != NO_SQ {
            let idx = pst_index(k, color);
            mg += sign * KING_MG[idx];
            eg += sign * KING_EG[idx];
            // Pawn shield.
            let f = file_of(k);
            let r = rank_of(k);
            let mut shield_files = 0u64;
            if f > 0 {
                shield_files |= file_bb(f - 1);
            }
            shield_files |= file_bb(f);
            if f < 7 {
                shield_files |= file_bb(f + 1);
            }
            let pawns = pos.piece_bb[make_piece(PAWN, color) as usize] & shield_files;
            let mut shield = 0i32;
            let mut pb = pawns;
            while pb != 0 {
                let s = pop_lsb(&mut pb);
                let dr = if color == WHITE {
                    rank_of(s) as i32 - r as i32
                } else {
                    r as i32 - rank_of(s) as i32
                };
                match dr {
                    1 => shield += 10,
                    2 => shield += 4,
                    _ => {}
                }
            }
            if shield == 0 {
                shield -= 30;
            }
            // In the endgame the shield matters much less.
            mg += sign * shield;
            eg += sign * (shield / 3);
        }

        // Phase.
        for t in 1..=5 {
            phase += (PHASE_INC[t] * pos.piece_bb[make_piece(t as Piece, color) as usize].count_ones()) as i32;
        }
    }

    // Taper.
    phase = phase.min(MAX_PHASE);
    (mg * phase + eg * (MAX_PHASE - phase)) / MAX_PHASE
}

#[inline]
fn knight_atks(s: Square) -> u64 {
    KNIGHT_ATKS[s as usize]
}

/// Number of squares attacked by a piece on `s` that are not occupied by
/// own pieces and not the king square of the mover's own king... (simple
/// version: exclude own-occupied squares only).
#[inline]
fn mobility(pos: &Position, _s: Square, color: u8, atk: u64) -> i32 {
    let own = pos.side_bb(color);
    (atk & !own).count_ones() as i32
}

/// Convenience for tests/UCI: evaluation from the side-to-move's view.
pub fn evaluate_for_side(pos: &Position) -> i32 {
    let w = evaluate(pos);
    if pos.side == WHITE {
        w
    } else {
        -w
    }
}