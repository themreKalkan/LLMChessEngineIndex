//! Controlled throughput benchmarks (not part of the pass/fail suite logic).
//! Run with: cargo test --release --test bench -- --nocapture

use qwen_chess::position::Position;
use std::hint::black_box;
use std::io::Write;
use std::time::Instant;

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
        let u = pos.make_move(m);
        nodes += perft(pos, depth - 1);
        pos.unmake_move(m, u);
    }
    nodes
}

const STARTPOS: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// Raw CPU sanity check with black_box so the optimizer cannot elide the loop.
#[test]
fn bench_raw_cpu() {
    let start = Instant::now();
    let mut acc: u64 = 0;
    for i in 0..20_000_000u64 {
        acc = acc.wrapping_mul(1_103_515_245).wrapping_add(i);
        acc = black_box(acc);
    }
    let elapsed = start.elapsed().as_secs_f64();
    std::fs::write(
        "raw_cpu_result.txt",
        format!("raw loop: 20M iters in {:.3}s = {:.1} M iter/s (acc={})", elapsed, 20.0 / elapsed, acc),
    )
    .ok();
    println!(
        "raw loop: 20M iters in {:.3}s = {:.1} M iter/s",
        elapsed,
        20.0 / elapsed
    );
}

/// Staged perft from the start position: writes each depth's result to
/// perft_progress.log immediately (flushed) so we can see where it stalls.
#[test]
fn bench_perft_staged() {
    let expected = [0u64, 20, 400, 8_902, 197_281, 4_865_609];
    let mut log = std::fs::File::create("perft_progress.log").expect("create log");
    for depth in 1..=5u32 {
        let mut pos = Position::from_fen(STARTPOS);
        let start = Instant::now();
        let n = perft(&mut pos, depth);
        let elapsed = start.elapsed().as_secs_f64();
        let nps = if elapsed > 0.0 { n as f64 / elapsed } else { f64::INFINITY };
        let line = format!(
            "perft({}) = {} nodes (expected {}) in {:.4}s = {:.0} nps",
            depth, n, expected[depth as usize], elapsed, nps
        );
        writeln!(log, "{}", line).ok();
        log.flush().ok();
        println!("{}", line);
        assert_eq!(n, expected[depth as usize], "perft({}) count mismatch", depth);
    }
}

#[test]
fn bench_perft4() {
    let mut pos = Position::from_fen(STARTPOS);
    let start = Instant::now();
    let n = perft(&mut pos, 4);
    let elapsed = start.elapsed().as_secs_f64();
    println!(
        "perft(4) = {} nodes in {:.3}s = {:.0} nps",
        n,
        elapsed,
        n as f64 / elapsed
    );
    assert_eq!(n, 197_281);
}