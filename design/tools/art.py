"""Everything that is drawn: marks, the leaf and its bands, halftone, contour bands, the arch, the Hindi words as outlines. All from numbers; nothing traced."""

import functools
import html
import math

import shapes

f = shapes.f
_n = [0]


def uid(p="u"):
    _n[0] += 1
    return f"{p}{_n[0]}"


def svg(w, h, body, x=None, y=None, vb=None, style="", cls="", label=None, k=""):
    pos = f"position:absolute;left:{x:g}px;top:{y:g}px;" if x is not None else "display:block;"
    a = f'role="img" aria-label="{html.escape(label)}"' if label else 'aria-hidden="true"'
    return (
        "<svg"
        + (f' data-k="{k}"' if k else "")
        + f' class="{cls}" {a} width="{w:g}" height="{h:g}" viewBox="{vb or f"0 0 {w:g} {h:g}"}" style="{pos}overflow:visible;{style}">{body}</svg>'
    )


# ---- the pipal leaf: 1 high from the stem's notch to the drip tip, .92 wide
LEAF = "M0 0C.10 .05 .38 .08 .39 .32C.40 .58 .12 .66 0 1C-.12 .66 -.40 .58 -.39 .32C-.38 .08 -.10 .05 0 0Z"
VEIN = "M0 .05L0 .84M0 .30L.19 .13M0 .30L-.19 .13M0 .47L.27 .28M0 .47L-.27 .28M0 .63L.20 .47M0 .63L-.20 .47"
RIB = "M0 .02L0 .72"


def leaf(cx, cy, h, fill, vein=None, edge=None, rot=0, veins=False, vw=0.055, ew=0.07):
    """`cy` is the leaf's middle. An outline is a cousin of the fill, never black."""
    o = f'<path d="{LEAF}" fill="{fill}"' + (f' stroke="{edge}" stroke-width="{ew}"' if edge else "") + "/>"
    if vein:
        o += f'<path d="{VEIN if veins else RIB}" stroke="{vein}" stroke-width="{vw}" fill="none" stroke-linecap="round"/>'
    return f'<g transform="translate({f(cx)} {f(cy)}) rotate({rot}) scale({f(h)}) translate(0 -.5)">{o}</g>'


def leaf_open(cx, cy, h, edge, rot=0, ew=0.09):
    return f'<g transform="translate({f(cx)} {f(cy)}) rotate({rot}) scale({f(h)}) translate(0 -.5)"><path d="{LEAF}" fill="none" stroke="{edge}" stroke-width="{ew}"/></g>'


def dots(ps, r, fill):
    return (
        f'<path fill="{fill}" d="'
        + "".join(f"M{f(x - r)} {f(y)}a{f(r)} {f(r)} 0 1 0 {f(2 * r)} 0a{f(r)} {f(r)} 0 1 0 {f(-2 * r)} 0" for x, y in ps)
        + '"/>'
    )


def diamond(x, y, w, h, fill):
    return f'<path fill="{fill}" d="M{f(x)} {f(y - h)}L{f(x + w)} {f(y)}L{f(x)} {f(y + h)}L{f(x - w)} {f(y)}Z"/>'


def mark(k, cx, cy, p, g=None, s=15):
    """A state's sign. Told by form: a full leaf waits for you, a wheel turns, an open leaf is done, a cross has failed."""
    if k == "needs":
        return leaf(cx, cy, s + 0.5, p["attention"], p["attention-vein"], p["attention-edge"], rot=-90, veins=True, vw=0.05, ew=0.06)
    if k == "here":
        return leaf(cx, cy, s + 0.5, p["place"], p["place-vein"], p["place-edge"], rot=-90, veins=True, vw=0.05, ew=0.06)
    if k == "ready":
        return leaf_open(cx, cy, s, p["text-soft"], rot=-90, ew=0.08)
    if k == "run":
        return f'<g transform="translate({f(cx)} {f(cy)}) scale({f((s + 1) / 100)})"><g class="spin" fill="{p["run-bright"]}">{wheel_body(16)}</g></g>'
    if k == "fail":
        return f'<path d="M{f(cx - 4.6)} {f(cy - 4.6)}L{f(cx + 4.6)} {f(cy + 4.6)}M{f(cx + 4.6)} {f(cy - 4.6)}L{f(cx - 4.6)} {f(cy + 4.6)}" stroke="{p["bad"]}" stroke-width="2.4" fill="none"/>'


@functools.lru_cache(None)
def wheel_body(c):
    p = shapes.wheel(c, True)
    d = shapes.geom_d
    B = d(p["broad"][0])
    o = f'<path fill-rule="evenodd" d="{d(p["rim"].simplify(0.012))}"/><path fill-rule="evenodd" d="{d(p["hub"])}"/>'
    rep = lambda q: "".join(f'<path fill-rule="evenodd" d="{q}"' + (f' transform="rotate({45 * k})"' if k else "") + "/>" for k in range(8))
    return o + rep(B) + (rep(d(p["thin"][0].simplify(0.01))) if p["thin"] else "")


@functools.lru_cache(None)
def spokes_body(c):
    """The wheel without its rim, for a rim that is a dial."""
    p = shapes.wheel(c, True)
    d = shapes.geom_d
    rep = lambda q: "".join(f'<path fill-rule="evenodd" d="{q}"' + (f' transform="rotate({45 * k})"' if k else "") + "/>" for k in range(8))
    return (
        f'<path fill-rule="evenodd" d="{d(p["hub"])}"/>'
        + rep(d(p["broad"][0]))
        + (rep(d(p["thin"][0].simplify(0.01))) if p["thin"] else "")
    )


def arc(r, a0, a1):
    g = lambda a: (r * math.sin(a), -r * math.cos(a))
    (x0, y0), (x1, y1) = g(a0), g(a1)
    return f"M{f(x0)} {f(y0)}A{r} {r} 0 {int(a1 - a0 > math.pi)} 1 {f(x1)} {f(y1)}"


def dial(size, frac, p, x=None, y=None):
    """The wheel whose rim fills clockwise from the top."""
    rim = f'<circle r="47" fill="none" stroke="{p["run-dot"]}" stroke-width="6"/>'
    rim += f'<path d="{arc(47, 0, 2 * math.pi * frac)}" fill="none" stroke="{p["text"]}" stroke-width="6"/>'
    return svg(size, size, f'<g fill="{p["text"]}">{spokes_body(48)}</g>{rim}', x, y, vb="-50 -50 100 100")


@functools.lru_cache(None)
def deva(text, wght=600, wdth=100):
    """A Hindi word's outline in ems, and where its headline lies: (polygon, advance, top of the headline, its thickness, left, right)."""
    import os
    import pickle

    from chrome import OUT

    k = f"{OUT}/deva-{'-'.join(f'{ord(c):x}' for c in text)}-{wght}-{wdth}.pkl"  # cutting the variable font takes a second or two
    if os.path.exists(k):
        return pickle.load(open(k, "rb"))
    g, a = shapes.outline(text, wght=wght, wdth=wdth)
    b = g.bounds
    # the headline's thickness, felt with thin upright probes: the commonest first run below its top
    import collections

    from shapely.geometry import LineString

    runs = collections.Counter()
    for i in range(60):
        x = b[0] + (b[2] - b[0]) * (i + 0.5) / 60
        s = g.intersection(LineString([(x, -1.2), (x, 0.6)]))
        for q in s.geoms if hasattr(s, "geoms") else [s]:
            if q.is_empty:
                continue
            y0, y1 = q.bounds[1], q.bounds[3]
            if abs(y0 + 0.638) < 0.03:
                runs[(round(y0, 3), round(y1 - y0, 3))] += 1
    (top, th), _ = runs.most_common(1)[0]
    z = (g, a, top, th, b[0], b[2])
    pickle.dump(z, open(k, "wb"))
    return z


def word(text, size, fill, x, line, wght=600, wdth=100, label=None, extra=""):
    """The word hung so that its headline's top is at y=`line`. Returns (svg, right edge, thickness)."""
    g, a, top, th, l, r = deva(text, wght, wdth)
    d = shapes.geom_d(g.simplify(0.0008), size, -l * size, -top * size)
    return (
        svg((r - l) * size, size, f'<path fill-rule="evenodd" d="{d}" fill="{fill}"/>{extra}', x, line, label=label),
        x + (r - l) * size,
        th * size,
    )


BW = shapes.brick_word()


def brick(h, fill, x=None, y=None):
    x0, y0, x1, y1 = BW.bounds
    k = h / (y1 - y0)
    return svg(
        (x1 - x0) * k, h, f'<path fill="{fill}" fill-rule="evenodd" d="{shapes.geom_d(BW, k, -x0 * k, -y0 * k)}"/>', x, y, label="saarthi"
    )


# ---- halftone: tone made of dots on the braille pitch, two to a cell across and four down, so that a terminal can say the same
def halftone(w, h, tone, fill, cw=8.4, lh=20, x=None, y=None, rmax=0.62, sx=2, sy=4, style=""):
    dx, dy = cw / sx, lh / sy
    ps = {}
    for j in range(int(h / dy)):
        for i in range(int(w / dx)):
            t = tone((i + 0.5) * dx / w, (j + 0.5) * dy / h)
            if t > 0.03:
                r = round(min(dx, dy) * rmax * math.sqrt(min(t, 1)), 1)
                ps.setdefault(r, []).append((i * dx + dx / 2, j * dy + dy / 2))
    return svg(w, h, "".join(dots(q, r, fill) for r, q in ps.items() if r > 0), x, y, style=style)


# ---- the cusped arch, as a lamp's niche at the end of a row: a short step in, two lobes, an ogee to the point
def cusped(h=56, d=36):
    """From the top corner to the foot, x to the left of 0. Drawn for 56 by 36 and stretched from there."""
    kx, ky = d / 36, h / 56
    T = [
        ((-1, 3.2), (-3, 5), (-6.5, 5)),
        ((-9, -0.5), (-19, -0.5), (-21.5, 8.5)),
        ((-28, 6.5), (-33.5, 12.5), (-31.5, 20.5)),
        ((-30.6, 24), (-32.5, 26.8), (-36, 28)),
    ]
    P = [(0, 0)] + [q[2] for q in T]
    g = lambda x, y: f"{f(x * kx)} {f(y * ky)}"
    o = "M0 0" + "".join("C" + " ".join(g(*z) for z in q) for q in T)
    for i in range(len(T) - 1, -1, -1):
        c1, c2, e = T[i]
        o += "C" + " ".join(g(x, 56 - y) for x, y in (c2, c1, P[i]))
    return o
