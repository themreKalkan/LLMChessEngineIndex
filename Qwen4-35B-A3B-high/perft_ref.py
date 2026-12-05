"""Reference perft via python-chess: per-branch subtree counts for bisecting
the pos4 d5 discrepancy against the Rust engine. Usage:
  python perft_ref.py [--fen FEN] [--seq uci,uci,...] [--depth N] [--moves]
"""
import argparse
import sys

sys.path.insert(0, r"C:\Users\Monster\Desktop\ChessEngineIndex\Qwen4-35B-high\.pylibs")
import chess  # noqa: E402

DEFAULT_FEN = "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1"


def perft(board, depth):
    if depth == 0:
        return 1
    nodes = 0
    for m in board.legal_moves:
        board.push(m)
        nodes += perft(board, depth - 1)
        board.pop()
    return nodes


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--fen", default=DEFAULT_FEN)
    ap.add_argument("--seq", default="", help="comma-separated UCI moves from the FEN position")
    ap.add_argument("--depth", type=int, default=4)
    ap.add_argument("--moves", action="store_true", help="print sorted legal move list only")
    args = ap.parse_args()

    board = chess.Board(args.fen)
    for u in filter(None, args.seq.split(",")):
        board.push_uci(u)

    if args.moves:
        v = sorted(m.uci() for m in board.legal_moves)
        print(f"legal moves ({len(v)}): {v}")
        return

    total = 0
    out = []
    for m in board.legal_moves:
        board.push(m)
        n = perft(board, args.depth)
        board.pop()
        out.append((m.uci(), n))
        total += n
    for u, n in sorted(out):
        print(f"  {u} -> {n}")
    print(f"  TOTAL at depth {args.depth}: {total}")


if __name__ == "__main__":
    main()
