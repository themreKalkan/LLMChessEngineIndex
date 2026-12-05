//! Chess position: board representation, FEN, move generation, make/unmake,
//! attack detection, repetition/SEE helpers.
//!
//! Orientation: square index = rank * 8 + file, rank 0 = rank 1 (white's
//! back rank), a1 = 0, h8 = 63. White pawn moves are +8.

use crate::attacks::{pawn_attacks, KING_ATKS, KNIGHT_ATKS};
use crate::bitboard::pop_lsb;
use crate::magic::magics;
use crate::types::*;
use crate::zobrist::zobrist;

/// Rights lost when a piece moves from / is captured on certain squares.
const CASTLE_MASK: [u8; 64] = {
    let mut m = [0xFu8; 64];
    m[4] = !(CASTLE_WK | CASTLE_WQ); // e1
    m[0] = !CASTLE_WQ; // a1
    m[7] = !CASTLE_WK; // h1
    m[60] = !(CASTLE_BK | CASTLE_BQ); // e8
    m[56] = !CASTLE_BQ; // a8
    m[63] = !CASTLE_BK; // h8
    m
};

#[derive(Clone, Copy)]
pub struct Undo {
    pub captured: Piece,
    pub captured_sq: Square,
    pub castling: u8,
    pub ep: Square,
    pub halfmove: u32,
    pub fullmove: u32,
    pub key: u64,
}

#[derive(Clone)]
pub struct Position {
    pub board: [Piece; 64],
    pub piece_bb: [u64; 15],
    pub white_bb: u64,
    pub black_bb: u64,
    pub king_sq: [Square; 2],
    pub side: u8,
    pub castling: u8,
    pub ep: Square,
    pub halfmove: u32,
    pub fullmove: u32,
    pub key: u64,
    /// History of position keys (last element == current key). Used for
    /// repetition detection.
    pub history: Vec<u64>,
}

impl Position {
    pub fn empty() -> Position {
        Position {
            board: [EMPTY; 64],
            piece_bb: [0; 15],
            white_bb: 0,
            black_bb: 0,
            king_sq: [NO_SQ, NO_SQ],
            side: WHITE,
            castling: 0,
            ep: NO_SQ,
            halfmove: 0,
            fullmove: 1,
            key: 0,
            history: Vec::new(),
        }
    }

    #[inline]
    pub fn occupancy(&self) -> u64 {
        self.white_bb | self.black_bb
    }

    #[inline]
    pub fn side_bb(&self, color: u8) -> u64 {
        if color == WHITE {
            self.white_bb
        } else {
            self.black_bb
        }
    }

    #[inline]
    pub fn piece_at(&self, s: Square) -> Piece {
        self.board[s as usize]
    }

    // ---------------------------------------------------------------- FEN

    pub fn from_fen(fen: &str) -> Position {
        let mut pos = Position::empty();
        pos.set_fen(fen);
        pos
    }

    pub fn set_fen(&mut self, fen: &str) {
        *self = Position::empty();
        let mut it = fen.split_whitespace();

        // Board: ranks from 8 down to 1.
        let board_str = it.next().unwrap_or("8/8/8/8/8/8/8/8");
        let mut row = 7i32;
        let mut col = 0u32;
        for c in board_str.chars() {
            if c == '/' {
                row -= 1;
                col = 0;
            } else if c.is_ascii_digit() {
                col += c as u32 - '0' as u32;
            } else {
                let p = fen_piece(c);
                if p != EMPTY && row >= 0 && row < 8 && col < 8 {
                    let sq = (row as u32) * 8 + col;
                    self.board[sq as usize] = p;
                    if p == make_piece(KING, piece_color(p)) {
                        self.king_sq[piece_color(p) as usize] = sq;
                    }
                }
                col += 1;
            }
        }

        // Side to move.
        self.side = match it.next() {
            Some("b") => BLACK,
            _ => WHITE,
        };

        // Castling availability.
        let castle_str = it.next().unwrap_or("-");
        let mut rights = 0u8;
        for c in castle_str.chars() {
            match c {
                'K' => rights |= CASTLE_WK,
                'Q' => rights |= CASTLE_WQ,
                'k' => rights |= CASTLE_BK,
                'q' => rights |= CASTLE_BQ,
                _ => {}
            }
        }
        self.castling = rights;

        // En passant target.
        let ep_str = it.next().unwrap_or("-");
        self.ep = if ep_str.len() == 2 && ep_str != "-" {
            let f = ep_str.as_bytes()[0] as u32 - b'a' as u32;
            let r = ep_str.as_bytes()[1] as u32 - b'1' as u32;
            if f < 8 && r < 8 {
                r * 8 + f
            } else {
                NO_SQ
            }
        } else {
            NO_SQ
        };

        // Halfmove / fullmove clocks.
        self.halfmove = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        self.fullmove = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);

        self.rebuild();
    }

    /// Recompute bitboards and the Zobrist key from `board`/`side`/etc.
    pub fn rebuild(&mut self) {
        self.piece_bb = [0; 15];
        self.white_bb = 0;
        self.black_bb = 0;
        for s in 0..64u32 {
            let p = self.board[s as usize];
            if p != EMPTY {
                self.piece_bb[p as usize] |= sq_bb(s);
                if piece_color(p) == WHITE {
                    self.white_bb |= sq_bb(s);
                } else {
                    self.black_bb |= sq_bb(s);
                }
            }
        }
        self.key = self.compute_key();
        self.history = vec![self.key];
    }

    fn compute_key(&self) -> u64 {
        let z = zobrist();
        let mut key = 0u64;
        for s in 0..64 {
            let p = self.board[s];
            if p != EMPTY {
                key ^= z.pieces[p as usize][s];
            }
        }
        if self.side == BLACK {
            key ^= z.side;
        }
        key ^= z.castles[self.castling as usize];
        if self.ep != NO_SQ && self.ep_capturable(self.ep) {
            key ^= z.ep[file_of(self.ep) as usize];
        }
        key
    }

    pub fn to_fen(&self) -> String {
        let mut s = String::with_capacity(96);
        for row in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                let p = self.board[row * 8 + file];
                if p == EMPTY {
                    empty += 1;
                } else {
                    if empty > 0 {
                        s.push((b'0' + empty) as char);
                        empty = 0;
                    }
                    s.push(fen_char(p));
                }
            }
            if empty > 0 {
                s.push((b'0' + empty) as char);
            }
            if row > 0 {
                s.push('/');
            }
        }
        s.push(' ');
        s.push(if self.side == WHITE { 'w' } else { 'b' });
        s.push(' ');
        let mut rights = String::new();
        if self.castling & CASTLE_WK != 0 {
            rights.push('K');
        }
        if self.castling & CASTLE_WQ != 0 {
            rights.push('Q');
        }
        if self.castling & CASTLE_BK != 0 {
            rights.push('k');
        }
        if self.castling & CASTLE_BQ != 0 {
            rights.push('q');
        }
        if rights.is_empty() {
            s.push('-');
        } else {
            s.push_str(&rights);
        }
        s.push(' ');
        if self.ep != NO_SQ {
            s.push((b'a' + file_of(self.ep) as u8) as char);
            s.push((b'1' + rank_of(self.ep) as u8) as char);
        } else {
            s.push('-');
        }
        s.push(' ');
        s.push_str(&self.halfmove.to_string());
        s.push(' ');
        s.push_str(&self.fullmove.to_string());
        s
    }

    /// Key contribution of the current EP square (computed on the current
    /// board). Must be evaluated before any board mutation.
    fn ep_key_contrib(&self) -> u64 {
        if self.ep != NO_SQ && self.ep_capturable(self.ep) {
            zobrist().ep[file_of(self.ep) as usize]
        } else {
            0
        }
    }

    // ------------------------------------------------------- attack logic

    /// Can a pawn actually capture on `e` right now? (Determines whether the
    /// EP square contributes to the Zobrist key.)
    pub fn ep_capturable(&self, e: Square) -> bool {
        let r = rank_of(e);
        let f = file_of(e);
        if r == 2 {
            // White just double-pushed; a black pawn on rank 3 could capture.
            (f > 0 && self.board[(e + 7) as usize] == make_piece(PAWN, BLACK))
                || (f < 7 && self.board[(e + 9) as usize] == make_piece(PAWN, BLACK))
        } else if r == 5 {
            // Black just double-pushed; a white pawn on rank 4 could capture.
            (f > 0 && self.board[(e - 9) as usize] == make_piece(PAWN, WHITE))
                || (f < 7 && self.board[(e - 7) as usize] == make_piece(PAWN, WHITE))
        } else {
            false
        }
    }

    /// Is square `s` attacked by `color`?
    pub fn is_attacked(&self, s: Square, color: u8) -> bool {
        if s == NO_SQ {
            return false;
        }
        let f = file_of(s);
        // Pawn attacks. White pawns attack upward (s-7/s-9), so the attackers
        // only exist when `s` is not on rank 0; black pawns attack downward
        // (s+7/s+9), so the attackers only exist when `s` is not on rank 7.
        // Without the rank guard these indices underflow/overflow the board.
        if color == WHITE {
            if rank_of(s) > 0 {
                if f > 0 && self.board[(s - 9) as usize] == make_piece(PAWN, WHITE) {
                    return true;
                }
                if f < 7 && self.board[(s - 7) as usize] == make_piece(PAWN, WHITE) {
                    return true;
                }
            }
        } else if rank_of(s) < 7 {
            if f > 0 && self.board[(s + 7) as usize] == make_piece(PAWN, BLACK) {
                return true;
            }
            if f < 7 && self.board[(s + 9) as usize] == make_piece(PAWN, BLACK) {
                return true;
            }
        }
        // Knight attacks.
        if KNIGHT_ATKS[s as usize] & self.piece_bb[make_piece(KNIGHT, color) as usize] != 0 {
            return true;
        }
        // King attacks.
        if KING_ATKS[s as usize] & self.piece_bb[make_piece(KING, color) as usize] != 0 {
            return true;
        }
        let occ = self.occupancy();
        // Rook/queen.
        let rook_q = self.piece_bb[make_piece(ROOK, color) as usize]
            | self.piece_bb[make_piece(QUEEN, color) as usize];
        if rook_q != 0 && magics().rook_attack(s, occ) & rook_q != 0 {
            return true;
        }
        // Bishop/queen.
        let bishop_q = self.piece_bb[make_piece(BISHOP, color) as usize]
            | self.piece_bb[make_piece(QUEEN, color) as usize];
        if bishop_q != 0 && magics().bishop_attack(s, occ) & bishop_q != 0 {
            return true;
        }
        false
    }

    #[inline]
    pub fn in_check(&self, color: u8) -> bool {
        self.is_attacked(self.king_sq[color as usize], other(color))
    }

    // ------------------------------------------------------ move generation

    /// Pseudo-legal moves (king may be left in check; castling verifies
    /// pass-through squares itself).
    pub fn generate_moves(&self) -> Vec<Move> {
        let mut moves = Vec::with_capacity(64);
        self.generate_pawn_moves(&mut moves);
        self.generate_piece_moves(&mut moves, KNIGHT);
        self.generate_piece_moves(&mut moves, BISHOP);
        self.generate_piece_moves(&mut moves, ROOK);
        self.generate_piece_moves(&mut moves, QUEEN);
        self.generate_king_moves(&mut moves);
        moves
    }

    /// Fully legal moves for the side to move.
    pub fn generate_legal_moves(&mut self) -> Vec<Move> {
        let pseudo = self.generate_moves();
        let mut legal = Vec::with_capacity(pseudo.len());
        for &m in pseudo.iter() {
            let u = self.make_move(m);
            if !self.in_check(other(self.side)) {
                legal.push(m);
            }
            self.unmake_move(m, u);
        }
        legal
    }

    fn generate_pawn_moves(&self, moves: &mut Vec<Move>) {
        let color = self.side;
        let dir: i32 = if color == WHITE { 8 } else { -8 };
        let start_rank: u32 = if color == WHITE { 1 } else { 6 };
        let promo_rank: u32 = if color == WHITE { 7 } else { 0 };
        let enemy = self.side_bb(other(color));
        let mut bb = self.piece_bb[make_piece(PAWN, color) as usize];
        while bb != 0 {
            let s = pop_lsb(&mut bb);
            // Pushes.
            let one = s as i32 + dir;
            if (0..64).contains(&one) && self.board[one as usize] == EMPTY {
                let one = one as u32;
                if rank_of(one) == promo_rank {
                    for promo in [QUEEN, ROOK, BISHOP, KNIGHT] {
                        moves.push(Move::new(s, one, promo, false));
                    }
                } else {
                    moves.push(Move::new(s, one, 0, false));
                    if rank_of(s) == start_rank {
                        let two = s as i32 + 2 * dir;
                        if (0..64).contains(&two) && self.board[two as usize] == EMPTY {
                            moves.push(Move::new(s, two as u32, 0, false));
                        }
                    }
                }
            }
            // Captures.
            let mut atk = pawn_attacks(s, color);
            while atk != 0 {
                let t = pop_lsb(&mut atk);
                if enemy & sq_bb(t) != 0 {
                    if rank_of(t) == promo_rank {
                        for promo in [QUEEN, ROOK, BISHOP, KNIGHT] {
                            moves.push(Move::new(s, t, promo, false));
                        }
                    } else {
                        moves.push(Move::new(s, t, 0, false));
                    }
                }
            }
            // En passant.
            if self.ep != NO_SQ && (pawn_attacks(s, color) & sq_bb(self.ep)) != 0 {
                moves.push(Move::new(s, self.ep, 0, true));
            }
        }
    }

    fn generate_piece_moves(&self, moves: &mut Vec<Move>, ptype: Piece) {
        let color = self.side;
        let own = self.side_bb(color);
        let occ = self.occupancy();
        let mut bb = self.piece_bb[make_piece(ptype, color) as usize];
        while bb != 0 {
            let s = pop_lsb(&mut bb);
            let mut atk = match ptype {
                KNIGHT => KNIGHT_ATKS[s as usize],
                BISHOP => magics().bishop_attack(s, occ),
                ROOK => magics().rook_attack(s, occ),
                _ => magics().queen_attack(s, occ),
            };
            atk &= !own;
            while atk != 0 {
                let t = pop_lsb(&mut atk);
                moves.push(Move::new(s, t, 0, false));
            }
        }
    }

    fn generate_king_moves(&self, moves: &mut Vec<Move>) {
        let color = self.side;
        let enemy = other(color);
        let own = self.side_bb(color);
        let s = self.king_sq[color as usize];
        if s == NO_SQ {
            return;
        }
        let mut atk = KING_ATKS[s as usize] & !own;
        while atk != 0 {
            let t = pop_lsb(&mut atk);
            moves.push(Move::new(s, t, 0, false));
        }
        // Castling (rights present, pieces in place, path clear & safe).
        if self.board[s as usize] == make_piece(KING, color) && s != NO_SQ {
            if color == WHITE {
                // King side: e1->g1, squares f1/g1 clear and safe.
                if self.castling & CASTLE_WK != 0
                    && self.board[7] == make_piece(ROOK, color)
                    && self.board[5] == EMPTY
                    && self.board[6] == EMPTY
                    && !self.is_attacked(4, enemy)
                    && !self.is_attacked(5, enemy)
                    && !self.is_attacked(6, enemy)
                {
                    moves.push(Move::new(4, 6, 0, true));
                }
                // Queen side: e1->c1, squares b1/c1/d1 clear; d1 safe.
                if self.castling & CASTLE_WQ != 0
                    && self.board[0] == make_piece(ROOK, color)
                    && self.board[1] == EMPTY
                    && self.board[2] == EMPTY
                    && self.board[3] == EMPTY
                    && !self.is_attacked(4, enemy)
                    && !self.is_attacked(3, enemy)
                    && !self.is_attacked(2, enemy)
                {
                    moves.push(Move::new(4, 2, 0, true));
                }
            } else {
                // King side: e8->g8, squares f8/g8 clear and safe.
                if self.castling & CASTLE_BK != 0
                    && self.board[63] == make_piece(ROOK, color)
                    && self.board[61] == EMPTY
                    && self.board[62] == EMPTY
                    && !self.is_attacked(60, enemy)
                    && !self.is_attacked(61, enemy)
                    && !self.is_attacked(62, enemy)
                {
                    moves.push(Move::new(60, 62, 0, true));
                }
                // Queen side: e8->c8, squares b8/c8/d8 clear; d8 safe.
                if self.castling & CASTLE_BQ != 0
                    && self.board[56] == make_piece(ROOK, color)
                    && self.board[57] == EMPTY
                    && self.board[58] == EMPTY
                    && self.board[59] == EMPTY
                    && !self.is_attacked(60, enemy)
                    && !self.is_attacked(59, enemy)
                    && !self.is_attacked(58, enemy)
                {
                    moves.push(Move::new(60, 58, 0, true));
                }
            }
        }
    }

    // -------------------------------------------------------- make / unmake

    pub fn make_move(&mut self, m: Move) -> Undo {
        let from = m.from();
        let to = m.to();
        let mut undo = Undo {
            captured: EMPTY,
            captured_sq: to,
            castling: self.castling,
            ep: self.ep,
            halfmove: self.halfmove,
            fullmove: self.fullmove,
            key: self.key,
        };
        let z = zobrist();
        // IMPORTANT: the old EP square's key contribution must be sampled on
        // the pre-move board — the moving side's own pawn may be exactly the
        // piece that made the EP square capturable (or may move away from a
        // square that made it capturable).
        let old_ep_key = self.ep_key_contrib();
        let piece = self.board[from as usize];
        let ptype = piece_type(piece);
        let color = piece_color(piece);

        self.key ^= z.pieces[piece as usize][from as usize];

        // Captured piece (normal or en passant).
        let is_ep = m.special() && ptype == PAWN && self.board[to as usize] == EMPTY;
        if is_ep {
            let cap_sq = if color == WHITE { to - 8 } else { to + 8 };
            let cap = self.board[cap_sq as usize];
            undo.captured = cap;
            undo.captured_sq = cap_sq;
            self.board[cap_sq as usize] = EMPTY;
            self.piece_bb[cap as usize] &= !sq_bb(cap_sq);
            if piece_color(cap) == WHITE {
                self.white_bb &= !sq_bb(cap_sq);
            } else {
                self.black_bb &= !sq_bb(cap_sq);
            }
            self.key ^= z.pieces[cap as usize][cap_sq as usize];
        } else if self.board[to as usize] != EMPTY {
            let cap = self.board[to as usize];
            undo.captured = cap;
            self.board[to as usize] = EMPTY;
            self.piece_bb[cap as usize] &= !sq_bb(to);
            if piece_color(cap) == WHITE {
                self.white_bb &= !sq_bb(to);
            } else {
                self.black_bb &= !sq_bb(to);
            }
            self.key ^= z.pieces[cap as usize][to as usize];
        }

        // Move the piece itself.
        self.board[from as usize] = EMPTY;
        self.piece_bb[piece as usize] &= !sq_bb(from);
        if color == WHITE {
            self.white_bb &= !sq_bb(from);
        } else {
            self.black_bb &= !sq_bb(from);
        }
        let placed = if m.promo() != 0 {
            make_piece(m.promo(), color)
        } else {
            piece
        };
        self.board[to as usize] = placed;
        self.piece_bb[placed as usize] |= sq_bb(to);
        if color == WHITE {
            self.white_bb |= sq_bb(to);
        } else {
            self.black_bb |= sq_bb(to);
        }
        self.key ^= z.pieces[placed as usize][to as usize];

        if ptype == KING {
            self.king_sq[color as usize] = to;
            if m.special() {
                // Castling: also move the rook.
                let (rook_from, rook_to) = if to == from + 2 {
                    (from + 3, from + 1) // king side: h -> f
                } else {
                    (from - 4, from - 1) // queen side: a -> d
                };
                let rook = self.board[rook_from as usize];
                self.board[rook_from as usize] = EMPTY;
                self.piece_bb[rook as usize] &= !sq_bb(rook_from);
                if piece_color(rook) == WHITE {
                    self.white_bb &= !sq_bb(rook_from);
                } else {
                    self.black_bb &= !sq_bb(rook_from);
                }
                self.board[rook_to as usize] = rook;
                self.piece_bb[rook as usize] |= sq_bb(rook_to);
                if piece_color(rook) == WHITE {
                    self.white_bb |= sq_bb(rook_to);
                } else {
                    self.black_bb |= sq_bb(rook_to);
                }
                self.key ^= z.pieces[rook as usize][rook_from as usize]
                    ^ z.pieces[rook as usize][rook_to as usize];
            }
        }

        // Castling rights.
        let mut castle = self.castling;
        castle &= CASTLE_MASK[from as usize];
        castle &= CASTLE_MASK[to as usize];
        if castle != self.castling {
            self.key ^= z.castles[self.castling as usize] ^ z.castles[castle as usize];
            self.castling = castle;
        }

        // En passant square (only set if a double push happened).
        let mut ep = NO_SQ;
        if ptype == PAWN && (to as i32 - from as i32).abs() == 16 {
            ep = (from + to) / 2;
        }
        self.key ^= old_ep_key;
        self.ep = ep;
        if ep != NO_SQ && self.ep_capturable(ep) {
            self.key ^= z.ep[file_of(ep) as usize];
        }

        // Clocks.
        if ptype == PAWN || undo.captured != EMPTY {
            self.halfmove = 0;
        } else {
            self.halfmove += 1;
        }
        if color == BLACK {
            self.fullmove += 1;
        }

        // Side to move.
        self.side = other(self.side);
        self.key ^= z.side;

        self.history.push(self.key);
        undo
    }

    pub fn unmake_move(&mut self, m: Move, undo: Undo) {
        self.history.pop();
        let from = m.from();
        let to = m.to();
        let placed = self.board[to as usize];
        let color = piece_color(placed);

        // Remove the (possibly promoted) piece from `to`.
        self.board[to as usize] = EMPTY;
        self.piece_bb[placed as usize] &= !sq_bb(to);
        if color == WHITE {
            self.white_bb &= !sq_bb(to);
        } else {
            self.black_bb &= !sq_bb(to);
        }

        // Put the captured piece back.
        if undo.captured != EMPTY {
            let cap_sq = undo.captured_sq;
            self.board[cap_sq as usize] = undo.captured;
            self.piece_bb[undo.captured as usize] |= sq_bb(cap_sq);
            if piece_color(undo.captured) == WHITE {
                self.white_bb |= sq_bb(cap_sq);
            } else {
                self.black_bb |= sq_bb(cap_sq);
            }
        }

        // Restore the moved piece.
        let orig = if m.promo() != 0 {
            make_piece(PAWN, color)
        } else {
            placed
        };
        self.board[from as usize] = orig;
        self.piece_bb[orig as usize] |= sq_bb(from);
        if color == WHITE {
            self.white_bb |= sq_bb(from);
        } else {
            self.black_bb |= sq_bb(from);
        }

        if piece_type(orig) == KING {
            self.king_sq[color as usize] = from;
            if m.special() {
                let (rook_from, rook_to) = if to == from + 2 {
                    (from + 3, from + 1)
                } else {
                    (from - 4, from - 1)
                };
                let rook = self.board[rook_to as usize];
                self.board[rook_to as usize] = EMPTY;
                self.piece_bb[rook as usize] &= !sq_bb(rook_to);
                if piece_color(rook) == WHITE {
                    self.white_bb &= !sq_bb(rook_to);
                } else {
                    self.black_bb &= !sq_bb(rook_to);
                }
                self.board[rook_from as usize] = rook;
                self.piece_bb[rook as usize] |= sq_bb(rook_from);
                if piece_color(rook) == WHITE {
                    self.white_bb |= sq_bb(rook_from);
                } else {
                    self.black_bb |= sq_bb(rook_from);
                }
            }
        }

        self.castling = undo.castling;
        self.ep = undo.ep;
        self.halfmove = undo.halfmove;
        self.fullmove = undo.fullmove;
        self.side = other(self.side);
        self.key = undo.key;
    }

    // ----------------------------------------------------------- null move

    /// Make a null move (pass the turn): side flips, EP is cleared, the
    /// halfmove clock resets, castling rights are kept.
    pub fn make_null(&mut self) -> Undo {
        let undo = Undo {
            captured: EMPTY,
            captured_sq: NO_SQ,
            castling: self.castling,
            ep: self.ep,
            halfmove: self.halfmove,
            fullmove: self.fullmove,
            key: self.key,
        };
        let z = zobrist();
        // Remove the EP key contribution, then clear EP and flip sides.
        self.key ^= self.ep_key_contrib();
        self.ep = NO_SQ;
        self.halfmove = 0;
        self.side = other(self.side);
        self.key ^= z.side;
        self.history.push(self.key);
        undo
    }

    pub fn unmake_null(&mut self, undo: Undo) {
        self.history.pop();
        self.castling = undo.castling;
        self.ep = undo.ep;
        self.halfmove = undo.halfmove;
        self.fullmove = undo.fullmove;
        self.side = other(self.side);
        self.key = undo.key;
    }

    // ------------------------------------------------------------ draw utils

    /// True if the current position has occurred at least twice within the
    /// halfmove window (no intervening capture/pawn move).
    pub fn is_repetition(&self) -> bool {
        let key = self.key;
        let limit = (self.halfmove as usize).min(self.history.len());
        let mut count = 0;
        for &k in self.history.iter().rev().take(limit) {
            if k == key {
                count += 1;
            }
        }
        count >= 2
    }

    #[inline]
    pub fn is_fifty_move(&self) -> bool {
        self.halfmove >= 100
    }

    // ------------------------------------------------------------------ SEE

    /// Static Exchange Evaluation for move `m` (from the side-to-move's
    /// perspective). Positive means the exchange wins material.
    /// Approximate: no x-ray through queens/rooks/bishops, no pin awareness.
    pub fn see(&self, m: Move) -> i32 {
        let to = m.to();
        let (sq, value_on_sq) = if self.board[to as usize] != EMPTY {
            (to, piece_value(self.board[to as usize]))
        } else if m.special() && piece_type(self.board[m.from() as usize]) == PAWN {
            // En passant: the captured pawn sits behind `to`.
            let cap_sq = if self.side == WHITE { to - 8 } else { to + 8 };
            (cap_sq, piece_value(PAWN))
        } else {
            return 0;
        };
        self.see_rec(sq, self.occupancy(), self.side, value_on_sq, 0)
    }

    fn see_rec(&self, sq: Square, occ: u64, side: u8, value_on_sq: i32, used: u64) -> i32 {
        let attackers = self.attackers_to(sq, occ);
        // Least valuable attacker belonging to `side` that has not already
        // captured earlier in this exchange. The `used` mask is essential:
        // pawns are located by a direct board scan and every other piece via
        // its piece bitboard, and neither shrinks when `occ` drops the
        // capturing square. Without it, an attacker that just captured would
        // be found again on the next ply, the exchange would alternate forever
        // with `value_on_sq` pinned at the minimum, and this recursion would
        // never terminate (stack overflow in deep search).
        let mut best: Option<(Piece, Square)> = None;
        for i in 0..attackers.len {
            let (p, asq) = attackers.items[i];
            if piece_color(p) != side {
                continue;
            }
            if used & sq_bb(asq) != 0 {
                continue;
            }
            match best {
                None => best = Some((p, asq)),
                Some((bp, _)) => {
                    if piece_value(p) < piece_value(bp) {
                        best = Some((p, asq));
                    }
                }
            }
        }
        let Some((ap, asq)) = best else {
            return 0;
        };
        let av = piece_value(ap);
        if value_on_sq < av {
            // Capturing loses material; this side declines.
            return 0;
        }
        let new_occ = (occ & !sq_bb(asq)) | sq_bb(sq);
        let new_used = used | sq_bb(asq);
        value_on_sq - self.see_rec(sq, new_occ, other(side), av, new_used)
    }

    /// All pieces attacking `sq` given occupancy `occ` (normal blocking,
    /// no x-ray). Both colors.
    pub fn attackers_to(&self, sq: Square, occ: u64) -> AttackList {
        let mut list = AttackList::new();
        let f = file_of(sq);
        let r = rank_of(sq);
        // Pawn attackers. White pawns attack upward, so a white attacker of
        // `sq` sits one rank below it (only possible when `sq` is off rank 1);
        // black pawns attack downward, so a black attacker sits one rank above
        // `sq` (only possible when `sq` is off rank 8). The file guards keep
        // the diagonals from wrapping across the board edges, and the rank
        // guards keep sq-9 / sq-7 / sq+7 / sq+9 from falling off the board.
        if r > 0 {
            if f > 0 {
                let p = self.board[(sq - 9) as usize];
                if p == make_piece(PAWN, WHITE) {
                    list.push(p, sq - 9);
                }
            }
            if f < 7 {
                let p = self.board[(sq - 7) as usize];
                if p == make_piece(PAWN, WHITE) {
                    list.push(p, sq - 7);
                }
            }
        }
        if r < 7 {
            if f > 0 {
                let p = self.board[(sq + 7) as usize];
                if p == make_piece(PAWN, BLACK) {
                    list.push(p, sq + 7);
                }
            }
            if f < 7 {
                let p = self.board[(sq + 9) as usize];
                if p == make_piece(PAWN, BLACK) {
                    list.push(p, sq + 9);
                }
            }
        }
        // Knight attackers.
        let mut bb = KNIGHT_ATKS[sq as usize]
            & (self.piece_bb[make_piece(KNIGHT, WHITE) as usize]
                | self.piece_bb[make_piece(KNIGHT, BLACK) as usize]);
        while bb != 0 {
            let t = pop_lsb(&mut bb);
            list.push(self.board[t as usize], t);
        }
        // King attackers.
        let mut bb = KING_ATKS[sq as usize]
            & (self.piece_bb[make_piece(KING, WHITE) as usize]
                | self.piece_bb[make_piece(KING, BLACK) as usize]);
        while bb != 0 {
            let t = pop_lsb(&mut bb);
            list.push(self.board[t as usize], t);
        }
        // Rook/queen attackers.
        let rq = self.piece_bb[make_piece(ROOK, WHITE) as usize]
            | self.piece_bb[make_piece(ROOK, BLACK) as usize]
            | self.piece_bb[make_piece(QUEEN, WHITE) as usize]
            | self.piece_bb[make_piece(QUEEN, BLACK) as usize];
        if rq != 0 {
            let mut bb = magics().rook_attack(sq, occ) & rq;
            while bb != 0 {
                let t = pop_lsb(&mut bb);
                list.push(self.board[t as usize], t);
            }
        }
        // Bishop/queen attackers.
        let bq = self.piece_bb[make_piece(BISHOP, WHITE) as usize]
            | self.piece_bb[make_piece(BISHOP, BLACK) as usize]
            | self.piece_bb[make_piece(QUEEN, WHITE) as usize]
            | self.piece_bb[make_piece(QUEEN, BLACK) as usize];
        if bq != 0 {
            let mut bb = magics().bishop_attack(sq, occ) & bq;
            while bb != 0 {
                let t = pop_lsb(&mut bb);
                list.push(self.board[t as usize], t);
            }
        }
        list
    }
}

/// Small stack-allocated attacker list (avoids heap churn in SEE).
pub struct AttackList {
    pub items: [(Piece, Square); 24],
    pub len: usize,
}

impl AttackList {
    fn new() -> AttackList {
        AttackList {
            items: [(EMPTY, NO_SQ); 24],
            len: 0,
        }
    }
    fn push(&mut self, p: Piece, sq: Square) {
        if self.len < self.items.len() {
            self.items[self.len] = (p, sq);
            self.len += 1;
        }
    }
}

// ------------------------------------------------------------- FEN helpers

fn fen_piece(c: char) -> Piece {
    match c {
        'P' => make_piece(PAWN, WHITE),
        'N' => make_piece(KNIGHT, WHITE),
        'B' => make_piece(BISHOP, WHITE),
        'R' => make_piece(ROOK, WHITE),
        'Q' => make_piece(QUEEN, WHITE),
        'K' => make_piece(KING, WHITE),
        'p' => make_piece(PAWN, BLACK),
        'n' => make_piece(KNIGHT, BLACK),
        'b' => make_piece(BISHOP, BLACK),
        'r' => make_piece(ROOK, BLACK),
        'q' => make_piece(QUEEN, BLACK),
        'k' => make_piece(KING, BLACK),
        _ => EMPTY,
    }
}

fn fen_char(p: Piece) -> char {
    let upper = match piece_type(p) {
        PAWN => 'P',
        KNIGHT => 'N',
        BISHOP => 'B',
        ROOK => 'R',
        QUEEN => 'Q',
        KING => 'K',
        _ => '?',
    };
    if piece_color(p) == WHITE {
        upper
    } else {
        upper.to_ascii_lowercase()
    }
}

/// Parse a UCI move string like "e2e4" or "e7e8q".
pub fn parse_uci_move(s: &str) -> Option<Move> {
    let b = s.as_bytes();
    if b.len() < 4 {
        return None;
    }
    let from = ((b[1] - b'1') as u32) * 8 + (b[0] - b'a') as u32;
    let to = ((b[3] - b'1') as u32) * 8 + (b[2] - b'a') as u32;
    let promo = if b.len() >= 5 {
        match b[4] {
            b'q' => QUEEN,
            b'r' => ROOK,
            b'b' => BISHOP,
            b'n' => KNIGHT,
            _ => 0,
        }
    } else {
        0
    };
    if from >= 64 || to >= 64 {
        return None;
    }
    Some(Move::new(from, to, promo, false))
}

