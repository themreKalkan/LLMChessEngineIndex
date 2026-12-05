//! Core primitive types: colors, pieces, squares, and moves.
//!
//! Square indexing: a1 = 0, b1 = 1, ... h1 = 7, a2 = 8, ... h8 = 56, a8 = 63.
//! Pieces are encoded as a single byte:
//!   0        = empty
//!   1..=6    = white P N B R Q K
//!   9..=14   = black P N B R Q K   (color bit = bit 3)
//! so `piece_type(p) = p & 7` and `piece_color(p) = p >> 3`.

pub type Square = u32;
pub type Piece = u8;

pub const WHITE: u8 = 0;
pub const BLACK: u8 = 1;

pub const NO_PIECE: Piece = 0;
/// Alias used throughout the codebase.
pub const EMPTY: Piece = 0;
pub const PAWN: Piece = 1;
pub const KNIGHT: Piece = 2;
pub const BISHOP: Piece = 3;
pub const ROOK: Piece = 4;
pub const QUEEN: Piece = 5;
pub const KING: Piece = 6;

/// No en-passant target / no square.
pub const NO_SQ: Square = 64;

/// Castling right bits.
pub const CASTLE_WK: u8 = 1;
pub const CASTLE_WQ: u8 = 2;
pub const CASTLE_BK: u8 = 4;
pub const CASTLE_BQ: u8 = 8;

#[inline]
pub const fn piece_type(p: Piece) -> Piece {
    p & 7
}

#[inline]
pub const fn piece_color(p: Piece) -> u8 {
    p >> 3
}

#[inline]
pub const fn make_piece(t: Piece, color: u8) -> Piece {
    t | (color << 3)
}

#[inline]
pub const fn other(c: u8) -> u8 {
    c ^ 1
}

#[inline]
pub const fn sq(file: u32, rank: u32) -> Square {
    rank * 8 + file
}

#[inline]
pub const fn file_of(s: Square) -> u32 {
    (s % 8) as u32
}

#[inline]
pub const fn rank_of(s: Square) -> u32 {
    (s / 8) as u32
}

#[inline]
pub const fn sq_bb(s: Square) -> u64 {
    1u64 << s
}

/// Material value of a piece type (centipawns).
#[inline]
pub const fn piece_value(t: Piece) -> i32 {
    match t & 7 {
        PAWN => 100,
        KNIGHT => 320,
        BISHOP => 330,
        ROOK => 500,
        QUEEN => 950,
        KING => 0,
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// Move encoding (u16)
//
//   bits 0..5   : from square
//   bits 6..11  : to square
//   bits 12..14 : promotion piece type (0 = none, else 2..5 = N B R Q)
//   bit  15     : special flag (set for castling and en-passant captures)
//
// Promotion is distinguished from quiet/capture moves by promo != 0; a
// promotion capture therefore has both promo != 0 and a non-empty target.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Move(pub u16);

impl Move {
    #[inline]
    pub const fn new(from: Square, to: Square, promo: Piece, special: bool) -> Move {
        let mut m = (from as u16) | ((to as u16) << 6);
        if promo != 0 {
            m |= ((promo & 7) as u16) << 12;
        }
        if special {
            m |= 1 << 15;
        }
        Move(m)
    }

    #[inline]
    pub const fn from(self) -> Square {
        (self.0 & 0x3F) as Square
    }

    #[inline]
    pub const fn to(self) -> Square {
        ((self.0 >> 6) & 0x3F) as Square
    }

    /// Promotion piece type (0 if not a promotion).
    #[inline]
    pub const fn promo(self) -> Piece {
        ((self.0 >> 12) & 7) as Piece
    }

    /// True for castling and en-passant captures.
    #[inline]
    pub const fn special(self) -> bool {
        self.0 & (1 << 15) != 0
    }

    /// True for any move that is not a plain quiet/capture/promo move,
    /// i.e. castling or en passant.
    #[inline]
    pub const fn is_castle_or_ep(self) -> bool {
        self.special()
    }
}

/// Convert a move to UCI long algebraic notation, e.g. "e2e4", "e7e8q",
/// "e1g1" (castling is already expressed as king destination).
pub fn move_to_uci(m: Move) -> String {
    let mut buf = [b'.'; 4];
    buf[0] = b'a' + file_of(m.from()) as u8;
    buf[1] = b'1' + rank_of(m.from()) as u8;
    buf[2] = b'a' + file_of(m.to()) as u8;
    buf[3] = b'1' + rank_of(m.to()) as u8;
    let mut s = String::from_utf8_lossy(&buf).into_owned();
    if m.promo() != 0 {
        let p = match m.promo() {
            KNIGHT => 'n',
            BISHOP => 'b',
            ROOK => 'r',
            QUEEN => 'q',
            _ => 'q',
        };
        s.push(p);
    }
    s
}