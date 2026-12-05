//! Regression tests for the two SEE / attack-scan bugs found during bring-up.
//!
//! 1. `attackers_to` indexed `sq - 9` / `sq - 7` / `sq + 7` / `sq + 9` without
//!    rank guards, so asking for the attackers of a rank-1 or rank-8 square
//!    wrapped the index and panicked ("index out of bounds"). The fix added
//!    `r > 0` / `r < 7` guards matching `is_attacked`.
//!
//! 2. `see_rec` re-discovered an attacker that had already captured (pawns are
//!    located by a direct board scan that ignores occupancy), so a mutual pawn
//!    exchange alternated forever and overflowed the stack. The fix threads a
//!    `used` mask through the recursion.
//!
//! Both positions below are synthetic; they only need to parse.

use qwen_chess::position::Position;
use qwen_chess::types::Move;

/// Attackers of rank-1 / rank-8 squares must not panic, and pawn scans on the
/// back rows must still be correct.
#[test]
fn attackers_to_edge_ranks_do_not_panic() {
    // Black pawn a2, white pawn h7; kings parked on the d-file, far from the
    // squares under test, so the counts are easy to predict.
    let pos = Position::from_fen("3k4/7P/8/8/8/8/p7/3K4 w - - 0 1");
    let occ = pos.occupancy();

    // Rank 1: only the black pawn on a2 attacks b1.
    assert_eq!(pos.attackers_to(1, occ).len, 1, "b1 should be attacked by a2");
    assert_eq!(pos.attackers_to(0, occ).len, 0, "a1 is untouched");
    assert_eq!(pos.attackers_to(7, occ).len, 0, "h1 is untouched");

    // Rank 8: only the white pawn on h7 attacks g8.
    assert_eq!(pos.attackers_to(62, occ).len, 1, "g8 should be attacked by h7");
    assert_eq!(pos.attackers_to(56, occ).len, 0, "a8 is untouched");
    assert_eq!(pos.attackers_to(63, occ).len, 0, "h8 is untouched");
}

/// A mutual pawn capture must terminate via the `used` mask in `see_rec`.
#[test]
fn see_mutual_pawn_capture_terminates() {
    // White pawn d4, black pawns e5 + d6.  d4xe5 is recaptured by d6 and White
    // has no further recapture, so the exchange is even (SEE == 0).  Without
    // the `used` mask the same two pawns would keep recapturing forever.
    let pos = Position::from_fen("3k4/8/3p4/4p3/3P4/8/8/3K4 w - - 0 1");
    let mv = Move::new(27, 36, 0, false); // d4xe5
    assert_eq!(pos.see(mv), 0);
}