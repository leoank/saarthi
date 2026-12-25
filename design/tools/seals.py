"""Eight seals, one to a machine, each an animal (badges.py has what stands on the others). Each figure is drawn here from points: a flat shape, one thin outline that is a lighter cousin of its fill, a second
tone of halftone and fine lines, and three invented strokes over it. Under 28 px the strokes and the fine tone go and the figure takes the tile."""

import hashlib
import math

from art import f, svg, uid


def smooth(pts, closed=True, k=0.17):
    """A curve through the points; a point marked with 1 is a corner."""
    n = len(pts)
    P = [(q[0], q[1]) for q in pts]
    c = [len(q) > 2 for q in pts]
    o = f"M{f(P[0][0])} {f(P[0][1])}"
    for i in range(n if closed else n - 1):
        a, b = P[i], P[(i + 1) % n]
        p, q = P[i - 1], P[(i + 2) % n]
        if not closed and i == 0:
            p = a
        if not closed and i == n - 2:
            q = b
        c1 = a if c[i] else (a[0] + (b[0] - p[0]) * k, a[1] + (b[1] - p[1]) * k)
        c2 = b if c[(i + 1) % n] else (b[0] - (q[0] - a[0]) * k, b[1] - (q[1] - a[1]) * k)
        o += f"C{f(c1[0])} {f(c1[1])} {f(c2[0])} {f(c2[1])} {f(b[0])} {f(b[1])}"
    return o + ("Z" if closed else "")


# each: back = shapes behind in the darker tone, body = the figure, cut = lines in the ground's tone, line = strokes in the outline's tone, eye, tone = where the halftone lies, box
FIG = {
    "bull": dict(
        box=(3, -5, 96, 73),
        back=[
            [(36, 44), (38, 56), (36, 68, 1), (30, 68, 1), (29, 56), (28, 44)],
            [(80, 40), (77, 54), (77, 68, 1), (71, 68, 1), (70, 54), (68, 42)],
        ],
        body=[
            (6, 33),
            (9, 26),
            (15, 19),
            (22, 17),
            (29, 20),
            (33, 10),
            (40, 4),
            (47, 9),
            (51, 17),
            (68, 18),
            (84, 17),
            (91, 24),
            (91, 38),
            (89, 50),
            (91, 68, 1),
            (84, 68, 1),
            (81, 54),
            (76, 44),
            (62, 46),
            (47, 45),
            (45, 54),
            (46, 68, 1),
            (39, 68, 1),
            (37, 54),
            (35, 50),
            (29, 53),
            (24, 46),
            (20, 39),
            (12, 40),
        ],
        cut=[([(23, 23), (28, 32), (28, 42)], 1.5), ([(31, 26), (36, 36), (35, 44)], 1.5)],
        strokes=[
            ([(17, 18), (11, 10), (11, 2), (16, -3)], 3.2),
            ([(23, 17), (25, 9), (22, 2)], 2.6),
            ([(91, 22), (97, 32), (94, 44), (96, 54)], 1.8),
        ],
        eye=(14.5, 27),
        tone=lambda x, y: (x - 20) / 70 * 0.55 + (y - 14) / 40 * 0.5,
    ),
    "elephant": dict(
        box=(3, 2, 96, 66),
        back=[
            [(58, 44), (59, 58), (59, 68, 1), (50, 68, 1), (49, 56), (47, 44)],
            [(80, 44), (76, 58), (77, 68, 1), (69, 68, 1), (68, 56), (66, 44)],
        ],
        body=[
            (5, 62, 1),
            (5, 48),
            (8, 34),
            (10, 21),
            (17, 11),
            (27, 8),
            (35, 12),
            (50, 6),
            (68, 7),
            (84, 14),
            (92, 28),
            (92, 46),
            (91, 56),
            (93, 68, 1),
            (82, 68, 1),
            (80, 54),
            (74, 47),
            (60, 49),
            (48, 48),
            (47, 58),
            (48, 68, 1),
            (37, 68, 1),
            (36, 56),
            (33, 46),
            (25, 44),
            (19, 44),
            (15, 52),
            (12, 66),
            (6, 68),
        ],
        cut=[([(29, 13), (39, 16), (43, 27), (38, 37), (31, 36), (27, 27)], 1.7)],
        strokes=[([(17, 41), (10, 46), (4, 45)], 2.8), ([(92, 22), (97, 34), (95, 46)], 1.8)],
        eye=(18.5, 24),
        tone=lambda x, y: (x - 30) / 70 * 0.6 + (y - 10) / 45 * 0.4,
    ),
    "antelope": dict(
        box=(4, -13, 88, 90),
        back=[
            [(40, 46), (33, 58), (30, 75, 1), (26, 75, 1), (28, 58), (32, 44)],
            [(78, 40), (74, 58), (70, 75, 1), (66, 75, 1), (68, 58), (70, 44)],
        ],
        body=[
            (5, 29),
            (9, 23),
            (17, 17),
            (24, 16),
            (29, 24),
            (36, 32),
            (54, 34),
            (73, 30),
            (82, 34),
            (84, 44),
            (80, 54),
            (84, 64),
            (83, 76, 1),
            (78, 76, 1),
            (77, 64),
            (71, 53),
            (58, 51),
            (45, 54),
            (43, 64),
            (43, 76, 1),
            (38, 76, 1),
            (37, 62),
            (32, 51),
            (25, 41),
            (20, 33),
            (11, 34),
        ],
        cut=[([(29, 40), (40, 45), (60, 44), (76, 41)], 1.6)],
        strokes=[
            ([(20, 16), (23, 6), (31, -1), (42, -6), (54, -7)], 2.8),
            ([(24, 17), (29, 9), (38, 4), (49, 1), (60, 2)], 2.4),
            ([(83, 35), (89, 30)], 2.4),
            ([(27, 20), (34, 19)], 2.6),
        ],
        eye=(15.5, 23.5),
        tone=lambda x, y: (y - 30) / 26 * 0.8,
    ),
    "fish": dict(
        box=(2, 8, 96, 54),
        back=[[(38, 18), (50, 8), (62, 12), (66, 26)], [(36, 50), (44, 61), (54, 60), (58, 46)]],
        body=[
            (3, 36),
            (14, 24),
            (32, 16),
            (52, 19),
            (70, 30),
            (79, 33),
            (97, 15, 1),
            (89, 35),
            (97, 57, 1),
            (79, 38),
            (70, 42),
            (52, 52),
            (32, 55),
            (14, 47),
        ],
        cut=[([(26, 20), (32, 35), (26, 51)], 1.8), ([(4, 37), (11, 38)], 1.4)],
        strokes=[],
        eye=(15, 32),
        tone=lambda x, y: max(0, (x - 34) / 40) * 0.9,
    ),
    "crane": dict(
        box=(3, 1, 92, 86),
        back=[],
        body=[
            (3, 17, 1),
            (19, 9),
            (26, 3),
            (34, 5),
            (37, 13),
            (33, 23),
            (32, 31),
            (40, 33),
            (56, 33),
            (74, 41),
            (94, 56, 1),
            (74, 58),
            (56, 62),
            (40, 60),
            (29, 51),
            (24, 38),
            (26, 25),
            (27, 16),
            (20, 14),
        ],
        cut=[([(40, 40), (56, 42), (72, 49), (86, 55)], 1.7), ([(42, 48), (56, 51), (70, 55)], 1.5)],
        strokes=[
            ([(49, 61), (46, 73), (47, 86)], 2.4),
            ([(47, 86), (40, 86)], 2.2),
            ([(57, 61), (60, 73), (58, 86)], 2.4),
            ([(58, 86), (51, 86)], 2.2),
        ],
        eye=(28.5, 9),
        tone=lambda x, y: (x - 36) / 50 * 0.9,
    ),
    "gharial": dict(
        box=(1, 4, 98, 56),
        back=[[(30, 44), (26, 54), (20, 57, 1), (31, 58, 1), (38, 46)], [(70, 44), (69, 54), (62, 58, 1), (74, 58, 1), (80, 42)]],
        body=[
            (1, 41, 1),
            (16, 37),
            (27, 34),
            (31, 28),
            (37, 27),
            (43, 31),
            (56, 27),
            (70, 28),
            (82, 30),
            (90, 24),
            (91, 13),
            (86, 6, 1),
            (96, 10),
            (99, 22),
            (95, 35),
            (84, 45),
            (68, 49),
            (48, 49),
            (32, 47),
            (16, 45),
            (1, 45, 1),
        ],
        cut=[([(3, 43), (16, 41), (30, 41)], 1.3)],
        strokes=[([(46, 27), (49, 22), (52, 25), (55, 20), (59, 24), (62, 20), (66, 25), (69, 21), (73, 26), (77, 23), (80, 28)], 1.7)],
        eye=(34.5, 32),
        tone=lambda x, y: (y - 28) / 20 * 0.9,
    ),
    "hare": dict(
        box=(4, -3, 88, 71),
        back=[[(34, 48), (30, 58), (22, 67, 1), (33, 68, 1), (42, 56)]],
        body=[
            (5, 34),
            (8, 27),
            (15, 22),
            (22, 21),
            (29, 12),
            (42, 2),
            (51, -2),
            (49, 7),
            (41, 17),
            (33, 26),
            (41, 31),
            (56, 24),
            (70, 25),
            (82, 34),
            (87, 46),
            (91, 44),
            (92, 51),
            (86, 56),
            (80, 62),
            (76, 68, 1),
            (50, 68, 1),
            (53, 63),
            (62, 61),
            (52, 55),
            (42, 56),
            (38, 62),
            (40, 68, 1),
            (28, 68, 1),
            (30, 60),
            (28, 50),
            (24, 41),
            (13, 41),
        ],
        cut=[([(80, 60), (68, 60), (60, 52), (62, 42), (70, 37)], 1.7), ([(28, 21), (38, 11), (45, 5)], 1.5)],
        strokes=[([(27, 21), (30, 11), (37, 3), (43, -1)], 2.4)],
        eye=(17.5, 28.5),
        tone=lambda x, y: (x - 34) / 60 * 0.7 + (y - 24) / 45 * 0.3,
    ),
    "rhinoceros": dict(
        box=(1, 4, 97, 64),
        back=[
            [(34, 44), (37, 56), (36, 68, 1), (28, 68, 1), (27, 56), (26, 44)],
            [(82, 44), (78, 56), (78, 68, 1), (70, 68, 1), (69, 56), (68, 44)],
        ],
        body=[
            (3, 43),
            (4, 34),
            (7, 27),
            (3, 11, 1),
            (15, 22),
            (22, 19),
            (25, 11, 1),
            (31, 17),
            (38, 12),
            (52, 9),
            (70, 9),
            (85, 14),
            (93, 25),
            (94, 40),
            (91, 52),
            (93, 68, 1),
            (83, 68, 1),
            (80, 55),
            (74, 49),
            (60, 52),
            (47, 50),
            (47, 58),
            (48, 68, 1),
            (38, 68, 1),
            (36, 56),
            (31, 50),
            (22, 48),
            (13, 49),
            (6, 48),
        ],
        cut=[([(38, 13), (35, 26), (39, 40), (47, 49)], 1.9), ([(68, 10), (66, 26), (70, 40), (78, 50)], 1.9), ([(39, 40), (52, 43), (69, 39)], 1.4)],
        strokes=[([(93, 24), (97, 33), (96, 43)], 1.9)],
        eye=(17.5, 30),
        tone=lambda x, y: (x - 24) / 70 * 0.5 + (y - 12) / 45 * 0.5,
    ),
}
# The demo machines' seals, set by hand so that all eight figures and stones are seen; any other name goes by from_name.
MINE = dict(
    heron=("crane", "slate", (0, 5, 2)),
    kestrel=("elephant", "clay", (3, 1, 6)),
    laptop=("bull", "moss", (4, 2, 5)),
    wren=("rhinoceros", "lilac", (6, 0, 3)),
    magpie=("fish", "sea", (1, 3, 4)),
    lapwing=("antelope", "sand", (5, 4, 0)),
    bulbul=("gharial", "plum", (2, 6, 1)),
    myna=("hare", "ash", (6, 5, 4)),
)
# invented strokes in a 6 by 8 cell; each mirrors itself, so none can turn like a pinwheel, and none is a letter: on a
# person's seal it would be taken for an initial (the first two were an H and a T until the hub's second round)
STROKE = [
    "M.6 .8H5.4M.6 4H5.4M.6 7.2H5.4",
    "M.8 .4H5.2L.8 7.6H5.2Z",
    "M.6 0V8M3 1.8V6.2M5.4 0V8",
    "M.5 4L3 1L5.5 4M.5 8L3 5L5.5 8",
    "M3 .3L5.6 4L3 7.7L.4 4Z",
    "M3 4.4V8M.7 2.3A2.3 2.3 0 1 0 5.3 2.3A2.3 2.3 0 1 0 .7 2.3",
    "M.6 8C.6 3 5.4 3 5.4 8M3 0V3.4",
]


def from_name(name, taken=()):
    """The seal of a machine that nobody set by hand: figure, stone and strokes from the name's SHA-256. `taken` holds the
    seals already given; while there are free ones, no two machines share a figure or a stone."""
    digest = hashlib.sha256(name.encode()).digest()

    def free(all_, at, used):
        turn = [all_[(at + i) % len(all_)] for i in range(len(all_))]
        return next((x for x in turn if x not in used), turn[0])

    figure = free(list(FIG), digest[0], [t[0] for t in taken])
    stone = free(sorted({m[1] for m in MINE.values()}), digest[1], [t[1] for t in taken])
    strokes = list(dict.fromkeys(b % len(STROKE) for b in digest[2:]))[:3]
    return figure, stone, tuple(strokes)


def figure(fg, size, tones, off=False):
    """A figure, one of FIG by its name or one like them, in its place on a tile of 64, drawn for a seal of `size`, in the four
    tones of a stone. `most` is the largest scale of one that would fill more of the tile than the animals do."""
    g, d, m, e = tones
    F = FIG[fg] if isinstance(fg, str) else fg
    big = size >= 28
    q = uid("s")
    bx, by, bw, bh = F["box"]
    ax, ay, aw, ah = (8, 20, 48, 38) if big else (4, 5, 56, 54)
    k = min(aw / bw, ah / bh, F.get("most", 9) * (1 if big else 1.2))
    tx = ax + (aw - bw * k) / 2 - bx * k
    ty = ay + ah - (by + bh) * k if big else ay + (ah - bh * k) / 2 - by * k
    ew = (1.0 if size >= 96 else 1.3 if big else 2.2) / k
    body = smooth(F["body"])
    w = '<g transform="translate(%s %s) scale(%s)">' % (f(tx), f(ty), f"{k:.4f}")
    w += "".join(
        f'<path d="{smooth(b)}" fill="{d}"' + (f' stroke="{m}" stroke-width="{f(ew * 0.7)}"' if big else "") + "/>" for b in F["back"]
    )
    w += f'<path d="{body}" fill="{m}" stroke="{e}" stroke-width="{f(ew)}" stroke-linejoin="round"/>'
    if big and not off:
        import art

        ds = {}
        st_ = 2.6 if size >= 96 else 3.6
        for j in range(-6, 40):
            for i in range(0, 44):
                X, Y = i * st_ + (st_ / 2 if j % 2 else 0), j * st_ * 0.87
                t = F["tone"](X, Y)
                if t > 0.08:
                    r = round(st_ * 0.5 * math.sqrt(min(t, 0.92)), 1)
                    ds.setdefault(r, []).append((X, Y))
        w += (
            f'<clipPath id="{q}"><path d="{body}"/></clipPath><g clip-path="url(#{q})">'
            + "".join(art.dots(v, r, d) for r, v in ds.items() if r)
            + "</g>"
        )
        w += f'<path d="{body}" fill="none" stroke="{e}" stroke-width="{f(ew)}" stroke-linejoin="round"/>'
    cw = 1 if big else 1.7
    w += "".join(
        f'<path d="{smooth(c, False)}" fill="none" stroke="{g}" stroke-width="{f(v * cw)}" stroke-linecap="round"/>'
        for c, v in (F["cut"] if size >= 40 else F["cut"][:1])
    )
    w += "".join(
        f'<path d="{smooth(c, False)}" fill="none" stroke="{e}" stroke-width="{f(v * (1 if big else 1.5))}" stroke-linecap="round"/>'
        for c, v in F["strokes"]
        if big or v > 1.7
    )
    if F["eye"] and size >= 24:
        w += f'<circle cx="{F["eye"][0]}" cy="{F["eye"][1]}" r="{f(1.7 if big else 2.6)}" fill="{g}"/>'
    return w + "</g>"


def seal(name, size, p, x=None, y=None, off=False):
    fg, st, gl = MINE.get(name) or from_name(name)
    g, d, m, e = tones = (p["ground"], p["surface"], p["leaf-1"], p["text-dim"]) if off else p["seals"][st]
    big = size >= 28
    o = (
        f'<rect x="1" y="1" width="62" height="62" rx="{2.5 if big else 4}" fill="{g}" stroke="{m}" stroke-width="{1.2 if big else 2.4}"'
        + (' stroke-dasharray="5 4"' if off else "")
        + "/>"
    )
    if size >= 64:
        o += f'<rect x="3.6" y="3.6" width="56.8" height="56.8" rx="1" fill="none" stroke="{d}" stroke-width=".7"/>'
    o += figure(fg, size, tones, off)
    if big:
        o += "".join(
            f'<path transform="translate({f(9 + i * 9.5)} 7)" d="{STROKE[k_]}" fill="none" stroke="{e}" stroke-width="{1.1 if size >= 64 else 1.5}" stroke-linecap="round" stroke-linejoin="round"/>'
            for i, k_ in enumerate(gl)
        )
    return svg(size, size, o, x, y, vb="0 0 64 64", label=f"{name}, {fg}")
