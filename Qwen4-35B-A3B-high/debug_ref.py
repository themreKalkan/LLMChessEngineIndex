#!/usr/bin/env python3
"""Debug helpers for ref_perft.py — inspect board state and move lists."""
import sys
from ref_perft import Pos, legal_moves, gen_pseudo, make, unmake, attacked, perft, POS3, POS4

def show(p, label):
    print(f"--- {label} (side={'w' if p.side==0 else 'b'}, ep={p.ep}, cas={p.castling!r}, kings={p.kings}) ---")
    for rank in range(7, -1, -1):
        row = ''
        for file in range(8):
            pc = p.board[(rank << 3) | file]
            row += (pc if pc else '.')
        print(row)

def main():
    what = sys.argv[1] if len(sys.argv) > 1 else 'pos3'
    if what == 'pos3':
        p = Pos(POS3)
        show(p, 'pos3 root')
        mvs = legal_moves(p)
        print(f"white legal moves ({len(mvs)}):", [p.uci(m) for m in mvs])
        # after first white move, list black replies
        for wmv in mvs[:3]:
            undo = make(p, wmv)
            show(p, f'after {p.uci(wmv) if False else ""}')
            bmvs = legal_moves(p)
            print(f"black replies to {wmv} ({len(bmvs)}):", [p.uci(m) for m in bmvs])
            pseudo = gen_pseudo(p)
            print(f"black pseudo ({len(pseudo)}):", [p.uci(m) for m in pseudo])
            unmake(p, wmv, undo)
        # check board restored
        show(p, 'pos3 root again')
    elif what == 'pos3d2':
        # perft(2) breakdown: count black replies per white move
        p = Pos(POS3)
        total = 0
        for wmv in legal_moves(p):
            undo = make(p, wmv)
            n = len(legal_moves(p))
            total += n
            unmake(p, wmv, undo)
            print(f"{wmv}: {n}")
        print("total:", total)

if __name__ == '__main__':
    main()