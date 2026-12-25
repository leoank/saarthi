"""The terminal UI, 100 cells by 40, in bytes for a real terminal. Two cells of margin all round, a column of signs, a text's edge, a right edge; a row is two lines and one of rest.
The Hindi uses kitty's text sizing (OSC 66): at three quarters of double size a word's own headline falls on the middle of its cell, where ─ is. `plain` leaves it out."""

import re
import textwrap

import seals
import theme
from content import HI, PROMPT, REPLY, SESS, Q
from parts import SAY, short
from phone import ANS, CODE
from shapely.geometry import LineString, Polygon
from shapely.geometry import box as rectangle
from shapely.ops import unary_union

C = 100
P = theme.DUSK
BR = [(0, 0, 1), (0, 1, 2), (0, 2, 4), (1, 0, 8), (1, 1, 16), (1, 2, 32), (0, 3, 64), (1, 3, 128)]


def pts(ps, closed):
    n = [tuple(map(float, z)) for z in re.findall(r"(-?[\d.]+) (-?[\d.]+)", seals.smooth(ps, closed))]
    o = [n[0]]
    for i in range(1, len(n) - 2, 3):
        a, b, c, d = o[-1], n[i], n[i + 1], n[i + 2]
        o += [
            tuple((1 - t) ** 3 * a[k] + 3 * t * (1 - t) ** 2 * b[k] + 3 * t * t * (1 - t) * c[k] + t**3 * d[k] for k in (0, 1))
            for t in (0.25, 0.5, 0.75, 1)
        ]
    return o


def sign(fig, w=5, h=2, px=6.5, py=9.75, cut=0.42):
    F = seals.FIG[fig]
    g = unary_union(
        [
            Polygon(pts(F["body"], True)).buffer(0),
            *[Polygon(pts(b, True)).buffer(0) for b in F["back"]],
            *[LineString(pts(c, False)).buffer(v * 0.9) for c, v in F["strokes"] if v > 1.7],
        ]
    )
    x0, y0, x1, y1 = g.bounds
    W, H = w * 2 * px, h * 4 * py
    k = min(W / (x1 - x0), H / (y1 - y0))
    ox, oy = (W - (x1 - x0) * k) / 2, (H - (y1 - y0) * k) / 2
    q = px * py / k / k
    on = lambda i, j: (
        g.intersection(
            rectangle(x0 + (i * px - ox) / k, y0 + (j * py - oy) / k, x0 + ((i + 1) * px - ox) / k, y0 + ((j + 1) * py - oy) / k)
        ).area
        / q
        > cut
    )
    return ["".join(chr(0x2800 + sum(b for x, y, b in BR if on(cx * 2 + x, cy * 4 + y))) for cx in range(w)) for cy in range(h)]


class T:
    def __init__(s, rows, plain=False):
        s.R = rows
        s.plain = plain
        s.ch = [[" "] * C for _ in range(rows)]
        s.fg = [[P["text"]] * C for _ in range(rows)]
        s.bg = [[P["ground"]] * C for _ in range(rows)]
        s.bo = [[0] * C for _ in range(rows)]
        s.big = {}
        s.skip = set()

    def t(s, x, y, *sp):
        for z in sp:
            tx, c, *r = (z, "text") if isinstance(z, str) else z
            for q in tx:
                if 0 <= x < C and 0 <= y < s.R:
                    s.ch[y][x] = q
                    s.fg[y][x] = P.get(c, c)
                    s.bo[y][x] = "b" in r
                x += 1
        return x

    def r(s, xr, y, *sp):
        s.t(xr - sum(len(z if isinstance(z, str) else z[0]) for z in sp), y, *sp)

    def fill(s, x0, y0, x1, y1, c):
        for y in range(y0, y1):
            for x in range(x0, x1):
                s.bg[y][x] = P.get(c, c)

    def word(s, x, y, text, w, c, z=None):
        s.big[(x, y)] = (text, w, P[c], z or f"s=2:w={w}:n=3:d=4")
        s.skip |= {(x + i, y + j) for i in range(2 * w) for j in (0, 1)}

    def head(s, x0, xt, x1, y, key, note, kind, w, box=None):
        """The box rule from x0 to x1, the word ending where the rule goes on. `box` is the row of the pane's foot."""
        c = dict(needs="attention", run="run").get(kind, "text-soft")
        lc = "attention-rule" if kind == "needs" else "rule-strong"
        s.t(x0, y, (("┌" if box else "─") + "─" * (x1 - x0 - 2) + ("┐" if box else "─"), lc))
        x = xt
        en = HI[key][1]
        if not s.plain:
            s.word(xt, y, HI[key][0], w, c)
            x = xt + 2 * w
        s.t(x - (1 if s.plain else 0), y, (" " + en + " ", "text", "b"))
        if note:
            s.r(
                x1 - (2 if box else 0),
                y,
                (" " + note + (" " if box else ""), c if note.isdigit() else "text-dim", "b" if note.isdigit() else ""),
            )
        if box:
            for j in range(y + 1, box):
                s.t(x0, j, ("│", lc))
                s.t(x1 - 1, j, ("│", lc))
            s.t(x0, box, ("└" + "─" * (x1 - x0 - 2) + "┘", lc))

    def seal(s, x, y, m):
        c = P["seals"][seals.MINE[m][1]]
        for i, l in enumerate(sign(seals.MINE[m][0], cut=0.30 if m == "heron" else 0.42)):
            s.t(x, y + i, (l, c[3]))

    def ansi(s):
        h = lambda c: ";".join(str(int(c[i : i + 2], 16)) for i in (1, 3, 5))
        o = "\x1b[?7l"
        for y in range(s.R):
            k = None
            x = 0
            while x < C:
                if (x, y) in s.big:
                    tx, w, c, z = s.big[(x, y)]
                    o += f"\x1b[0;38;2;{h(c)};48;2;{h(s.bg[y][x])}m\x1b]66;{z};{tx}\x07\x1b[{x + 2 * w + 1}G"
                    x += 2 * w
                    k = None
                    continue
                if (x, y) in s.skip:
                    while (x, y) in s.skip:
                        x += 1
                    o += f"\x1b[{x + 1}G"
                    k = None
                    continue
                q = (s.fg[y][x], s.bg[y][x], s.bo[y][x])
                if q != k:
                    o += f"\x1b[0{';1' if q[2] else ''};38;2;{h(q[0])};48;2;{h(q[1])}m"
                    k = q
                o += s.ch[y][x]
                x += 1
            o += "\x1b[0m" + ("\r\n" if y < s.R - 1 else "")
        return o + "\x1b[?7h\n"


MARK = dict(needs=("▸", "attention"), run=("⊕", "run-bright"), ready=("▹", "text-soft"), fail=("×", "bad"))


def frame(s):
    s.fill(0, 0, C, 4, "shade")
    s.fill(0, s.R - 3, C, s.R, "shade")
    if s.plain:
        s.t(2, 1, ("⊕", "text", "b"))
        s.t(5, 1, ("saarthi", "text", "b"))
    else:
        s.word(2, 1, "⊕", 1, "text", "s=2:w=1:n=3:d=4")
        s.word(5, 1, "सारथी", 4, "text", "s=2:w=4:n=3:d=4")


def keys(s, ks):
    x = 2
    y = s.R - 2
    for k, l in ks:
        x = s.t(x, y, (k, "text", "b"), (" " + l, "text-dim")) + 4
    s.r(C - 2, y, ("work 5h ", "text-dim"), ("38%", "text"))


def agents(plain=False):
    s = T(41, plain)
    frame(s)
    x = 18
    for i, (n, l) in enumerate((("1", "agents"), ("2", "history"), ("3", "machines"), ("4", "accounts"), ("5", "stats"))):
        i == 0 and s.t(x - 2, 1, ("▸", "place", "b"))
        x = s.t(x, 1, (n + " ", "text-dim"), (l, "text" if i == 0 else "text-soft", "b" if i == 0 else "")) + 5
    V = 64
    [s.t(V, y, ("│", "rule")) for y in range(4, 38)]
    y = 5
    for key, st, w in (("needs", "input", 3), ("working", "run", 5), ("ready", "ready", 5)):
        xs = [q for q in SESS if q[0] == st]
        k = dict(input="needs", run="run", ready="ready")[st]
        s.head(2, 5, 62, y, key, str(len(xs)), k, w)
        y += 3 if not plain else 2
        for q in xs:
            t_, m, a, rp = q[1], q[5], short(q[6]), q[3]
            sel = t_.startswith("Fix")
            if sel:
                s.fill(2, y, 62, y + 2, "surface")
                [s.t(1, y + j, ("▐", "place")) for j in (0, 1)]
            mk = MARK[k]
            s.t(3, y, (mk[0], mk[1], "b"))
            s.t(5, y, (t_, "text", "b"))
            s.r(55, y, (m + " ", "text-soft"), (a.rjust(3), "text-dim"))
            s.r(55, y + 1, (rp, "text-dim"))
            s.t(5, y + 1, (SAY[t_], "attention" if k == "needs" else "text-soft"))
            s.seal(57, y, m)
            y += 3
        y += 1 if not plain else 2
    x = V + 3
    e = 98
    s.t(x, 5, ("Fix the word count test", "text", "b"))
    s.t(x, 6, ("laptop, tally:main", "text-dim"))
    y = 9
    for l in textwrap.wrap(REPLY, e - x):
        s.t(x, y, (l, "text-soft"))
        y += 1
    y += 1
    s.head(x - 1, x, e, y, "question", "2m", "needs", 3)
    y += 3 if not plain else 2
    for l in textwrap.wrap(Q, e - x):
        s.t(x, y, (l, "text", "b"))
        y += 1
    y += 1
    for i, (a, d) in enumerate(ANS):
        s.t(x, y, (str(i + 1), "attention", "b"), ("  " + a, "text", "b"))
        y += 1
        Z = textwrap.wrap(d, e - x - 3)
        [s.t(x + 3, y + j, (l, "text-dim")) for j, l in enumerate(Z)]
        y += len(Z) + 1
    s.t(x, y, ("3", "attention", "b"), ("  or your own answer", "text-soft"))
    keys(s, (("↑↓", "move"), ("⏎", "open"), ("a", "answer"), ("d", "decline"), ("n", "new"), ("?", "keys")))
    return s


def session(plain=False):
    s = T(41, plain)
    frame(s)
    s.t(18, 1, ("Fix the word count test", "text", "b"))
    s.t(18, 2, ("laptop, tally:main", "text-dim"))
    s.r(98, 1, ("» ", "text-soft"), ("accept edits", "text-soft"))
    s.r(98, 2, ("◈ ", "text-soft"), ("opus-5.6 ", "text-soft"), ("▁▂▃▅", "text-soft"), ("▇", "rule-strong"))
    y = 6
    W_ = 76
    s.t(3, y, ("❯", "text", "b"))
    for l in textwrap.wrap(PROMPT, W_):
        s.t(5, y, (l, "text"))
        y += 1
    y += 2
    s.t(5, y, ("tally.py", "text-soft"))
    s.r(98, y, ("+2 ", "run-bright"), ("−1", "bad"))
    y += 1
    for k, l in ((CODE[0]), (CODE[1]), ("+", 'words = re.findall(r"\\w+", text.lower())')):
        s.fill(2, y, 98, y + 1, "run-wash" if k == "+" else "bad-wash")
        s.t(3, y, (k.replace("-", "−"), "run-bright" if k == "+" else "bad"))
        s.t(5, y, (l, "run-bright" if k == "+" else "bad"))
        y += 1
    y += 2
    for l in textwrap.wrap(REPLY, W_):
        s.t(5, y, (l, "text"))
        y += 1
    y += 2
    s.head(2, 5, 98, y, "question", "2m", "needs", 3, box=y + 14)
    y += 3 if not plain else 2
    s.t(5, y, (Q, "text", "b"))
    y += 2
    for i, (a, d) in enumerate(ANS):
        if i == 0:
            s.fill(4, y, 96, y + 2, "surface")
            [s.t(3, y + j, ("▐", "place")) for j in (0, 1)]
        s.t(5, y, (str(i + 1), "attention", "b"), ("  " + a, "text", "b"))
        s.t(8, y + 1, (d, "text-dim"))
        y += 3
    s.t(5, y, ("3", "attention", "b"), ("  ", "text"), ("█", "place"), (" or your own answer", "text-dim"))
    keys(s, (("↑↓", "choose"), ("⏎", "answer"), ("esc", "later"), ("i", "interrupt"), ("?", "keys")))
    return s
