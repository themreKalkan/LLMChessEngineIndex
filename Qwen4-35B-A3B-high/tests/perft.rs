//! Perft (performance test) suite: counts leaf nodes of the legal-move tree
//! to a given depth and compares against known-correct values.

use qwen_chess::position::Position;

fn perft(pos: &mut Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = pos.generate_legal_moves();
    if depth == 1 {
        return moves.len() as u64;
    }
    let mut nodes = 0u64;
    for m in moves {
        let undo = pos.make_move(m);
        nodes += perft(pos, depth - 1);
        pos.unmake_move(m, undo);
    }
    nodes
}

const STARTPOS: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

#[test]
fn perft_startpos() {
    let mut pos = Position::from_fen(STARTPOS);
    assert_eq!(perft(&mut pos, 1), 20);
    assert_eq!(perft(&mut pos, 2), 400);
    assert_eq!(perft(&mut pos, 3), 8_902);
    assert_eq!(perft(&mut pos, 4), 197_281);
    assert_eq!(perft(&mut pos, 5), 4_865_609);
}

#[test]
#[ignore] // slow: ~119M nodes
fn perft_startpos_6() {
    let mut pos = Position::from_fen(STARTPOS);
    // CPW Perft_Results (Initial Position, depth 6): 119,060,324
    assert_eq!(perft(&mut pos, 6), 119_060_324);
}

/// CPW Perft_Results, Position 2 ("Kiwipete"): heavy castling/EP/promotion mix.
#[test]
fn perft_kiwipete() {
    let mut pos =
        Position::from_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
    assert_eq!(perft(&mut pos, 1), 48);
    assert_eq!(perft(&mut pos, 2), 2_039);
    assert_eq!(perft(&mut pos, 3), 97_862);
    assert_eq!(perft(&mut pos, 4), 4_085_603);
}

#[test]
#[ignore] // slow: ~194M nodes
fn perft_kiwipete_5() {
    let mut pos =
        Position::from_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
    // CPW Perft_Results, Position 2, depth 5: 193,690,690
    assert_eq!(perft(&mut pos, 5), 193_690_690);
}

#[test]
fn perft_pos3() {
    let mut pos = Position::from_fen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1");
    assert_eq!(perft(&mut pos, 1), 14);
    assert_eq!(perft(&mut pos, 2), 191);
    assert_eq!(perft(&mut pos, 3), 2_812);
    assert_eq!(perft(&mut pos, 4), 43_238);
}

#[test]
#[ignore] // slow: ~675k nodes with heavy EP/castle traffic
fn perft_pos3_5() {
    let mut pos = Position::from_fen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1");
    assert_eq!(perft(&mut pos, 5), 674_624);
}

#[test]
fn perft_pos4() {
    let mut pos =
        Position::from_fen("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1");
    assert_eq!(perft(&mut pos, 1), 6);
    assert_eq!(perft(&mut pos, 2), 264);
    assert_eq!(perft(&mut pos, 3), 9_467);
    // CPW Perft_Results, Position 4, depth 4: 422,333
    assert_eq!(perft(&mut pos, 4), 422_333);
}

#[test]
#[ignore] // slow: ~1.6M nodes, promotion-heavy
fn perft_pos4_5() {
    let mut pos =
        Position::from_fen("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1");
    // CPW Perft_Results, Position 4, depth 5: 15,833,292.
    // The earlier 15,971,102 constant was a transcription error, not an
    // engine bug: the bitboard engine and the independent naive Python
    // reference (ref_perft.py) agree branch-by-branch on 15,833,292, and
    // depths 1-4 already match the published CPW counts exactly.
    assert_eq!(perft(&mut pos, 5), 15_833_292);
}

#[test]
fn perft_pos5() {
    let mut pos = Position::from_fen("rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 0 1");
    assert_eq!(perft(&mut pos, 1), 44);
    assert_eq!(perft(&mut pos, 2), 1_486);
    assert_eq!(perft(&mut pos, 3), 62_379);
    assert_eq!(perft(&mut pos, 4), 2_103_487);
}

#[test]
#[ignore] // slow: ~90M nodes
fn perft_pos5_5() {
    let mut pos = Position::from_fen("rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 0 1");
    assert_eq!(perft(&mut pos, 5), 89_941_194);
}