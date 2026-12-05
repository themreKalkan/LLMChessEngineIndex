//! Bitboard board representation, move generation, make/unmake, FEN parsing.
//!
//! Square indexing: index = rank*8 + file, rank 0 = chess rank 1 (White home).
//! Bitboard bit i corresponds to index i.

#![allow(dead_code)]

use std::sync::Arc;

pub const WHITE: u8 = 0;
pub const BLACK: u8 = 1;

pub const EMPTY: u8 = 0;
pub const PAWN: u8 = 1;
pub const KNIGHT: u8 = 2;
pub const BISHOP: u8 = 3;
pub const ROOK: u8 = 4;
pub const QUEEN: u8 = 5;
pub const KING: u8 = 6;

pub const NO_PROMO: u8 = 0;
pub const PROMO_KNIGHT: u8 = 1;
pub const PROMO_BISHOP: u8 = 2;
pub const PROMO_ROOK: u8 = 3;
pub const PROMO_QUEEN: u8 = 4;

pub const WK_CASTLE: u8 = 1; // white kingside
pub const WQ_CASTLE: u8 = 2; // white queenside
pub const BK_CASTLE: u8 = 4; // black kingside
pub const BQ_CASTLE: u8 = 8; // black queenside

const FILE0_MASK: u64 = 0x0101010101010101;
const FILE7_MASK: u64 = 0x8080808080808080;

pub fn promo_piece(p: u8) -> u8 {
    match p {
        PROMO_KNIGHT => KNIGHT,
        PROMO_BISHOP => BISHOP,
        PROMO_ROOK => ROOK,
        PROMO_QUEEN => QUEEN,
        _ => QUEEN,
    }
}

pub fn material_value(piece: u8) -> i32 {
    match piece {
        PAWN => 100,
        KNIGHT => 320,
        BISHOP => 330,
        ROOK => 500,
        QUEEN => 900,
        _ => 0,
    }
}

#[inline]
pub fn lsb(b: u64) -> usize {
    b.trailing_zeros() as usize
}

#[inline]
pub fn pawn_attacks(b: u64, white: bool) -> u64 {
    if white {
        ((b & !FILE0_MASK) << 7) | ((b & !FILE7_MASK) << 9)
    } else {
        ((b & !FILE0_MASK) >> 9) | ((b & !FILE7_MASK) >> 7)
    }
}

#[inline]
pub fn knight_attacks_sq(sq: usize) -> u64 {
    let r = (sq / 8) as i32;
    let f = (sq % 8) as i32;
    let mut out = 0u64;
    const D: [(i32, i32); 8] = [
        (2, 1), (2, -1), (-2, 1), (-2, -1),
        (1, 2), (1, -2), (-1, 2), (-1, -2),
    ];
    for (dr, df) in D {
        let nr = r + dr;
        let nf = f + df;
        if nr >= 0 && nr < 8 && nf >= 0 && nf < 8 {
            out |= 1u64 << (nr * 8 + nf);
        }
    }
    out
}

#[inline]
pub fn king_attacks_sq(sq: usize) -> u64 {
    let r = (sq / 8) as i32;
    let f = (sq % 8) as i32;
    let mut out = 0u64;
    for dr in -1..2 {
        for df in -1..2 {
            if dr == 0 && df == 0 {
                continue;
            }
            let nr = r + dr;
            let nf = f + df;
            if nr >= 0 && nr < 8 && nf >= 0 && nf < 8 {
                out |= 1u64 << (nr * 8 + nf);
            }
        }
    }
    out
}

#[inline]
pub fn rook_attacks_sq(occupied: u64, sq: usize) -> u64 {
    let r = (sq / 8) as i32;
    let f = (sq % 8) as i32;
    let mut out = 0u64;
    // north
    let mut nr = r + 1;
    while nr < 8 {
        let s = nr * 8 + f;
        out |= 1u64 << s;
        if occupied & (1u64 << s) != 0 {
            break;
        }
        nr += 1;
    }
    // south
    let mut nr = r - 1;
    while nr >= 0 {
        let s = nr * 8 + f;
        out |= 1u64 << s;
        if occupied & (1u64 << s) != 0 {
            break;
        }
        nr -= 1;
    }
    // east
    let mut nf = f + 1;
    while nf < 8 {
        let s = r * 8 + nf;
        out |= 1u64 << s;
        if occupied & (1u64 << s) != 0 {
            break;
        }
        nf += 1;
    }
    // west
    let mut nf = f - 1;
    while nf >= 0 {
        let s = r * 8 + nf;
        out |= 1u64 << s;
        if occupied & (1u64 << s) != 0 {
            break;
        }
        nf -= 1;
    }
    out
}

#[inline]
pub fn bishop_attacks_sq(occupied: u64, sq: usize) -> u64 {
    let r = (sq / 8) as i32;
    let f = (sq % 8) as i32;
    let mut out = 0u64;
    const DIR: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
    for (dr, df) in DIR {
        let mut nr = r + dr;
        let mut nf = f + df;
        while nr >= 0 && nr < 8 && nf >= 0 && nf < 8 {
            let s = nr * 8 + nf;
            out |= 1u64 << s;
            if occupied & (1u64 << s) != 0 {
                break;
            }
            nr += dr;
            nf += df;
        }
    }
    out
}

#[inline]
pub fn queen_attacks_sq(occupied: u64, sq: usize) -> u64 {
    rook_attacks_sq(occupied, sq) | bishop_attacks_sq(occupied, sq)
}

#[inline]
fn piece_key_index(color: u8, piece: u8) -> usize {
    color as usize * 7 + piece as usize
}

/// Zobrist key set (deterministic, splitmix64 seeded).
#[derive(Clone, Debug)]
pub struct Zobrist {
    pub pieces: Box<[[u64; 64]; 14]>,
    pub ep: [u64; 8],
    pub castling: [u64; 16],
    pub side: u64,
}

impl Zobrist {
    pub fn new() -> Self {
        let mut pieces: Box<[[u64; 64]; 14]> = Box::new([[0u64; 64]; 14]);
        for i in 0..14 {
            for j in 0..64 {
                pieces[i][j] = splitmix64(i as u64 * 64 + j as u64);
            }
        }
        let mut ep = [0u64; 8];
        for j in 0..8 {
            ep[j] = splitmix64(1000 + j as u64);
        }
        let mut castling = [0u64; 16];
        for j in 0..16 {
            castling[j] = splitmix64(2000 + j as u64);
        }
        Zobrist {
            pieces,
            ep,
            castling,
            side: splitmix64(3000),
        }
    }

    #[inline]
    pub fn piece(&self, color: u8, piece: u8, sq: usize) -> u64 {
        self.pieces[piece_key_index(color, piece)][sq]
    }
}

fn splitmix64(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E3779B97F4A7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

#[derive(Clone, Debug)]
pub struct Board {
    pub pieces: [u64; 14],
    pub side: u8,
    pub castling: u8,
    pub ep: i8,
    pub halfmove: i32,
    pub fullmove: i32,
    pub zobrist: u64,
    pub keys: Arc<Zobrist>,
}

impl Board {
    pub fn new(keys: Arc<Zobrist>) -> Self {
        Board {
            pieces: [0u64; 14],
            side: WHITE,
            castling: WK_CASTLE | WQ_CASTLE | BK_CASTLE | BQ_CASTLE,
            ep: -1,
            halfmove: 0,
            fullmove: 1,
            zobrist: 0,
            keys,
        }
    }

    pub fn from_fen(fen: &str, keys: &Arc<Zobrist>) -> Option<Board> {
        let mut b = Board {
            pieces: [0u64; 14],
            side: WHITE,
            castling: 0,
            ep: -1,
            halfmove: 0,
            fullmove: 1,
            zobrist: 0,
            keys: keys.clone(),
        };
        let mut parts = fen.split_whitespace();
        let placement = parts.next()?;
        let side = parts.next()?;
        let cast = parts.next()?;
        let ep = parts.next().unwrap_or("-");
        let half = parts.next().unwrap_or("0").parse::<i32>().unwrap_or(0);
        let full = parts.next().unwrap_or("1").parse::<i32>().unwrap_or(1);

        let rows: Vec<&str> = placement.split('/').collect();
        if rows.len() != 8 {
            return None;
        }
        for (rank_idx, row) in rows.iter().enumerate() {
            let r = 7 - rank_idx as i32;
            let mut file = 0i32;
            for ch in row.chars() {
                if ch.is_ascii_digit() {
                    file += (ch as u8 - b'0') as i32;
                } else {
                    if file >= 8 {
                        return None;
                    }
                    let piece = match ch {
                        'p' | 'P' => PAWN,
                        'n' | 'N' => KNIGHT,
                        'b' | 'B' => BISHOP,
                        'r' | 'R' => ROOK,
                        'q' | 'Q' => QUEEN,
                        'k' | 'K' => KING,
                        _ => return None,
                    };
                    let color = if ch.is_lowercase() { BLACK } else { WHITE };
                    let idx = (r * 8 + file) as usize;
                    b.pieces[color as usize * 7 + piece as usize] |= 1u64 << idx;
                    file += 1;
                }
            }
            if file != 8 {
                return None;
            }
        }
        b.side = if side == "w" {
            WHITE
        } else if side == "b" {
            BLACK
        } else {
            return None;
        };
        if cast.contains('K') { b.castling |= WK_CASTLE; }
        if cast.contains('Q') { b.castling |= WQ_CASTLE; }
        if cast.contains('k') { b.castling |= BK_CASTLE; }
        if cast.contains('q') { b.castling |= BQ_CASTLE; }
        if ep == "-" {
            b.ep = -1;
        } else {
            let mut it = ep.chars();
            let f = it.next()? as i32 - b'a' as i32;
            let r = it.next()? as i32 - b'1' as i32;
            if f < 0 || f >= 8 || r < 0 || r >= 8 {
                return None;
            }
            b.ep = (r * 8 + f) as i8;
        }
        b.halfmove = half;
        b.fullmove = full;
        b.recompute_hash();
        Some(b)
    }

    fn key_piece(&self, color: u8, piece: u8, sq: usize) -> u64 {
        if piece == EMPTY {
            return 0;
        }
        self.keys.piece(color, piece, sq)
    }

    fn key_ep(&self, ep: i8) -> u64 {
        self.keys.ep[(ep as usize) % 8]
    }

    fn recompute_hash(&mut self) {
        let mut h = 0u64;
        for (i, &p) in self.pieces.iter().enumerate() {
            if p == 0 {
                continue;
            }
            let mut b = p;
            while b != 0 {
                let s = lsb(b);
                h ^= self.keys.pieces[i][s];
                b &= b - 1;
            }
        }
        if self.castling != 0 {
            h ^= self.keys.castling[self.castling as usize];
        }
        if self.ep >= 0 {
            h ^= self.keys.ep[(self.ep as usize) % 8];
        }
        if self.side == BLACK {
            h ^= self.keys.side;
        }
        self.zobrist = h;
    }

    pub fn occupied(&self) -> u64 {
        let mut occ = 0u64;
        for i in 1..14 {
            occ |= self.pieces[i];
        }
        occ
    }

    pub fn white_occ(&self) -> u64 {
        let mut occ = 0u64;
        for p in 1..=6 {
            occ |= self.pieces[WHITE as usize * 7 + p as usize];
        }
        occ
    }

    pub fn black_occ(&self) -> u64 {
        let mut occ = 0u64;
        for p in 1..=6 {
            occ |= self.pieces[BLACK as usize * 7 + p as usize];
        }
        occ
    }

    pub fn side_occ(&self) -> u64 {
        if self.side == WHITE {
            self.white_occ()
        } else {
            self.black_occ()
        }
    }

    pub fn piece_at(&self, idx: usize) -> u8 {
        let bit = 1u64 << idx;
        for (i, &p) in self.pieces.iter().enumerate() {
            if p & bit != 0 {
                return (i % 7) as u8;
            }
        }
        EMPTY
    }

    pub fn piece_color(&self, idx: usize) -> i8 {
        let bit = 1u64 << idx;
        for (i, &p) in self.pieces.iter().enumerate() {
            if p & bit != 0 {
                return (i / 7) as i8;
            }
        }
        -1
    }

    pub fn king_square(&self, color: u8) -> usize {
        let b = self.pieces[color as usize * 7 + KING as usize];
        if b == 0 {
            return 0;
        }
        lsb(b)
    }

    pub fn is_in_check(&self, color: u8) -> bool {
        let king = self.king_square(color);
        let occ = self.occupied();
        is_attacked(&self.pieces, occ, king, 1 - color)
    }

    // ------------------ move generation ------------------

    pub fn pseudo_legal_moves(&self, moves: &mut Vec<u16>) {
        let color = self.side;
        let enemy = 1 - color;
        let occ = self.occupied();
        let _side_occ = self.side_occ();

        // Pawns
        let pawns = self.pieces[color as usize * 7 + PAWN as usize];
        let mut bb = pawns;
        while bb != 0 {
            let s = lsb(bb);
            bb &= bb - 1;
            let r = (s / 8) as i32;
            let f = (s % 8) as i32;
            if color == WHITE {
                let one = s + 8;
                if r < 7 && occ & (1u64 << one) == 0 {
                    if r == 6 {
                        add_promo_moves(moves, s, one);
                    } else {
                        moves.push(encode_move(s, one, NO_PROMO));
                        if r == 1 {
                            let two = s + 16;
                            if occ & (1u64 << two) == 0 {
                                moves.push(encode_move(s, two, NO_PROMO));
                            }
                        }
                    }
                }
                // captures (incl. promotion)
                if r < 7 {
                    if f > 0 {
                        let t = s + 7;
                        if occ & (1u64 << t) != 0 && self.piece_color(t) == enemy as i8 {
                            if r == 6 {
                                add_promo_moves(moves, s, t);
                            } else {
                                moves.push(encode_move(s, t, NO_PROMO));
                            }
                        }
                    }
                    if f < 7 {
                        let t = s + 9;
                        if occ & (1u64 << t) != 0 && self.piece_color(t) == enemy as i8 {
                            if r == 6 {
                                add_promo_moves(moves, s, t);
                            } else {
                                moves.push(encode_move(s, t, NO_PROMO));
                            }
                        }
                    }
                    // en passant
                    if self.ep >= 0 {
                        let ep = self.ep as usize;
                        if ep == s + 7 || ep == s + 9 {
                            // must be adjacent file, same rank as this pawn
                            if (ep / 8 == s / 8 + 1) && (ep % 8 == f as usize - 1 || ep % 8 == f as usize + 1) {
                                let pawn_sq = ep - 8; // enemy pawn square (same rank as the capturing pawn)
                                if self.piece_at(pawn_sq) == PAWN && self.piece_color(pawn_sq) == enemy as i8 {
                                    moves.push(encode_move(s, ep, NO_PROMO));
                                }
                            }
                        }
                    }
                }
            } else {
                let one = s - 8;
                if r > 0 && occ & (1u64 << one) == 0 {
                    if r == 1 {
                        add_promo_moves(moves, s, one);
                    } else {
                        moves.push(encode_move(s, one, NO_PROMO));
                        if r == 6 {
                            let two = s - 16;
                            if occ & (1u64 << two) == 0 {
                                moves.push(encode_move(s, two, NO_PROMO));
                            }
                        }
                    }
                }
                if r > 0 {
                    if f > 0 {
                        let t = s - 9;
                        if occ & (1u64 << t) != 0 && self.piece_color(t) == enemy as i8 {
                            if r == 1 {
                                add_promo_moves(moves, s, t);
                            } else {
                                moves.push(encode_move(s, t, NO_PROMO));
                            }
                        }
                    }
                    if f < 7 {
                        let t = s - 7;
                        if occ & (1u64 << t) != 0 && self.piece_color(t) == enemy as i8 {
                            if r == 1 {
                                add_promo_moves(moves, s, t);
                            } else {
                                moves.push(encode_move(s, t, NO_PROMO));
                            }
                        }
                    }
                    // en passant
                    if self.ep >= 0 {
                        let ep = self.ep as usize;
                        if ep == s - 7 || ep == s - 9 {
                            if (ep / 8 == s / 8 - 1) && (ep % 8 == f as usize - 1 || ep % 8 == f as usize + 1) {
                                let pawn_sq = ep + 8; // enemy pawn square (same rank as the capturing pawn)
                                if self.piece_at(pawn_sq) == PAWN && self.piece_color(pawn_sq) == enemy as i8 {
                                    moves.push(encode_move(s, ep, NO_PROMO));
                                }
                            }
                        }
                    }
                }
            }
        }

        // Knights
        let knights = self.pieces[color as usize * 7 + KNIGHT as usize];
        let mut bb = knights;
        while bb != 0 {
            let s = lsb(bb);
            bb &= bb - 1;
            let mut atk = knight_attacks_sq(s);
            while atk != 0 {
                let t = lsb(atk);
                atk &= atk - 1;
                let pc = self.piece_at(t);
                if pc == EMPTY || self.piece_color(t) != color as i8 {
                    moves.push(encode_move(s, t, NO_PROMO));
                }
            }
        }

        // Bishops
        let bishops = self.pieces[color as usize * 7 + BISHOP as usize];
        let mut bb = bishops;
        while bb != 0 {
            let s = lsb(bb);
            bb &= bb - 1;
            let mut atk = bishop_attacks_sq(occ, s);
            while atk != 0 {
                let t = lsb(atk);
                atk &= atk - 1;
                let pc = self.piece_at(t);
                if pc == EMPTY || self.piece_color(t) != color as i8 {
                    moves.push(encode_move(s, t, NO_PROMO));
                }
            }
        }

        // Rooks
        let rooks = self.pieces[color as usize * 7 + ROOK as usize];
        let mut bb = rooks;
        while bb != 0 {
            let s = lsb(bb);
            bb &= bb - 1;
            let mut atk = rook_attacks_sq(occ, s);
            while atk != 0 {
                let t = lsb(atk);
                atk &= atk - 1;
                let pc = self.piece_at(t);
                if pc == EMPTY || self.piece_color(t) != color as i8 {
                    moves.push(encode_move(s, t, NO_PROMO));
                }
            }
        }

        // Queens
        let queens = self.pieces[color as usize * 7 + QUEEN as usize];
        let mut bb = queens;
        while bb != 0 {
            let s = lsb(bb);
            bb &= bb - 1;
            let mut atk = queen_attacks_sq(occ, s);
            while atk != 0 {
                let t = lsb(atk);
                atk &= atk - 1;
                let pc = self.piece_at(t);
                if pc == EMPTY || self.piece_color(t) != color as i8 {
                    moves.push(encode_move(s, t, NO_PROMO));
                }
            }
        }

        // King
        let king = self.king_square(color);
        let mut atk = king_attacks_sq(king);
        while atk != 0 {
            let t = lsb(atk);
            atk &= atk - 1;
            let pc = self.piece_at(t);
            if pc == EMPTY || self.piece_color(t) != color as i8 {
                moves.push(encode_move(king, t, NO_PROMO));
            }
        }

        // Castling
        self.add_castling_moves(moves);
    }

    fn add_castling_moves(&self, moves: &mut Vec<u16>) {
        let color = self.side;
        let occ = self.occupied();
        let enemy = 1 - color;
        if color == WHITE {
            let king_sq = 4;
            if self.castling & WK_CASTLE != 0
                && self.piece_at(7) == ROOK
                && occ & ((1u64 << 5) | (1u64 << 6)) == 0
                && !is_attacked(&self.pieces, occ, king_sq, enemy)
                && !is_attacked(&self.pieces, occ, 5, enemy)
                && !is_attacked(&self.pieces, occ, 6, enemy)
            {
                moves.push(encode_move(king_sq, 6, NO_PROMO));
            }
            if self.castling & WQ_CASTLE != 0
                && self.piece_at(0) == ROOK
                && occ & ((1u64 << 1) | (1u64 << 2) | (1u64 << 3)) == 0
                && !is_attacked(&self.pieces, occ, king_sq, enemy)
                && !is_attacked(&self.pieces, occ, 3, enemy)
                && !is_attacked(&self.pieces, occ, 2, enemy)
            {
                moves.push(encode_move(king_sq, 2, NO_PROMO));
            }
        } else {
            let king_sq = 60;
            if self.castling & BK_CASTLE != 0
                && self.piece_at(63) == ROOK
                && occ & ((1u64 << 61) | (1u64 << 62)) == 0
                && !is_attacked(&self.pieces, occ, king_sq, enemy)
                && !is_attacked(&self.pieces, occ, 61, enemy)
                && !is_attacked(&self.pieces, occ, 62, enemy)
            {
                moves.push(encode_move(king_sq, 62, NO_PROMO));
            }
            if self.castling & BQ_CASTLE != 0
                && self.piece_at(56) == ROOK
                && occ & ((1u64 << 57) | (1u64 << 58) | (1u64 << 59)) == 0
                && !is_attacked(&self.pieces, occ, king_sq, enemy)
                && !is_attacked(&self.pieces, occ, 59, enemy)
                && !is_attacked(&self.pieces, occ, 58, enemy)
            {
                moves.push(encode_move(king_sq, 58, NO_PROMO));
            }
        }
    }

    pub fn legal_moves(&self, moves: &mut Vec<u16>) {
        let mut pseudo = Vec::with_capacity(64);
        self.pseudo_legal_moves(&mut pseudo);
        let color = self.side;
        for &m in pseudo.iter() {
            let mut scratch = self.clone();
            scratch.make(m);
            if !scratch.is_in_check(color) {
                moves.push(m);
            }
        }
    }

    // ------------------ make / unmake ------------------

    pub fn make(&mut self, m: u16) -> Undo {
        let from = move_from(m);
        let to = move_to(m);
        let promo = move_promo(m);
        let color = self.side;
        let from_piece = self.piece_at(from);
        let victim = self.piece_at(to);

        let orig_hash = self.zobrist;
        let orig_ep = self.ep;
        let orig_castling = self.castling;
        let orig_halfmove = self.halfmove;

        // unhash from-piece
        self.zobrist ^= self.key_piece(color, from_piece, from);
        self.pieces[color as usize * 7 + from_piece as usize] &= !(1u64 << from);

        // ep capture?
        let is_ep = self.ep >= 0
            && to == self.ep as usize
            && from_piece == PAWN
            && victim == EMPTY;

        let mut captured_sq: i8 = -1;
        let mut captured_piece: u8 = EMPTY;
        let mut rook_moved = false;
        let mut rook_from: i8 = -1;
        let mut rook_to: i8 = -1;

        if is_ep {
            // captured pawn sits on the capturing pawn's rank, on adjacent file
            let cap_sq = if color == WHITE { to - 8 } else { to + 8 };
            let cap_piece = self.piece_at(cap_sq);
            let cap_color = 1 - color;
            self.zobrist ^= self.key_piece(cap_color, cap_piece, cap_sq);
            self.pieces[cap_color as usize * 7 + cap_piece as usize] &= !(1u64 << cap_sq);
            captured_sq = cap_sq as i8;
            captured_piece = cap_piece;
        }

        // castling rook move: only when king on home square
        if from_piece == KING {
            if from == 4 && to == 6 {
                rook_moved = true;
                rook_from = 7;
                rook_to = 5;
            } else if from == 4 && to == 2 {
                rook_moved = true;
                rook_from = 0;
                rook_to = 3;
            } else if from == 60 && to == 62 {
                rook_moved = true;
                rook_from = 63;
                rook_to = 61;
            } else if from == 60 && to == 58 {
                rook_moved = true;
                rook_from = 56;
                rook_to = 59;
            }
        }
        if rook_moved {
            let rf = rook_from as usize;
            let rt = rook_to as usize;
            self.pieces[color as usize * 7 + ROOK as usize] &= !(1u64 << rf);
            self.pieces[color as usize * 7 + ROOK as usize] |= 1u64 << rt;
            self.zobrist ^= self.key_piece(color, ROOK, rf);
            self.zobrist ^= self.key_piece(color, ROOK, rt);
        }

        // normal capture victim
        if victim != EMPTY && !is_ep {
            let cap_color = self.piece_color(to) as u8;
            self.zobrist ^= self.key_piece(cap_color, victim, to);
            self.pieces[cap_color as usize * 7 + victim as usize] &= !(1u64 << to);
            captured_sq = to as i8;
            captured_piece = victim;
        }

        // place the piece
        let placed = if promo != NO_PROMO { promo_piece(promo) } else { from_piece };
        self.pieces[color as usize * 7 + placed as usize] |= 1u64 << to;
        self.zobrist ^= self.key_piece(color, placed, to);

        // ep square update
        let new_ep: i8 = if from_piece == PAWN && (to as i32 - from as i32 == 16 || from as i32 - to as i32 == 16) {
            ((from + to) / 2) as i8
        } else {
            -1
        };
        if orig_ep >= 0 {
            self.zobrist ^= self.key_ep(orig_ep);
        }
        if new_ep >= 0 {
            self.zobrist ^= self.key_ep(new_ep);
        }
        self.ep = new_ep;

        // castling rights updates
        if from == 4 {
            self.castling &= !(WK_CASTLE | WQ_CASTLE);
        }
        if from == 60 {
            self.castling &= !(BK_CASTLE | BQ_CASTLE);
        }
        // rook leaves or is captured
        if from == 0 || to == 0 {
            self.castling &= !WQ_CASTLE;
        }
        if from == 7 || to == 7 {
            self.castling &= !WK_CASTLE;
        }
        if from == 56 || to == 56 {
            self.castling &= !BQ_CASTLE;
        }
        if from == 63 || to == 63 {
            self.castling &= !BK_CASTLE;
        }

        // halfmove clock
        if is_ep || victim != EMPTY || from_piece == PAWN {
            self.halfmove = 0;
        } else {
            self.halfmove += 1;
        }

        // side flip
        self.zobrist ^= self.keys.side;
        self.side = 1 - color;

        Undo {
            hash: orig_hash,
            ep: orig_ep,
            castling: orig_castling,
            halfmove: orig_halfmove,
            captured_sq,
            captured_piece,
            rook_moved,
            rook_from,
            rook_to,
        }
    }

    pub fn unmake(&mut self, m: u16, u: Undo) {
        let from = move_from(m);
        let to = move_to(m);
        let promo = move_promo(m);
        let color = self.side ^ 1;

        self.zobrist = u.hash;
        self.side = color;

        // remove placed piece
        let placed = if promo != NO_PROMO { promo_piece(promo) } else { self.piece_at(to) };
        self.pieces[color as usize * 7 + placed as usize] &= !(1u64 << to);

        // restore original piece
        let orig_piece = if promo != NO_PROMO { PAWN } else { placed };
        self.pieces[color as usize * 7 + orig_piece as usize] |= 1u64 << from;

        // restore castling rook
        if u.rook_moved {
            let rt = u.rook_to as usize;
            let rf = u.rook_from as usize;
            self.pieces[color as usize * 7 + ROOK as usize] &= !(1u64 << rt);
            self.pieces[color as usize * 7 + ROOK as usize] |= 1u64 << rf;
        }

        // restore captured piece
        if u.captured_sq >= 0 && u.captured_piece != EMPTY {
            self.pieces[(1 - color) as usize * 7 + u.captured_piece as usize] |=
                1u64 << (u.captured_sq as usize);
        }

        self.ep = u.ep;
        self.castling = u.castling;
        self.halfmove = u.halfmove;
    }

    pub fn fen(&self) -> String {
        let mut out = String::new();
        for rank in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                let s = rank * 8 + file;
                let bit = 1u64 << s;
                let mut piece = EMPTY;
                let mut color = 0u8;
                for (i, &p) in self.pieces.iter().enumerate() {
                    if p & bit != 0 {
                        piece = (i % 7) as u8;
                        color = (i / 7) as u8;
                        break;
                    }
                }
                if piece == EMPTY {
                    empty += 1;
                } else {
                    if empty > 0 {
                        out.push_str(&empty.to_string());
                        empty = 0;
                    }
                    let ch = match (piece, color) {
                        (PAWN, WHITE) => 'P',
                        (PAWN, BLACK) => 'p',
                        (KNIGHT, WHITE) => 'N',
                        (KNIGHT, BLACK) => 'n',
                        (BISHOP, WHITE) => 'B',
                        (BISHOP, BLACK) => 'b',
                        (ROOK, WHITE) => 'R',
                        (ROOK, BLACK) => 'r',
                        (QUEEN, WHITE) => 'Q',
                        (QUEEN, BLACK) => 'q',
                        (KING, WHITE) => 'K',
                        (KING, BLACK) => 'k',
                        _ => '?',
                    };
                    out.push(ch);
                }
            }
            if empty > 0 {
                out.push_str(&empty.to_string());
            }
            if rank > 0 {
                out.push('/');
            }
        }
        out.push(' ');
        out.push(if self.side == WHITE { 'w' } else { 'b' });
        out.push(' ');
        let mut cs = String::new();
        if self.castling & WK_CASTLE != 0 { cs.push('K'); }
        if self.castling & WQ_CASTLE != 0 { cs.push('Q'); }
        if self.castling & BK_CASTLE != 0 { cs.push('k'); }
        if self.castling & BQ_CASTLE != 0 { cs.push('q'); }
        if cs.is_empty() {
            cs.push('-');
        }
        out.push_str(&cs);
        out.push(' ');
        if self.ep >= 0 {
            let f = (self.ep as usize) % 8;
            let r = (self.ep as usize) / 8;
            out.push((b'a' + f as u8) as char);
            out.push((b'1' + r as u8) as char);
        } else {
            out.push('-');
        }
        out.push(' ');
        out.push_str(&self.halfmove.to_string());
        out.push(' ');
        out.push_str(&self.fullmove.to_string());
        out
    }
}

#[derive(Clone, Copy)]
pub struct Undo {
    pub hash: u64,
    pub ep: i8,
    pub castling: u8,
    pub halfmove: i32,
    pub captured_sq: i8,
    pub captured_piece: u8,
    pub rook_moved: bool,
    pub rook_from: i8,
    pub rook_to: i8,
}

#[inline]
pub fn encode_move(from: usize, to: usize, promo: u8) -> u16 {
    (from as u16) | ((to as u16) << 6) | ((promo as u16) << 12)
}

#[inline]
pub fn move_from(m: u16) -> usize {
    (m & 0x3F) as usize
}

#[inline]
pub fn move_to(m: u16) -> usize {
    ((m >> 6) & 0x3F) as usize
}

#[inline]
pub fn move_promo(m: u16) -> u8 {
    ((m >> 12) & 0x0F) as u8
}

fn add_promo_moves(moves: &mut Vec<u16>, from: usize, to: usize) {
    moves.push(encode_move(from, to, PROMO_QUEEN));
    moves.push(encode_move(from, to, PROMO_KNIGHT));
    moves.push(encode_move(from, to, PROMO_BISHOP));
    moves.push(encode_move(from, to, PROMO_ROOK));
}

#[inline]
fn attackers_of(pieces: &[u64; 14], occupied: u64, sq: usize, color: u8) -> u64 {
    let bit = 1u64 << sq;
    let pawns = pieces[color as usize * 7 + PAWN as usize];
    let r = (sq / 8) as i32;
    let f = (sq % 8) as i32;
    let mut out = 0u64;
    // pawn attackers
    if color == WHITE {
        for df in [-1i32, 1i32] {
            let nr = r - 1;
            let nf = f + df;
            if nr >= 0 && nf >= 0 && nf < 8 {
                out |= pawns & (1u64 << (nr as usize * 8 + nf as usize));
            }
        }
    } else {
        for df in [-1i32, 1i32] {
            let nr = r + 1;
            let nf = f + df;
            if nr < 8 && nf >= 0 && nf < 8 {
                out |= pawns & (1u64 << (nr as usize * 8 + nf as usize));
            }
        }
    }
    // knight attackers: squares that a knight on `sq` could move to, which equal attackers' squares
    let knights = pieces[color as usize * 7 + KNIGHT as usize];
    const D: [(i32, i32); 8] = [
        (2, 1), (2, -1), (-2, 1), (-2, -1),
        (1, 2), (1, -2), (-1, 2), (-1, -2),
    ];
    let mut knight_targets = 0u64;
    for (dr, df) in D {
        let nr = r + dr;
        let nf = f + df;
        if nr >= 0 && nr < 8 && nf >= 0 && nf < 8 {
            knight_targets |= 1u64 << (nr as usize * 8 + nf as usize);
        }
    }
    out |= knights & knight_targets;
    // king attackers
    let kingsq = pieces[color as usize * 7 + KING as usize];
    let mut king_targets = 0u64;
    for dr in -1..2 {
        for df in -1..2 {
            if dr == 0 && df == 0 {
                continue;
            }
            let nr = r + dr;
            let nf = f + df;
            if nr >= 0 && nr < 8 && nf >= 0 && nf < 8 {
                king_targets |= 1u64 << (nr as usize * 8 + nf as usize);
            }
        }
    }
    out |= kingsq & king_targets;
    // slider attackers
    let rook_queen = pieces[color as usize * 7 + ROOK as usize] | pieces[color as usize * 7 + QUEEN as usize];
    let bishop_queen = pieces[color as usize * 7 + BISHOP as usize] | pieces[color as usize * 7 + QUEEN as usize];
    {
        let mut b = rook_queen;
        while b != 0 {
            let s = lsb(b);
            b &= b - 1;
            if rook_attacks_sq(occupied, s) & bit != 0 {
                out |= 1u64 << s;
            }
        }
    }
    {
        let mut b = bishop_queen;
        while b != 0 {
            let s = lsb(b);
            b &= b - 1;
            if bishop_attacks_sq(occupied, s) & bit != 0 {
                out |= 1u64 << s;
            }
        }
    }
    out
}

pub fn is_attacked(pieces: &[u64; 14], occupied: u64, sq: usize, color: u8) -> bool {
    let bit = 1u64 << sq;
    // pawns
    let pawns = pieces[color as usize * 7 + PAWN as usize];
    let r = (sq / 8) as i32;
    let f = (sq % 8) as i32;
    if color == WHITE {
        for df in [-1i32, 1i32] {
            let nr = r - 1;
            let nf = f + df;
            if nr >= 0 && nf >= 0 && nf < 8 {
                if pawns & (1u64 << (nr as usize * 8 + nf as usize)) != 0 {
                    return true;
                }
            }
        }
    } else {
        for df in [-1i32, 1i32] {
            let nr = r + 1;
            let nf = f + df;
            if nr < 8 && nf >= 0 && nf < 8 {
                if pawns & (1u64 << (nr as usize * 8 + nf as usize)) != 0 {
                    return true;
                }
            }
        }
    }
    // knights
    let knights = pieces[color as usize * 7 + KNIGHT as usize];
    if knights != 0 {
        let rr = sq / 8;
        let ff = sq % 8;
        for dr in [2i32, -2i32] {
            for df in [1i32, -1i32] {
                let nr = rr as i32 + dr;
                let nf = ff as i32 + df;
                if nr >= 0 && nr < 8 && nf >= 0 && nf < 8 {
                    if knights & (1u64 << (nr as usize * 8 + nf as usize)) != 0 {
                        return true;
                    }
                }
            }
        }
        for dr in [1i32, -1i32] {
            for df in [2i32, -2i32] {
                let nr = rr as i32 + dr;
                let nf = ff as i32 + df;
                if nr >= 0 && nr < 8 && nf >= 0 && nf < 8 {
                    if knights & (1u64 << (nr as usize * 8 + nf as usize)) != 0 {
                        return true;
                    }
                }
            }
        }
    }
    // king
    let kingsq = pieces[color as usize * 7 + KING as usize];
    if kingsq != 0 {
        let r = (sq / 8) as i32;
        let f = (sq % 8) as i32;
        for dr in -1..2 {
            for df in -1..2 {
                if dr == 0 && df == 0 {
                    continue;
                }
                let nr = r + dr;
                let nf = f + df;
                if nr >= 0 && nr < 8 && nf >= 0 && nf < 8 {
                    if kingsq & (1u64 << (nr as usize * 8 + nf as usize)) != 0 {
                        return true;
                    }
                }
            }
        }
    }
    // sliders
    let rook_queen = pieces[color as usize * 7 + ROOK as usize]
        | pieces[color as usize * 7 + QUEEN as usize];
    if rook_queen != 0 {
        let mut b = rook_queen;
        while b != 0 {
            let s = lsb(b);
            b &= b - 1;
            if rook_attacks_sq(occupied, s) & bit != 0 {
                return true;
            }
        }
    }
    let bishop_queen = pieces[color as usize * 7 + BISHOP as usize]
        | pieces[color as usize * 7 + QUEEN as usize];
    if bishop_queen != 0 {
        let mut b = bishop_queen;
        while b != 0 {
            let s = lsb(b);
            b &= b - 1;
            if bishop_attacks_sq(occupied, s) & bit != 0 {
                return true;
            }
        }
    }
    false
}

/// Return header of perft nodes test — see lib.
pub fn material_is_insufficient(board: &Board) -> bool {
    // no pawns, no rooks, no queens anywhere
    let pawns_w = board.pieces[WHITE as usize * 7 + PAWN as usize].count_ones();
    let pawns_b = board.pieces[BLACK as usize * 7 + PAWN as usize].count_ones();
    if pawns_w + pawns_b > 0 {
        return false;
    }
    let rooks_w = board.pieces[WHITE as usize * 7 + ROOK as usize].count_ones();
    let rooks_b = board.pieces[BLACK as usize * 7 + ROOK as usize].count_ones();
    let queens_w = board.pieces[WHITE as usize * 7 + QUEEN as usize].count_ones();
    let queens_b = board.pieces[BLACK as usize * 7 + QUEEN as usize].count_ones();
    if rooks_w + rooks_b + queens_w + queens_b > 0 {
        return false;
    }
    // only knights and bishops besides kings
    let knights = (board.pieces[WHITE as usize * 7 + KNIGHT as usize].count_ones()
        + board.pieces[BLACK as usize * 7 + KNIGHT as usize].count_ones()) as usize;
    let bishops = (board.pieces[WHITE as usize * 7 + BISHOP as usize].count_ones()
        + board.pieces[BLACK as usize * 7 + BISHOP as usize].count_ones()) as usize;
    if knights == 0 && bishops == 0 {
        return true; // K vs K
    }
    if knights + bishops == 1 {
        return true; // K+N vs K or K+B vs K
    }
    if knights + bishops == 2 && bishops == 2 && knights == 0 {
        // K+B vs K+B — draw only if bishops on same color
        let mut same_parity = true;
        let mut parity: Option<i32> = None;
        for color in 0..2 {
            let b = board.pieces[color * 7 + BISHOP as usize];
            let mut bb = b;
            while bb != 0 {
                let s = lsb(bb);
                bb &= bb - 1;
                let p = ((s / 8) as i32 + (s % 8) as i32) % 2;
                match parity {
                    None => parity = Some(p),
                    Some(prev) => {
                        if prev != p {
                            same_parity = false;
                        }
                    }
                }
            }
        }
        return same_parity;
    }
    false
}
