//! Classic evaluation function: material + piece-square tables + modest
//! pawn-structure and mobility terms.
//!
//! Tables are stored as indexed [rank*8 + file] with rank 0 = chess rank 1
//! (white home row) and rank 7 = chess rank 8 for White. Black pieces mirror
//! by using `63 - sq`.

use crate::board::{Board, PAWN, KNIGHT, BISHOP, ROOK, QUEEN, KING, WHITE, BLACK, EMPTY, lsb, rook_attacks_sq, bishop_attacks_sq, knight_attacks_sq, queen_attacks_sq};

const MATERIAL: [i32; 7] = [0, 100, 320, 330, 500, 900, 0];

// Pawn table (rank 1 first)
const PST_PAWN: [i32; 64] = [
    0, 0, 0, 0, 0, 0, 0, 0,        // rank 1
    5, 10, 10, -20, -20, 10, 10, 5, // rank 2
    5, -5, -10, 0, 0, -10, -5, 5,   // rank 3
    0, 0, 0, 20, 20, 0, 0, 0,       // rank 4
    5, 5, 10, 25, 25, 10, 5, 5,     // rank 5
    10, 10, 20, 30, 30, 20, 10, 10, // rank 6
    50, 50, 50, 50, 50, 50, 50, 50, // rank 7
    0, 0, 0, 0, 0, 0, 0, 0,         // rank 8
];

// Knight table (rank 1 first)
const PST_KNIGHT: [i32; 64] = [
    -50, -40, -30, -30, -30, -30, -40, -50, // rank 1
    -40, -20, 0, 5, 5, 0, -20, -40,         // rank 2
    -30, 5, 10, 15, 15, 10, 5, -30,         // rank 3
    -30, 0, 15, 20, 20, 15, 0, -30,         // rank 4
    -30, 5, 15, 20, 20, 15, 5, -30,         // rank 5
    -30, 0, 10, 15, 15, 10, 0, -30,         // rank 6
    -40, -20, 0, 0, 0, 0, -20, -40,         // rank 7
    -50, -40, -30, -30, -30, -30, -40, -50, // rank 8
];

// Bishop table (rank 1 first)
const PST_BISHOP: [i32; 64] = [
    -20, -10, -10, -10, -10, -10, -10, -20, // rank 1
    -10, 5, 0, 0, 0, 0, 5, -10,             // rank 2
    -10, 10, 10, 10, 10, 10, 0, -10,        // rank 3
    -10, 0, 10, 10, 10, 10, 0, -10,         // rank 4
    -10, 5, 5, 10, 10, 5, 5, -10,           // rank 5
    -10, 0, 5, 10, 10, 5, 0, -10,           // rank 6
    -10, 0, 0, 0, 0, 0, 0, -10,             // rank 7
    -20, -10, -10, -10, -10, -10, -10, -20, // rank 8
];

// Rook table (rank 1 first)
const PST_ROOK: [i32; 64] = [
    0, 0, 0, 5, 5, 0, 0, 0,          // rank 1
    -5, 0, 0, 0, 0, 0, 0, -5,        // rank 2
    -5, 0, 0, 0, 0, 0, 0, -5,        // rank 3
    -5, 0, 0, 0, 0, 0, 0, -5,        // rank 4
    -5, 0, 0, 0, 0, 0, 0, -5,        // rank 5
    -5, 0, 0, 0, 0, 0, 0, -5,        // rank 6
    5, 10, 10, 10, 10, 10, 10, 5,    // rank 7
    0, 0, 0, 0, 0, 0, 0, 0,          // rank 8
];

// Queen table (rank 1 first)
const PST_QUEEN: [i32; 64] = [
    -20, -10, -10, -5, -5, -10, -10, -20, // rank 1
    -10, 0, 5, 0, 0, 0, 0, -10,           // rank 2
    -10, 5, 5, 5, 5, 5, 0, -10,           // rank 3
    0, 0, 5, 5, 5, 5, 0, -5,              // rank 4
    -5, 0, 5, 5, 5, 5, 0, -5,             // rank 5
    -10, 0, 5, 5, 5, 5, 0, -10,           // rank 6
    -10, 0, 0, 0, 0, 0, 0, -10,           // rank 7
    -20, -10, -10, -5, -5, -10, -10, -20, // rank 8
];

// King middlegame table (rank 1 first)
const PST_KING_MG: [i32; 64] = [
    20, 30, 10, 0, 0, 10, 30, 20,     // rank 1
    20, 20, 0, 0, 0, 0, 20, 20,       // rank 2
    -10, -20, -20, -20, -20, -20, -20, -10, // rank 3
    -20, -30, -30, -40, -40, -30, -30, -20, // rank 4
    -30, -40, -40, -50, -50, -40, -40, -30, // rank 5
    -30, -40, -40, -50, -50, -40, -40, -30, // rank 6
    -30, -40, -40, -50, -50, -40, -40, -30, // rank 7
    -30, -40, -40, -50, -50, -40, -40, -30, // rank 8
];

// King endgame table (rank 1 first)
const PST_KING_EG: [i32; 64] = [
    -50, -40, -30, -20, -20, -30, -40, -50, // rank 1
    -30, -30, 0, 0, 0, 0, -30, -30,         // rank 2
    -30, -10, 20, 30, 30, 20, -10, -30,     // rank 3
    -30, -10, 30, 40, 40, 30, -10, -30,     // rank 4
    -30, -10, 30, 40, 40, 30, -10, -30,     // rank 5
    -30, -10, 20, 30, 30, 20, -10, -30,     // rank 6
    -30, -20, -10, 0, 0, -10, -20, -30,     // rank 7
    -50, -40, -30, -20, -20, -30, -40, -50, // rank 8
];

fn pst_for(piece: u8, endgame: bool) -> &'static [i32; 64] {
    match piece {
        PAWN => &PST_PAWN,
        KNIGHT => &PST_KNIGHT,
        BISHOP => &PST_BISHOP,
        ROOK => &PST_ROOK,
        QUEEN => &PST_QUEEN,
        KING => {
            if endgame {
                &PST_KING_EG
            } else {
                &PST_KING_MG
            }
        }
        _ => &PST_PAWN,
    }
}

/// Summary of a piece-square table value for `color` on `sq`.
#[inline]
fn pst_eval(table: &'static [i32; 64], color: u8, sq: usize) -> i32 {
    if color == WHITE {
        table[sq]
    } else {
        table[63 - sq]
    }
}

/// Count pawns on each file for structure terms.
fn pawn_structure(board: &Board, color: u8) -> i32 {
    let mut file_count = [0u8; 8];
    let pawn_b = board.pieces[color as usize * 7 + PAWN as usize];
    let enemy_pawns = board.pieces[(1 - color) as usize * 7 + PAWN as usize];
    let mut file_bits: [u64; 8] = [0u64; 8];
    let mut bb = pawn_b;
    while bb != 0 {
        let s = lsb(bb);
        bb &= bb - 1;
        let f = s % 8;
        file_count[f] += 1;
        file_bits[f] |= 1u64 << s;
    }
    let mut total = 0i32;
    for f in 0..8 {
        if file_count[f] == 0 {
            continue;
        }
        // doubled: penalize extra pawns on this file
        if file_count[f] > 1 {
            total -= 15 * (file_count[f] as i32 - 1);
        }
        // isolated: no pawns on adjacent files
        let has_adj = (f > 0 && file_count[f - 1] > 0) || (f < 7 && file_count[f + 1] > 0);
        if !has_adj {
            total -= 12;
        }
        // passed: no enemy pawn on same file or adjacent files ahead of any of our pawns
        let mut passed = true;
        let mut ebits = enemy_pawns;
        while ebits != 0 {
            let s = lsb(ebits);
            ebits &= ebits - 1;
            let ef = s % 8;
            if ef == f || (f > 0 && ef == f - 1) || (f < 7 && ef == f + 1) {
                let enemy_rank = (s / 8) as i32;
                let mut my_bb = file_bits[f];
                while my_bb != 0 {
                    let ms = lsb(my_bb);
                    my_bb &= my_bb - 1;
                    let my_rank = (ms / 8) as i32;
                    let is_ahead = if color == WHITE {
                        enemy_rank > my_rank
                    } else {
                        enemy_rank < my_rank
                    };
                    if is_ahead {
                        passed = false;
                        break;
                    }
                }
                if !passed {
                    break;
                }
            }
        }
        if passed {
            let mut bonus = 0i32;
            let mut my_bb = file_bits[f];
            while my_bb != 0 {
                let ms = lsb(my_bb);
                my_bb &= my_bb - 1;
                let my_rank = (ms / 8) as i32;
                let forward = if color == WHITE { my_rank } else { 7 - my_rank };
                bonus += 6 + forward * 2;
            }
            total += bonus;
        }
    }
    total
}

/// Count mobility squares for a color (knights, sliders).
fn mobility(board: &Board, color: u8) -> i32 {
    let occ = board.occupied();
    let own = if color == WHITE { board.white_occ() } else { board.black_occ() };
    let mut total = 0i32;
    // knights
    let knights = board.pieces[color as usize * 7 + KNIGHT as usize];
    let mut bb = knights;
    while bb != 0 {
        let s = lsb(bb);
        bb &= bb - 1;
        total += (knight_attacks_sq(s) & !own).count_ones() as i32;
    }
    // bishops
    let bishops = board.pieces[color as usize * 7 + BISHOP as usize];
    let mut bb = bishops;
    while bb != 0 {
        let s = lsb(bb);
        bb &= bb - 1;
        total += (bishop_attacks_sq(occ, s) & !own).count_ones() as i32;
    }
    // rooks
    let rooks = board.pieces[color as usize * 7 + ROOK as usize];
    let mut bb = rooks;
    while bb != 0 {
        let s = lsb(bb);
        bb &= bb - 1;
        total += (rook_attacks_sq(occ, s) & !own).count_ones() as i32;
    }
    // queens
    let queens = board.pieces[color as usize * 7 + QUEEN as usize];
    let mut bb = queens;
    while bb != 0 {
        let s = lsb(bb);
        bb &= bb - 1;
        total += (queen_attacks_sq(occ, s) & !own).count_ones() as i32;
    }
    total
}

/// Evaluate the board from White's perspective (positive = White better).
pub fn evaluate(board: &Board) -> i32 {
    let total_material = piece_total(board);

    // Determine endgame (few pieces remaining). Kingdom PST swaps.
    let queens = (board.pieces[WHITE as usize * 7 + QUEEN as usize]
        | board.pieces[BLACK as usize * 7 + QUEEN as usize]).count_ones();
    let endgame = queens == 0 && total_material <= 1400;

    let mut white_score = 0i32;
    let mut black_score = 0i32;

    // piece-square + material
    for i in 1..7 {
        let piece = i as u8;
        if piece == EMPTY {
            continue;
        }
        let value = MATERIAL[piece as usize];
        let pst = pst_for(piece, endgame);
        // white pieces
        let mut w = board.pieces[WHITE as usize * 7 + piece as usize];
        while w != 0 {
            let s = lsb(w);
            w &= w - 1;
            if piece == KING {
                white_score += pst_eval(pst, WHITE, s);
            } else {
                white_score += value + pst_eval(pst, WHITE, s);
            }
        }
        let mut b = board.pieces[BLACK as usize * 7 + piece as usize];
        while b != 0 {
            let s = lsb(b);
            b &= b - 1;
            if piece == KING {
                black_score += pst_eval(pst, BLACK, s);
            } else {
                black_score += value + pst_eval(pst, BLACK, s);
            }
        }
    }

    // structure terms
    white_score += pawn_structure(board, WHITE);
    black_score += pawn_structure(board, BLACK);

    // mobility (knights and sliders)
    let mobility_w = mobility(board, WHITE);
    let mobility_b = mobility(board, BLACK);
    white_score += mobility_w;
    black_score += mobility_b;

    // total
    white_score - black_score
}

fn piece_total(board: &Board) -> i32 {
    let mut total = 0i32;
    for color in 0..2 {
        for piece in 1..7 {
            let b = board.pieces[color * 7 + piece as usize];
            if b != 0 {
                total += MATERIAL[piece as usize] * b.count_ones() as i32;
            }
        }
    }
    total
}
