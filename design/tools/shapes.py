"""The drawn shapes: the wheel after Konark's photographs, the brick-cut wordmark, the letters to be painted. Plain polygons and circles, in units of a radius of 50."""

import math
import os

import numpy as np
from shapely.affinity import rotate, scale, translate
from shapely.geometry import LineString, Point, Polygon, box
from shapely.ops import unary_union

HERE = os.path.dirname(os.path.abspath(__file__))
FONTS = os.path.join(HERE, "fonts")
f = lambda x: ("%.2f" % x).rstrip("0").rstrip(".") if abs(x) >= 0.005 else "0"


def bez(p0, c1, c2, p1, n=14):
    return [
        tuple((1 - t) ** 3 * p0[i] + 3 * t * (1 - t) ** 2 * c1[i] + 3 * t * t * (1 - t) * c2[i] + t**3 * p1[i] for i in (0, 1))
        for t in [k / n for k in range(n + 1)]
    ]


# ---- the wheel. A spoke's outline is a run of curves; each number is (distance from the centre, half its width).
def curve(sp):
    """The right side of a broad spoke, from the hub to the rim: narrow, a convex swell to a cusp a third of the way out, a long concave sweep to a slim neck, a flare."""
    h, a, c, n, r, wh, wc, wn, wr = [sp[k] for k in ("hub", "belly", "cusp", "neck", "rim", "wh", "wc", "wn", "wr")]
    return (
        bez((h, wh), (h + (c - h) * 0.35, wh * 0.95), (c - (c - h) * 0.42, wc * 0.86), (c, wc))
        + bez((c, wc), (c + (n - c) * 0.16, wc * 0.52), (c + (n - c) * 0.50, wn * 1.04), (n, wn))[1:]
        + bez((n, wn), (n + (r - n) * 0.55, wn), (r - (r - n) * 0.12, wr * 0.62), (r, wr))[1:]
    )


def spoke(sp):
    R = curve(sp)
    return Polygon([(w, -d) for d, w in R] + [(-w, -d) for d, w in reversed(R)]).buffer(0)


def circ(r, x=0, y=0, q=32):
    return Point(x, y).buffer(r, quad_segs=q)


def ring(r1, r0, q=48):
    return circ(r1, q=q).difference(circ(r0, q=q))


def around(g, n, off=0.0):
    return [rotate(g, off + 360 * k / n, origin=(0, 0)) for k in range(n)]


CUT = {  # each smaller drawing leaves a whole element out: beads, then the scrolls, then the medallions, then the thin spokes
    16: dict(rim=(50, 41.5), hub=(12.5, 0), sp=dict(hub=10, belly=0, cusp=21, neck=33, rim=43, wh=3.2, wc=6.2, wn=3.4, wr=7)),
    24: dict(rim=(50, 42.2), hub=(13, 4.6), sp=dict(hub=11, belly=0, cusp=22, neck=34, rim=43.5, wh=2.6, wc=6.6, wn=2.6, wr=6.6)),
    48: dict(
        rim=(50, 43.4),
        hub=(12.8, 4.4),
        sp=dict(hub=11.5, belly=0, cusp=22, neck=34, rim=44.5, wh=2.2, wc=6.6, wn=2.2, wr=6.4),
        thin=(12, 44, 0.95, 0.75),
    ),
    192: dict(
        lines=[(50, 48.7), (41.6, 40.6)],
        hub=(12.6, 0),
        sp=dict(hub=12, belly=0, cusp=21.6, neck=33.5, rim=41.2, wh=2.1, wc=6.7, wn=2.0, wr=5.6),
        beads=(11, 1.35),
        med=True,
        rimbeads=(47.2, 0.62, 96),
        curls=48,
    ),
    600: dict(
        lines=[(50, 49.4), (41.2, 40.6)],
        hub=(12.6, 0),
        sp=dict(hub=12, belly=0, cusp=21.6, neck=33.5, rim=41, wh=2.1, wc=6.7, wn=2.0, wr=5.6),
        beads=(15, 1.12),
        med=True,
        rimbeads=(48.35, 0.265, 480),
        inner=(42.15, 0.235, 480),
        curls=48,
        fine=True,
    ),
}


def cut(px):
    return 16 if px < 20 else 24 if px < 36 else 48 if px < 110 else 192 if px < 420 else 600


def wheel(c, parts=False):
    q = CUT[c]
    bro = []
    thin = []
    rim = []
    hub = []
    sp = spoke(q["sp"]).intersection(circ(q["sp"]["rim"] + 0.15))
    if q.get("med"):
        cx = q["sp"]["cusp"]
        sp = sp.difference(translate(ring(4.5, 3.75, 24), 0, -cx))
        ro = unary_union(
            [translate(circ(0.62, q=8), 1.75 * math.sin(k * math.pi / 3), -cx - 1.75 * math.cos(k * math.pi / 3)) for k in range(6)]
            + [circ(0.75, 0, -cx, 8)]
        )
        sp = sp.difference(ro)
        vein = unary_union([LineString([(0, -14.2), (0, -16.4)]).buffer(0.32), LineString([(0, -26.9), (0, -33), (0, -38)]).buffer(0.36)])
        sp = sp.difference(vein)
    bro = around(sp, 8)
    if "thin" in q:
        a, b, w0, w1 = q["thin"]
        t = Polygon([(-w0, -a), (w0, -a), (w1, -b), (-w1, -b)])
        thin = around(t, 8, 22.5)
    if "beads" in q:
        n, r = q["beads"]
        a, b = 13.2, q["lines"][1][1]
        ds = np.linspace(a + 0.6, b - 0.4, n)
        t = unary_union(
            [scale(circ(r * (1.18 - 0.36 * k / (n - 1)), 0, -d, 10), 1.25, 0.86) for k, d in enumerate(ds)]
            + [Polygon([(-0.34, -a), (0.34, -a), (0.3, -b), (-0.3, -b)])]
        )
        thin = around(t, 8, 22.5)
    if "rim" in q:
        rim = [ring(*q["rim"])]
    for l in q.get("lines", []):
        rim.append(ring(*l))
    for k in ("rimbeads", "inner"):
        if k in q:
            r, z, n = q[k]
            b = circ(z, 0, -r, 6 if n > 200 else 10)
            rim += around(b, n)
    if "curls" in q:  # the rim's band: a stem that waves from side to side, a scroll rolled up in each bend
        n = q["curls"]
        fine = q.get("fine")
        R0, R1 = (42.75, 47.6) if fine else (42.0, 46.2)
        m = (R0 + R1) / 2
        z = (R1 - R0) / 2
        w = 0.27 if fine else 0.42
        W = []
        for k in range(n):
            s_ = 1 if k % 2 else -1
            t = [(i / 30) for i in range(31)]
            P = [
                (
                    (1 - 0.74 * u) * math.cos(s_ * (-math.pi / 2 + u * 3.3 * math.pi)),
                    (1 - 0.74 * u) * math.sin(s_ * (-math.pi / 2 + u * 3.3 * math.pi)),
                )
                for u in t
            ]
            g = scale(LineString(P), z * 0.80, z * 0.80, origin=(0, 0)).buffer(w) if fine else ring(z * 0.72, z * 0.72 - 0.75, 12)
            rim.append(rotate(translate(g, 0, -m + s_ * z * 0.12), 360 * (k + 0.5) / n, origin=(0, 0)))
        for i in range(n * 12 + 1):
            u = i / 12
            a = 2 * math.pi * u / n
            r = m - z * 0.98 * math.sin(math.pi * u)
            W.append((r * math.sin(a), -r * math.cos(a)))
        if fine:
            rim.append(LineString(W).buffer(w * 0.8))
    r, h = q["hub"]
    if h:
        hub = [ring(r, h)]
    elif "lines" in q:
        hub = [
            ring(12.6, 11.8),
            ring(11.1, 6.6).difference(unary_union(around(circ(0.62, 0, -8.85, 8), 16))),
            circ(5.2).difference(ring(3.6, 3.0)),
        ]
    else:
        hub = [circ(r)]
    P = dict(rim=unary_union(rim), broad=bro, thin=thin, hub=unary_union(hub))
    if parts:
        return P
    return unary_union([P["rim"], P["hub"], *bro, *thin])


def geom_d(g, k=1, dx=0, dy=0):
    o = ""
    for p in g.geoms if hasattr(g, "geoms") else [g]:
        if p.geom_type != "Polygon":
            continue
        for r in [p.exterior, *p.interiors]:
            o += "M" + "L".join(f"{f(x * k + dx)} {f(y * k + dy)}" for x, y in list(r.coords)[:-1]) + "Z"
    return o


# ---- the wordmark, as in round 2
def R(x0, y0, x1, y1):
    return box(x0, y0, x1, y1)


def brick_word(m=1.35):
    T = 3.4
    H = 20
    W = 4.2
    P = []
    x = 0

    def ra(x):
        a = W
        b = a + m + W - 0.2
        return [
            R(x, T + m, x + a, H),
            R(x + a + m, 0, x + b, 10.4),
            R(x, 8, x + b, 10.4),
            R(x, H - 3.2, x + b, H),
            R(x + a + m, H - 6.2, x + b, H),
        ], b

    s, b = ra(x)
    P += s
    P += [R(x, 8, x + b + m + W, 10.4), R(x + b + m, 0, x + b + m + W, H)]
    e = x + b + m + W
    a0 = e + m
    P.append(R(a0, 0, a0 + W, H))
    e = a0 + W
    r0 = e + m
    s, b = ra(r0)
    P += s
    e = r0 + b
    P.append(R(-1.6, 0, e + 0.6, T))
    t = e + m + 0.6
    w = W + m + W - 0.2
    P += [
        R(t, 0, t + W - 1.2, 5.2),
        R(t, 0, t + w, T),
        R(t + w - W, 0, t + w, 9.8),
        R(t, 6.6, t + w, 9.8),
        R(t, 6.6, t + W, 17.4),
        R(t, 14.2, t + w + m + W, 17.4),
        R(t + w + m, 0, t + w + m + W, H),
    ]
    st = t + w + m
    i0 = st + W + m
    P.append(R(i0, -6.4, i0 + W, H))
    P.append(R(st - 0.2, 0, i0 + W + 1.6, T))
    P += [R(st - 1.2, -6.4, i0 + W, -3.2), R(st - 1.2, -6.4, st + W - 1.6, -1.2)]
    return unary_union(P)


def outline(text, **axes):
    """Text in Anek Devanagari as polygons, in ems, the baseline at 0 and y down."""
    import io

    import uharfbuzz as hb
    from fontTools.pens.recordingPen import DecomposingRecordingPen
    from fontTools.ttLib import TTFont
    from fontTools.varLib.instancer import instantiateVariableFont as inst

    t = inst(TTFont(os.path.join(FONTS, "AnekDevanagari.woff2")), axes)
    t.flavor = None
    b = io.BytesIO()
    t.save(b)
    data = b.getvalue()
    t = TTFont(io.BytesIO(data))
    hf = hb.Font(hb.Face(hb.Blob(data)))
    u = t["head"].unitsPerEm
    buf = hb.Buffer()
    buf.add_str(text)
    buf.guess_segment_properties()
    hb.shape(hf, buf)
    gs = t.getGlyphSet()
    order = t.getGlyphOrder()
    X = 0
    polys = []
    for i, p in zip(buf.glyph_infos, buf.glyph_positions):
        pen = DecomposingRecordingPen(gs)
        gs[order[i.codepoint]].draw(pen)
        rings = []
        cur = []
        for op, a in pen.value:
            if op == "moveTo":
                cur = [a[0]]
            elif op == "lineTo":
                cur.append(a[0])
            elif op == "qCurveTo":
                pts = [cur[-1], *a]
                p0 = pts[0]
                for j in range(1, len(pts) - 1):
                    c = pts[j]
                    e = pts[j + 1] if j == len(pts) - 2 else ((pts[j][0] + pts[j + 1][0]) / 2, (pts[j][1] + pts[j + 1][1]) / 2)
                    for n in range(1, 9):
                        s = n / 8
                        cur.append(
                            (
                                (1 - s) ** 2 * p0[0] + 2 * s * (1 - s) * c[0] + s * s * e[0],
                                (1 - s) ** 2 * p0[1] + 2 * s * (1 - s) * c[1] + s * s * e[1],
                            )
                        )
                    p0 = e
            elif op == "curveTo":
                cur += bez(cur[-1], *a, n=10)[1:]
            elif op in ("closePath", "endPath"):
                rings.append(cur)
        rs = [Polygon([((x + X + p.x_offset) / u, -(y + p.y_offset) / u) for x, y in r]).buffer(0) for r in rings if len(r) > 2]
        sg = lambda r: sum(r[k - 1][0] * r[k][1] - r[k][0] * r[k - 1][1] for k in range(len(r)))
        big = max(rings, key=lambda r: abs(sg(r)), default=None)
        if big is not None:
            s0 = sg(big) > 0
            add = [q for q, r in zip(rs, [r for r in rings if len(r) > 2]) if (sg(r) > 0) == s0]
            cut_ = [q for q, r in zip(rs, [r for r in rings if len(r) > 2]) if (sg(r) > 0) != s0]
            polys.append(unary_union(add).difference(unary_union(cut_)) if cut_ else unary_union(add))
        X += p.x_advance
    return unary_union(polys), X / u
