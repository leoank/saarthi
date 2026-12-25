"""Proposed, for the hub's second round: a badge for each kind of thing, told apart by its outline before its figure.

A machine is an animal on a square seal, a person a human figure in a roundel, a client the device it is, an account a
punch-marked coin, a notebook a bundle of palm leaves. All are drawn here from points and numbers, in the four tones of a
stone (--stone-ground, -shade, -figure, -edge) and, for people, in the page's own ink: nothing in a figure says who a person
is. `small` is for under 28 px: the fine tone goes, the figure takes the whole tile."""

import hashlib
import math
import re

import art
import seals
import web
from shapely.geometry import MultiPoint, Point, Polygon, box
from shapely.ops import unary_union

f = art.f
G, D, M, E = (f"var(--stone-{t})" for t in ("ground", "shade", "figure", "edge"))
INK = "var(--badge-ink)"
FACE = "var(--stone-face)"  # what a thing without a tile is made of: the shade by night, the ground by day

# ---- machines: two animals more, in the way of seals.FIG. A rhinoceros takes the jar's place in the row and a hare the boat's.
ANIMALS = {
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
}
FIGURES = ["bull", "elephant", "antelope", "fish", "crane", "gharial", "hare", "rhinoceros"]  # the order from_name goes by
BEFORE = {"boat": "hare", "jar": "rhinoceros"}

# ---- people: one body for all, in eight poses: two triangles that meet at the waist, as figures are painted on the pots of
# Navdatoli and on the rock of Bhimbetka. No hair, no dress, no tool, no trade.
# `arms` and `legs` go on from the shoulders and the hip; the second of each is the one behind when `side` is set.
POSES = {
    "waves": dict(
        head=(50, 13), neck=(50, 27), hip=(50, 58),
        arms=[[(24, 30), (18, 10)], [(74, 42), (66, 58)]], legs=[[(42, 77), (38, 97)], [(58, 77), (62, 97)]],
    ),
    "runs": dict(
        side=True, head=(65, 13), neck=(60, 26), hip=(48, 53),
        arms=[[(80, 40), (94, 30)], [(34, 32), (22, 46)]], legs=[[(70, 62), (68, 88)], [(32, 72), (6, 74)]],
    ),
    "leaps": dict(
        side=True, head=(66, 17), neck=(60, 30), hip=(48, 56),
        arms=[[(82, 32), (97, 20)], [(40, 22), (24, 8)]], legs=[[(74, 60), (95, 74)], [(26, 66), (3, 84)]],
    ),
    "rests": dict(
        side=True, head=(38, 22), neck=(35, 36), hip=(32, 78),
        arms=[[(56, 60), (72, 56)], [(14, 60), (10, 88)]], legs=[[(66, 50), (74, 90)], [(64, 80), (92, 90)]],
    ),
    "throws": dict(
        side=True, head=(50, 30), neck=(47, 43), hip=(42, 68),
        arms=[[(64, 26), (68, 7)], [(24, 48), (14, 34)]], legs=[[(62, 78), (62, 99)], [(24, 82), (8, 96)]],
        ball=(74, 3, 5.5),
    ),
    "tumbles": dict(
        head=(50, 84), neck=(50, 70), hip=(50, 40),
        arms=[[(26, 76), (30, 97)], [(74, 76), (70, 97)]], legs=[[(34, 24), (14, 10)], [(66, 24), (88, 14)]],
    ),
    "flies a kite": dict(
        side=True, head=(28, 28), neck=(30, 41), hip=(35, 67),
        arms=[[(50, 54), (58, 38)], [(38, 42), (52, 30)]], legs=[[(32, 83), (24, 99)], [(50, 80), (54, 99)]],
        kite=(82, 14, 13), string=[(57, 34), (68, 29), (82, 14)],
    ),
    "climbs": dict(
        side=True, head=(56, 22), neck=(60, 36), hip=(68, 62),
        arms=[[(46, 50), (34, 38)], [(46, 26), (34, 14)]], legs=[[(46, 64), (35, 84)], [(60, 84), (37, 99)]],
        trunk=True,
    ),
}  # fmt: skip


def tapered(joints, r):
    """A limb: circles at the joints, and what lies between them."""
    discs = [Point(*q).buffer(w, 24) for q, w in zip(joints, r)]
    return unary_union([a.union(b).convex_hull for a, b in zip(discs, discs[1:])])


def soft(shape, r=2.2):
    """Corners between limbs filled, as in a figure cut in stone."""
    return shape.buffer(r, 16).buffer(-2 * r, 16).buffer(r, 16).simplify(0.12) if r else shape


def outline(shape):
    parts = getattr(shape, "geoms", [shape])
    return "".join("M" + "L".join(f"{f(x)} {f(y)}" for x, y in ring.coords[:-1]) + "Z" for p in parts for ring in (p.exterior, *p.interiors))


def body(pose, small):
    """(behind, before): what a figure in profile has on its far side, and the rest in one piece."""
    P, k = POSES[pose], 1.42 if small else 1.0
    (nx, ny), (hx, hy) = P["neck"], P["hip"]
    n = math.hypot(hx - nx, hy - ny)
    ux, uy = (hx - nx) / n, (hy - ny) / n  # down the back
    at = lambda along, across: (nx + ux * along + uy * across, ny + uy * along - ux * across)
    broad, waist, hips = 12.5 if not P.get("side") else 10.5, 3.2 * k, 6.5
    upper = Polygon([at(0, -broad), at(0, broad), at(n * 0.72, waist), at(n * 0.72, -waist)])
    lower = Polygon([at(n * 0.6, -waist), at(n * 0.6, waist), at(n + 3, hips), at(n + 3, -hips)])
    trunk = unary_union([upper.buffer(2.2), lower.buffer(1.6)])
    near_x = max((1, -1), key=lambda s: -math.dist(at(0, s * broad), P["arms"][0][0]))
    limbs = [tapered([at(1, near_x * s * (broad - 1)), *arm], [r * k for r in (3.4, 3, 2.3)]) for s, arm in zip((1, -1), P["arms"])]
    limbs += [tapered([at(n + 1, s * hips * 0.45), *leg], [r * k for r in (4.4, 3.5, 2.5)]) for s, leg in zip((near_x, -near_x), P["legs"])]
    far = unary_union([limbs[1], limbs[3]]) if P.get("side") else Polygon()
    front = [limbs[0], limbs[2]] if P.get("side") else limbs
    head = Point(*P["head"]).buffer(9.4 if small else 8, 32)
    neck = tapered([P["neck"], P["head"]], [3 * k, 3 * k])
    near = unary_union([soft(unary_union([trunk, neck, *front]), 1), head])
    return far.difference(near), near


def person(pose, small=False):
    P = POSES[pose]
    far, near = body(pose, small)
    things = ""
    whole = unary_union([far, near])
    if "ball" in P:
        x, y, r = P["ball"]
        things += f'<circle cx="{x}" cy="{y}" r="{r * (1.3 if small else 1)}" fill="{E}"/>'
        whole = whole.union(Point(x, y).buffer(r))
    if "kite" in P:
        x, y, r = P["kite"]
        w = seals.smooth(P["string"], False)
        things += f'<path d="{w}" fill="none" stroke="{E}" stroke-width="{3 if small else 1.5}"/>' + art.diamond(x, y, r, r * 1.15, E)
        if not small:
            things += f'<path d="M{x} {y - r}V{y + r}M{x - r * 0.72} {y + 4}Q{x} {y - 9} {x + r * 0.72} {y + 4}" fill="none" stroke="{G}" stroke-width="1.3"/>'
        whole = whole.union(box(x - r, y - r, x + r, y + r))
    if "trunk" in P:
        things += f'<path d="{seals.smooth([(27, 101), (30, 80), (27, 55), (30, 30), (28, 4)], False)}" fill="none" stroke="{M}" stroke-width="{7 if small else 6}" stroke-linecap="round"/>'
        for x, y, r in ((16, 12, -60), (42, 3, 62), (14, 34, -75)):
            things += art.leaf(x, y, 17, M, None if small else G, rot=r + 180)
        whole = whole.union(box(10, 2, 30, 100))
    x0, y0, x1, y1 = whole.bounds
    # as large as the roundel holds, by the figure's own circle
    hull = MultiPoint([q for p in getattr(whole, "geoms", [whole]) for q in p.exterior.coords]).convex_hull
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    for _ in range(400):  # the middle of the smallest circle round it, near enough
        far_x, far_y = max(hull.exterior.coords, key=lambda q: math.hypot(q[0] - cx, q[1] - cy))
        cx, cy = cx + (far_x - cx) * 0.02, cy + (far_y - cy) * 0.02
    reach = max(math.hypot(x - cx, y - cy) for x, y in hull.exterior.coords)
    k = (27 if small else 23) / reach
    out = f'<g transform="translate(32 32) scale({k:.4f}) translate({f(-cx)} {f(-cy)})">{things}'
    if not far.is_empty:
        out += f'<path d="{outline(far)}" fill="{M}"/>'
    out += f'<path d="{outline(near)}" fill="{INK}"/>'
    return out + "</g>"


def roundel(pose, small=False):
    o = f'<circle cx="32" cy="32" r="{30.4 if small else 31}" fill="{G}" stroke="{M}" stroke-width="{2.4 if small else 1.2}" style="stroke-dasharray:var(--dash)"/>'
    if not small:
        ring = [(32 + 27.6 * math.cos(a * math.pi / 18), 32 + 27.6 * math.sin(a * math.pi / 18)) for a in range(36)]
        o += art.dots(ring, 0.85, D)
    return o + person(pose, small)


# ---- clients: the device by its outline; on its face a pattern of a painted pot, by the name
def pattern(name, x, y, w, h):
    """A whole number of the pattern's cells in a field of w by h."""
    cw, ch = {"scale": (8, 4), "check": (6, 6), "rings": (8, 8), "water": (12, 5), "teeth": (7, 10), "grain": (8, 12), "reed": (5, 16), "eyes": (10, 16)}[name]
    nx, ny = max(1, round(w / cw)), max(1, round(h / ch))
    cw, ch = w / nx, h / ny
    cells = [(x + i * cw, y + j * ch, i, j) for j in range(-1, ny + 1) for i in range(-1, nx + 1)]
    r = min(cw, ch)
    d = {
        "scale": lambda: "".join(f"M{f(a + (j % 2) * cw / 2)} {f(b)}a{f(cw / 2)} {f(ch)} 0 0 0 {f(cw)} 0" for a, b, i, j in cells),
        "check": lambda: "".join(f"M{f(a)} {f(b)}h{f(cw)}v{f(ch)}h{f(-cw)}Z" for a, b, i, j in cells if (i + j) % 2),
        "rings": lambda: "".join(f"M{f(a - r * 0.7)} {f(b)}a{f(r * 0.7)} {f(r * 0.7)} 0 1 0 {f(r * 1.4)} 0a{f(r * 0.7)} {f(r * 0.7)} 0 1 0 {f(-r * 1.4)} 0" for a, b, i, j in cells),
        "water": lambda: "".join(f"M{f(a)} {f(b + ch / 2)}q{f(cw / 4)} {f(-ch * 0.7)} {f(cw / 2)} 0t{f(cw / 2)} 0" for a, b, i, j in cells),
        "teeth": lambda: "".join(f"M{f(a)} {f(b + ch * 0.9)}l{f(cw / 2)} {f(-ch * 0.75)}l{f(cw / 2)} {f(ch * 0.75)}Z" for a, b, i, j in cells),
        "grain": lambda: "".join(f"M{f(a + cw / 2 + k * cw / 2)} {f(b + ch * (0.05 + k / 2))}l{f(cw / 4)} {f(ch / 5)}l{f(-cw / 4)} {f(ch / 5)}l{f(-cw / 4)} {f(-ch / 5)}Z" for a, b, i, j in cells for k in (0, 1)),
        "reed": lambda: "".join(f"M{f(a + cw / 2)} {f(b)}v{f(ch)}" + (f"M{f(a)} {f(b)}h{f(cw)}" if j else "") for a, b, i, j in cells),
        "eyes": lambda: "".join(f"M{f(a + cw / 2 + k * cw / 2 - 2.7)} {f(b + ch * (0.25 + k / 2))}a2.7 2.7 0 1 0 5.4 0a2.7 2.7 0 1 0 -5.4 0" for a, b, i, j in cells for k in (0, 1)),
    }[name]()
    if name in ("check", "teeth", "grain"):
        return f'<path d="{d}" fill="{M}"/>'
    return f'<path d="{d}" fill="none" stroke="{M}" stroke-width="{dict(rings=0.9, eyes=1.5).get(name, 1.3)}"/>'


PATTERNS = ("scale", "check", "rings", "water", "teeth", "grain", "reed", "eyes")
DEVICES = ("phone", "terminal", "web", "app")


def device(kind, painted=None, small=False):
    """`painted` fills the face; at a small size it is left out."""
    w = 3.4 if small else 1.6
    face = {
        "phone": [(17, 2, 30, 60, 6)],
        "terminal": [(2, 9, 60, 42, 2)],
        "web": [(4, 4, 56, 56, 2)],
        "app": [(5, 5, 24, 24, 2), (35, 5, 24, 24, 2), (5, 35, 24, 24, 2)],
    }[kind]
    rect = lambda q, extra: f'<rect x="{q[0]}" y="{q[1]}" width="{q[2]}" height="{q[3]}" rx="{q[4]}" {extra}/>'
    o = "".join(rect(q, f'fill="{FACE}"') for q in face)
    if kind == "app":
        o += f'<path d="M47 31.5L62.5 47L47 62.5L31.5 47Z" fill="{FACE}"/>'
    if painted and not small:
        fields = {"phone": [(21, 9, 22, 42)], "terminal": [(6, 37, 52, 10)], "web": [(8, 18, 48, 38)], "app": [(q[0] + 3, q[1] + 3, 18, 18) for q in face]}[kind]
        for i, q in enumerate(fields):
            name = f"clip-{kind}-{painted}-{i}"
            o += f'<clipPath id="{name}">{rect((*q, 0), "")}</clipPath><g clip-path="url(#{name})">{pattern(painted, *q)}</g>'
    edge = f'fill="none" stroke="{E}" stroke-width="{w}" style="stroke-dasharray:var(--dash)"'
    o += "".join(rect(q, edge) for q in face)
    line = lambda d, k=1.0: f'<path d="{d}" fill="none" stroke="{E}" stroke-width="{f(w * k)}" stroke-linecap="round" stroke-linejoin="round"/>'
    if kind == "phone":
        o += line("M28 57H36") if not small else line("M28 54H36")
    if kind == "terminal":
        o += line("M12 17L19 23.5L12 30M25 30H34", 1.25) if not small else line("M14 20L25 30L14 40M32 40H46", 1.1)
        o += line("M22 57H42", 1.2) if not small else line("M20 59H44", 1.0)
    if kind == "web":
        o += line("M4 14H60") + (f'<circle cx="10" cy="9" r="1.5" fill="{E}"/><circle cx="15.5" cy="9" r="1.5" fill="{E}"/>' if not small else f'<path d="M4 4H60V18H4Z" fill="{E}"/>')
    if kind == "app":
        o += f'<path d="M47 31.5L62.5 47L47 62.5L31.5 47Z" {edge} stroke-linejoin="round"/>'
    return o


# ---- accounts: a coin cut from a strip and punched, as the oldest coins of the country are
COIN = [(9, 14), (17, 6), (43, 3), (57, 9), (61, 22), (59, 47), (50, 58), (24, 61), (8, 55), (3, 40)]
MARKS = {
    "sun": "M0 -4a4 4 0 1 0 .01 0Z" + "".join(f"M{f(7 * math.cos(a * math.pi / 5))} {f(7 * math.sin(a * math.pi / 5))}L{f(11 * math.cos(a * math.pi / 5))} {f(11 * math.sin(a * math.pi / 5))}" for a in range(10)),
    "hills": "M-12 8L-4 -8L1.5 2.5L5 -3L12 8Z",
    "river": "M-11 -5q3.7 -5 7.4 0t7.4 0t7.4 0M-11 1q3.7 -5 7.4 0t7.4 0t7.4 0M-11 7q3.7 -5 7.4 0t7.4 0t7.4 0",
    "tank": "M-9 -9H9V9H-9ZM-4 -4H4V4H-4Z",
    "well": "M0 -10a10 10 0 1 0 .01 0ZM0 -4a4 4 0 1 0 .01 0Z",
    "pools": "M-5 -9a4 4 0 1 0 .01 0ZM5 -9a4 4 0 1 0 .01 0ZM-5 1a4 4 0 1 0 .01 0ZM5 1a4 4 0 1 0 .01 0Z",
    "field": "M-9 -9H9V9H-9ZM-9 -3H9M-9 3H9M-3 -9V9M3 -9V9",
    "flower": "".join(f"M0 0Q{f(8 * math.cos(a * math.pi / 3 - 0.45))} {f(8 * math.sin(a * math.pi / 3 - 0.45))} {f(11 * math.cos(a * math.pi / 3))} {f(11 * math.sin(a * math.pi / 3))}Q{f(8 * math.cos(a * math.pi / 3 + 0.45))} {f(8 * math.sin(a * math.pi / 3 + 0.45))} 0 0" for a in range(6)),
}


def coin(mark, small=False):
    d = "M" + "L".join(f"{x} {y}" for x, y in COIN) + "Z"
    o = f'<path d="{d}" fill="{FACE}" stroke="{E}" stroke-width="{3.2 if small else 1.4}" stroke-linejoin="round" style="stroke-dasharray:var(--dash)"/>'
    punch = lambda name, x, y, k, w: f'<path transform="translate({x} {y}) scale({k})" d="{MARKS[name]}" fill="none" stroke="{E}" stroke-width="{f(w / k)}" stroke-linecap="round" stroke-linejoin="round"/>'
    if small:
        return o + punch(mark, 32, 32, 1.75, 4)
    names = list(MARKS)
    i = names.index(mark)
    dim = f'<g opacity=".55">{punch(names[(i + 3) % 8], 47, 47, 0.62, 1.2)}{punch(names[(i + 5) % 8], 17, 47, 0.55, 1.2)}{punch(names[(i + 6) % 8], 48, 16, 0.55, 1.2)}</g>'
    return o + dim + punch(mark, 27, 26, 1.15, 1.9)


# ---- a notebook: leaves of a palm between two boards, on a cord. One for all: its machine's seal stands beside it.
def leaves(small=False):
    rows = ((1, 12), (7, 25), (3, 38)) if small else ((1, 10), (7, 21), (3, 32), (6, 43))
    w, h = 3 if small else 1.3, 11 if small else 9.5
    o = ""
    for i, (x, y) in enumerate(rows):
        o += f'<path d="M{x + 3} {y}H{x + 53}q3 0 3 {h / 2}t-3 {h / 2}H{x + 3}q-3 0 -3 {-h / 2}t3 {-h / 2}Z" fill="{FACE if i % 2 == 0 else D}" stroke="{E}" stroke-width="{w}"/>'
        if not small:
            o += f'<path d="M{x + 5} {y + 3.2}H{x + 24}M{x + 5} {y + 6.3}H{x + 22}M{x + 32} {y + 3.2}H{x + 51}M{x + 34} {y + 6.3}H{x + 50}" stroke="{M}" stroke-width="1.3"/>'
    cord = "M32 15V55q0 4 5 4" if not small else "M32 17V50"
    return o + f'<path d="{cord}" fill="none" stroke="{E}" stroke-width="{3 if small else 1.6}" stroke-linecap="round"/>' + (f'<circle cx="32" cy="14.7" r="2.2" fill="{G}" stroke="{E}" stroke-width="1.3"/>' if not small else "")


# ---- the rule: the name's SHA-256, and what one before it has goes to the next free one, as seals.from_name does
STONES = sorted({m[1] for m in seals.MINE.values()})


def given(names, figures):
    """{name: (figure, stone)} for the names in their order."""
    out = {}
    for name in names:
        d = hashlib.sha256(name.encode()).digest()
        free = lambda all_, at, used: next((x for x in (all_[(at + i) % len(all_)] for i in range(len(all_))) if x not in used), all_[at % len(all_)])
        out[name] = (free(list(figures), d[0], [v[0] for v in out.values()]), free(STONES, d[1], [v[1] for v in out.values()]))
    return out


def animal(name, small=False):
    seals.FIG.update(ANIMALS)
    drawn = seals.figure(name, 20 if small else 40, (G, D, M, E))
    tile = f'<rect x="1" y="1" width="62" height="62" rx="{4 if small else 2.5}" fill="{G}" stroke="{M}" stroke-width="{2.4 if small else 1.2}" style="stroke-dasharray:var(--dash)"/>'
    if small:
        return tile + drawn
    drawn = web.lighter(drawn, seals.FIG[name]["body"]).replace("<g clip-path", '<g class="tone" stroke-linecap="round" clip-path')
    return tile + re.sub(r"\bs\d+\b", f"clip2-{name}", drawn)


def sprite():
    """Every badge as a symbol, `b-<kind>-<figure>` and the same with `-s` for a small size."""
    slug = lambda s: s.replace(" ", "-")
    made = {}
    for small, tail in ((False, ""), (True, "-s")):
        made |= {f"b-machine-{n}{tail}": animal(n, small) for n in FIGURES}
        made |= {f"b-person-{slug(n)}{tail}": roundel(n, small) for n in POSES}
        made |= {f"b-client-{k}{tail}": device(k, None, small) for k in DEVICES}
        made |= {f"b-account-{m}{tail}": coin(m, small) for m in MARKS}
        made[f"b-notebook-leaves{tail}"] = leaves(small)
    made |= {f"b-client-{k}-{p}": device(k, p) for k in DEVICES for p in PATTERNS}
    out = "".join(f'<symbol id="{name}" viewBox="0 0 64 64">{drawn}</symbol>' for name, drawn in made.items())
    return f'<svg width="0" height="0" class="sprite" aria-hidden="true">{out}</svg>'
