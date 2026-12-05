#!/usr/bin/env python3
"""Independent reference perft — naive, dependency-free, written from scratch.

Deliberately simple/obvious implementation (tuple file/rank arithmetic, ray
scanning, make/unmake + king-safety filtering) so it can serve as ground
truth for debugging the Rust engine. Validated against CPW Perft_Results
before being trusted.

Board: list of 64 entries, index = rank*8 + file, rank 0 = rank 1 (white
home rank), file 0 = a-file. Uppercase = white, lowercase = black.
Moves: (frm, to, promo) with promo in 'qrbn' or None.

Usage:
  python ref_perft.py selftest
  python ref_perft.py perft <fen> <depth>
  python ref_perft.py branches <fen> <depth>   # perft(child, depth-1) per root move
"""
import sys
import time

WHITE, BLACK = 0, 1

KNIGHT_DELTAS = ((1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2))
KING_DELTAS = ((1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1))
ROOK_DIRS = ((1, 0), (-1, 0), (0, 1), (0, -1))
BISHOP_DIRS = ((1, 1), (1, -1), (-1, 1), (-1, -1))
QUEEN_DIRS = ROOK_DIRS + BISHOP_DIRS


def is_white(pc):
    return pc.isupper()


class Pos:
    __slots__ = ('board', 'side', 'castling', 'ep', 'kings')

    def __init__(self, fen):
        self.board = [None] * 64
        self.kings = [0, 0]
        parts = fen.split()
        rows = parts[0].split('/')
        for i, row in enumerate(rows):
            rank = 7 - i  # rows[0] is rank 8
            file = 0
            for ch in row:
                if ch.isdigit():
                    file += int(ch)
                else:
                    sq = (rank << 3) | file
                    self.board[sq] = ch
                    if ch == 'K':
                        self.kings[WHITE] = sq
                    elif ch == 'k':
                        self.kings[BLACK] = sq
                    file += 1
        self.side = WHITE if parts[1] == 'w' else BLACK
        cas = parts[2] if len(parts) > 2 else '-'
        self.castling = '' if cas == '-' else cas
        ep = parts[3] if len(parts) > 3 else '-'
        if ep == '-':
            self.ep = -1
        else:
            self.ep = ((int(ep[1]) - 1) << 3) | (ord(ep[0]) - ord('a'))

    def uci(self, mv):
        frm, to, promo = mv
        s = 'abcdefgh'[frm & 7] + str((frm >> 3) + 1)
        s += 'abcdefgh'[to & 7] + str((to >> 3) + 1)
        if promo:
            s += promo
        return s


def attacked(p, sq, by):
    """Is square `sq` attacked by side `by`?"""
    board = p.board
    f = sq & 7
    r = sq >> 3
    by_w = by == WHITE
    # pawns: a white pawn attacks sq from (f±1, r-1); black from (f±1, r+1)
    pr = r - 1 if by_w else r + 1
    if 0 <= pr <= 7:
        pawn = 'P' if by_w else 'p'
        if f > 0 and board[(pr << 3) | (f - 1)] == pawn:
            return True
        if f < 7 and board[(pr << 3) | (f + 1)] == pawn:
            return True
    # knights
    knight = 'N' if by_w else 'n'
    for df, dr in KNIGHT_DELTAS:
        nf, nr = f + df, r + dr
        if 0 <= nf <= 7 and 0 <= nr <= 7 and board[(nr << 3) | nf] == knight:
            return True
    # king
    king = 'K' if by_w else 'k'
    for df, dr in KING_DELTAS:
        nf, nr = f + df, r + dr
        if 0 <= nf <= 7 and 0 <= nr <= 7 and board[(nr << 3) | nf] == king:
            return True
    # rooks/queens
    for df, dr in ROOK_DIRS:
        nf, nr = f, r
        while True:
            nf += df
            nr += dr
            if nf < 0 or nf > 7 or nr < 0 or nr > 7:
                break
            pc = board[(nr << 3) | nf]
            if pc is not None:
                if is_white(pc) == by_w and (pc == 'R' or pc == 'Q' or pc == 'r' or pc == 'q'):
                    return True
                break
    # bishops/queens
    for df, dr in BISHOP_DIRS:
        nf, nr = f, r
        while True:
            nf += df
            nr += dr
            if nf < 0 or nf > 7 or nr < 0 or nr > 7:
                break
            pc = board[(nr << 3) | nf]
            if pc is not None:
                if is_white(pc) == by_w and (pc == 'B' or pc == 'Q' or pc == 'b' or pc == 'q'):
                    return True
                break
    return False


def gen_pseudo(p):
    board = p.board
    side = p.side
    side_w = side == WHITE
    ep = p.ep
    moves = []
    add = moves.append
    for sq in range(64):
        pc = board[sq]
        if pc is None or is_white(pc) != side_w:
            continue
        f = sq & 7
        r = sq >> 3
        t = pc.upper()
        if t == 'P':
            if side_w:
                d = 8
                start = 1
                promor = 7
            else:
                d = -8
                start = 6
                promor = 0
            one = sq + d
            if board[one] is None:
                if (one >> 3) == promor:
                    add((sq, one, 'q'))
                    add((sq, one, 'r'))
                    add((sq, one, 'b'))
                    add((sq, one, 'n'))
                else:
                    add((sq, one, None))
                    if r == start:
                        two = sq + (d << 1)
                        if board[two] is None:
                            add((sq, two, None))
            for df in (-1, 1):
                nf = f + df
                if nf < 0 or nf > 7:
                    continue
                to = one + df
                occ = board[to]
                if occ is not None and is_white(occ) != side_w:
                    if (to >> 3) == promor:
                        add((sq, to, 'q'))
                        add((sq, to, 'r'))
                        add((sq, to, 'b'))
                        add((sq, to, 'n'))
                    else:
                        add((sq, to, None))
                elif to == ep:
                    add((sq, to, None))
        elif t == 'N':
            knight = 'n' if not side_w else 'N'
            for df, dr in KNIGHT_DELTAS:
                nf, nr = f + df, r + dr
                if 0 <= nf <= 7 and 0 <= nr <= 7:
                    to = (nr << 3) | nf
                    occ = board[to]
                    if occ is None or is_white(occ) != side_w:
                        add((sq, to, None))
        elif t == 'K':
            for df, dr in KING_DELTAS:
                nf, nr = f + df, r + dr
                if 0 <= nf <= 7 and 0 <= nr <= 7:
                    to = (nr << 3) | nf
                    occ = board[to]
                    if occ is None or is_white(occ) != side_w:
                        add((sq, to, None))
            # castling
            cas = p.castling
            if side_w:
                if sq == 4:
                    if 'K' in cas and board[5] is None and board[6] is None and board[7] == 'R':
                        if not attacked(p, 4, BLACK) and not attacked(p, 5, BLACK) and not attacked(p, 6, BLACK):
                            add((4, 6, None))
                    if 'Q' in cas and board[1] is None and board[2] is None and board[3] is None and board[0] == 'R':
                        if not attacked(p, 4, BLACK) and not attacked(p, 3, BLACK) and not attacked(p, 2, BLACK):
                            add((4, 2, None))
            else:
                if sq == 60:
                    if 'k' in cas and board[61] is None and board[62] is None and board[63] == 'r':
                        if not attacked(p, 60, WHITE) and not attacked(p, 61, WHITE) and not attacked(p, 62, WHITE):
                            add((60, 62, None))
                    if 'q' in cas and board[57] is None and board[58] is None and board[59] is None and board[56] == 'r':
                        if not attacked(p, 60, WHITE) and not attacked(p, 59, WHITE) and not attacked(p, 58, WHITE):
                            add((60, 58, None))
        else:
            if t == 'R':
                dirs = ROOK_DIRS
            elif t == 'B':
                dirs = BISHOP_DIRS
            else:
                dirs = QUEEN_DIRS
            for df, dr in dirs:
                nf, nr = f, r
                while True:
                    nf += df
                    nr += dr
                    if nf < 0 or nf > 7 or nr < 0 or nr > 7:
                        break
                    to = (nr << 3) | nf
                    occ = board[to]
                    if occ is None:
                        add((sq, to, None))
                    else:
                        if is_white(occ) != side_w:
                            add((sq, to, None))
                        break
    return moves


def make(p, mv):
    frm, to, promo = mv
    board = p.board
    side = p.side
    side_w = side == WHITE
    pc = board[frm]
    t = pc.upper()
    # undo info: (ep_old, castling_old, cap_sq, cap_piece, rook_move_or_None)
    undo = [p.ep, p.castling, -1, None, None]
    p.ep = -1
    if t == 'P' and to == undo[0]:
        # en passant capture (to is the ep square)
        cap_sq = to - 8 if side_w else to + 8
        cap = board[cap_sq]
        board[cap_sq] = None
        undo[2] = cap_sq
        undo[3] = cap
    else:
        cap = board[to]
        if cap is not None:
            undo[2] = to
            undo[3] = cap
        board[to] = None
    if promo:
        board[to] = promo.upper() if side_w else promo.lower()
    else:
        board[to] = pc
    board[frm] = None
    if t == 'K' and (to - frm == 2 or frm - to == 2):
        if to == 6:
            board[5] = board[7]
            board[7] = None
            undo[4] = (7, 5)
        elif to == 2:
            board[3] = board[0]
            board[0] = None
            undo[4] = (0, 3)
        elif to == 62:
            board[61] = board[63]
            board[63] = None
            undo[4] = (63, 61)
        elif to == 58:
            board[59] = board[56]
            board[56] = None
            undo[4] = (56, 59)
    if t == 'K':
        p.kings[side] = to
    if t == 'P' and (to - frm == 16 or frm - to == 16):
        p.ep = (frm + to) >> 1
    cas = p.castling
    if t == 'K':
        if side_w:
            cas = cas.replace('K', '').replace('Q', '')
        else:
            cas = cas.replace('k', '').replace('q', '')
    for sq_, letter in ((0, 'Q'), (7, 'K'), (56, 'q'), (63, 'k')):
        if frm == sq_ or to == sq_:
            cas = cas.replace(letter, '')
    p.castling = cas
    p.side ^= 1
    return tuple(undo)


def unmake(p, mv, undo):
    frm, to, promo = mv
    board = p.board
    side = p.side ^ 1
    p.side = side
    p.ep = undo[0]
    p.castling = undo[1]
    cap_sq, cap = undo[2], undo[3]
    rook = undo[4]
    mvpc = board[to]
    if rook is not None:
        rf, rt = rook
        board[rf] = board[rt]
        board[rt] = None
    if promo:
        board[frm] = 'P' if side == WHITE else 'p'
    else:
        board[frm] = mvpc
    if mvpc.upper() == 'K':
        p.kings[side] = frm
    if cap is not None:
        board[cap_sq] = cap
    # Normal capture: cap_sq == to, restore the captured piece there.
    # En passant: cap_sq != to; the ep square must be left empty.
    board[to] = cap if cap_sq == to else None


def legal_moves(p):
    out = []
    for mv in gen_pseudo(p):
        undo = make(p, mv)
        # side that moved is p.side ^ 1 now; attacker is p.side
        if not attacked(p, p.kings[p.side ^ 1], p.side):
            out.append(mv)
        unmake(p, mv, undo)
    return out


def perft(p, d):
    if d == 0:
        return 1
    mvs = legal_moves(p)
    if d == 1:
        return len(mvs)
    total = 0
    for mv in mvs:
        undo = make(p, mv)
        total += perft(p, d - 1)
        unmake(p, mv, undo)
    return total


STARTPOS = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"
POS3 = "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1"
POS4 = "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1"
POS5 = "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 0 1"


def selftest():
    cases = [
        (STARTPOS, [(1, 20), (2, 400), (3, 8902), (4, 197281)]),
        (POS3, [(1, 14), (2, 191), (3, 2812), (4, 43238)]),
        (POS4, [(1, 6), (2, 264), (3, 9467), (4, 422333)]),
        (POS5, [(1, 44), (2, 1486), (3, 62379)]),
    ]
    ok = True
    for fen, depths in cases:
        p = Pos(fen)
        for d, expect in depths:
            t0 = time.time()
            got = perft(p, d)
            dt = time.time() - t0
            status = "OK " if got == expect else "FAIL"
            if got != expect:
                ok = False
            print(f"{status} perft({d}) = {got:>12,} (expect {expect:>12,})  [{dt:.1f}s]")
    print("SELFTEST", "PASS" if ok else "FAIL")
    return 0 if ok else 1


def main():
    mode = sys.argv[1]
    if mode == 'selftest':
        sys.exit(selftest())
    fen = sys.argv[2]
    depth = int(sys.argv[3])
    p = Pos(fen)
    if mode == 'perft':
        t0 = time.time()
        n = perft(p, depth)
        print(f"perft({depth}) = {n:,}  [{time.time()-t0:.1f}s]")
    elif mode == 'branches':
        # per-branch counts: for each root move, perft(child, depth-1)
        total = 0
        t0 = time.time()
        for mv in legal_moves(p):
            undo = make(p, mv)
            n = perft(p, depth - 1)
            unmake(p, mv, undo)
            total += n
            print(f"{p.uci(mv)} -> {n:,}")
        print(f"total perft({depth}) = {total:,}  [{time.time()-t0:.1f}s]")
    else:
        print("unknown mode")
        sys.exit(2)


if __name__ == '__main__':
    main()