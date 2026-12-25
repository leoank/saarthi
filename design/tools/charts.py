"""Charts, the beaded dial and the monastery, as in round 5."""

import random

import art
from shapes import f


def series(name, k, end, n=60, rough=9, lo=3, hi=99):
    g = random.Random(f"{name}{k}")
    v = end
    o = [end]
    for _ in range(n - 1):
        v = min(hi, max(lo, v + g.gauss((38 - v) * 0.04 if rough > 3 else -0.02, rough)))
        o.append(v)
    return o[::-1]


def line_chart(p, w, h, v, x, y, c="run", dot="run-dot", top=100):
    """A line, dots on the braille pitch under it, a hairline for nought."""
    n = len(v)
    X = lambda i: i * w / (n - 1)
    Y = lambda q: h - 1 - q / top * (h - 3)
    D = []
    if h < 24:
        dot = None
    for i in range(int(w / 8.4) if dot else 0):
        a = (i + 0.5) * w / int(w / 8.4)
        q = v[min(n - 1, int(a / w * (n - 1) + 0.5))]
        yy = h - 4
        while yy > Y(q) + 3:
            D.append((a, yy))
            yy -= 5
    return art.svg(
        w,
        h,
        (art.dots(D, 0.7, p[dot]) if D else "")
        + f'<polyline points="{" ".join(f"{f(X(i))},{f(Y(q))}" for i, q in enumerate(v))}" fill="none" stroke="{p[c]}" stroke-width="1.5" stroke-linejoin="round"/><path d="M0 {h - 0.5}H{f(w)}" stroke="{p["rule-strong"]}"/>',
        x,
        y,
        k="chart",
    )


def vihara(p, w, m=9):
    """A monastery's plan: cells about a court, each with its door on the walk, a shrine opposite the gate, a well."""
    n = 11
    c = w / n
    H = c * m
    t = 3.0
    random.Random(5)
    o = f'<path fill="{p["plan"]}" fill-rule="evenodd" d="M0 0H{f(w)}V{f(H)}H0ZM{f(c + t)} {f(c + t)}V{f(H - c - t)}H{f(w - c - t)}V{f(c + t)}Z"/>'
    cells = (
        [(i, 0, "s") for i in range(1, n - 1) if i != 5]
        + [(i, m - 1, "n") for i in range(1, n - 1) if i != 5]
        + [(0, j, "e") for j in range(1, m - 1)]
        + [(n - 1, j, "w") for j in range(1, m - 1)]
    )
    bg = p["ground"]
    for i, j, sd in cells:
        x, y = i * c + t / 2, j * c + t / 2
        q = c - t
        d = q * 0.34
        mx, my = x + q / 2, y + q / 2
        e = t + 3
        o += (
            f'<rect x="{f(x)}" y="{f(y)}" width="{f(q)}" height="{f(q)}" fill="{bg}"/>'
            + {
                "s": f'<rect x="{f(mx - d / 2)}" y="{f(y + q - 1)}" width="{f(d)}" height="{f(e + 1)}" fill="{bg}"/>',
                "n": f'<rect x="{f(mx - d / 2)}" y="{f(y - e)}" width="{f(d)}" height="{f(e + 1)}" fill="{bg}"/>',
                "e": f'<rect x="{f(x + q - 1)}" y="{f(my - d / 2)}" width="{f(e + 1)}" height="{f(d)}" fill="{bg}"/>',
                "w": f'<rect x="{f(x - e)}" y="{f(my - d / 2)}" width="{f(e + 1)}" height="{f(d)}" fill="{bg}"/>',
            }[sd]
            + art.dots([(x + q * (a + 1) / 6, y + q * (b + 1) / 6) for a in range(5) for b in range(5) if a + b < 4], 0.7, p["plan-dot"])
        )
    x = 5 * c
    o += (
        f'<rect x="{f(x)}" y="{f(H - c - t)}" width="{f(c)}" height="{f(c + t + 1)}" fill="{bg}"/>'
        + "".join(
            f'<path d="M{f(x + 3 - i * 3)} {f(H + 4 + i * 4)}H{f(x + c - 3 + i * 3)}" stroke="{p["rule-strong"]}" stroke-width="1.5"/>'
            for i in range(4)
        )
        + f'<rect x="{f(x - c * 0.35)}" y="0" width="{f(c * 1.7)}" height="{f(c * 1.25)}" fill="{p["plan"]}"/><rect x="{f(x + t / 2)}" y="{f(t * 1.2)}" width="{f(c - t)}" height="{f(c - t)}" fill="{bg}"/><rect x="{f(x + c * 0.32)}" y="{f(c - t)}" width="{f(c * 0.36)}" height="{f(c * 0.5)}" fill="{bg}"/>'
    )
    a = c * 1.55
    o += (
        f'<rect x="{f(a)}" y="{f(a)}" width="{f(w - 2 * a)}" height="{f(H - 2 * a)}" fill="none" stroke="{p["plan-dot"]}"/>'
        + art.dots(
            [(a + (w - 2 * a) * i / 10, yy) for i in range(11) for yy in (a, H - a)]
            + [(xx, a + (H - 2 * a) * i / 8) for i in range(1, 8) for xx in (a, w - a)],
            1.5,
            p["rule-strong"],
        )
        + f'<circle cx="{f(w - a - c)}" cy="{f(H - a - c)}" r="{f(c * 0.3)}" fill="none" stroke="{p["rule-strong"]}"/>'
    )
    return o, H + 17
