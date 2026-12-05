# nkl-engine

A classic-style chess engine built from scratch in Rust.

## Features

- Fast bitboard representation (`src/board.rs`) with full legal move generation
  (castling, en passant, promotions), Zobrist hashing, and incremental make/unmake.
- Classic evaluation function (`src/eval.rs`): material values, piece-square tables,
  pawn structure (doubled/isolated pawns), and simple mobility terms.
- Iterative deepening alpha-beta search (`src/search.rs`) with aspiration windows,
  fail-soft TT (EXACT/LOWER/UPPER), quiescence search with SEE pruning,
  MVV-LVA move ordering + TT move + killers + history heuristic,
  50-move-rule draw handling, threefold repetition detection, and mate-in-X detection.
- UCI interface (`src/main.rs`) plus `perft` and `moves` subcommands.

## Usage

```bash
# default: UCI loop (reads stdin, prints UCI)
cargo run --release

# perft check (startpos depth 5 = 4865609)
cargo run --release -- perft 5

# legal moves for a FEN
cargo run --release -- moves "7k/5Q2/6K1/8/8/8/8/8 w - - 0 1"
```

UCI example:

```
~$ ./nkl-engine.exe
> uci
id name nkl-engine
id author nkl
...
> position startpos
> go depth 8
info depth 8 score cp 30 time ... nodes ...
bestmove b1c3
> quit
```

## Building

```bash
cargo build --release
cargo test --release
```

## Notes

- This is a learning-oriented classic engine: no NNUE, no pawn-breaks table, no
  LMR/futility extensions, no bishop-pair term. It is deliberately simple while
  remaining correct, deterministic, and reasonably strong at low depths.
- Perft results verified against known startpos/kiwipete values.
