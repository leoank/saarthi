"""What stands on a seal, by the class of the thing it names. Every class has the same square seal with three strokes over it;
the object alone says which it is: an animal for a machine (seals.py), a human figure for a person, a device for a client, a
punched coin for an account, palm leaves for a notebook. Drawn from points and numbers in a stone's four tones, and a person
in the page's own ink: nothing in a figure says who somebody is. A small one, under 28 px, has no strokes and no fine tone and
takes the whole tile."""

import math

import art
import seals
from shapely.geometry import MultiPoint, Point, Polygon, box
from shapely.ops import unary_union

f = art.f
G, D, M, E = (f"var(--stone-{t})" for t in ("ground", "shade", "figure", "edge"))
INK = "var(--badge-ink)"


def fitted(body, bounds, small):
    """`body` in its place on a tile of 64: over the foot of a large one, under the strokes; over all of a small one."""
    x0, y0, x1, y1 = bounds
    ax, ay, aw, ah = (6, 6, 52, 52) if small else (8, 19, 48, 40)
    k = min(aw / (x1 - x0), ah / (y1 - y0))
    x, y = ax + (aw - (x1 - x0) * k) / 2 - x0 * k, ay + (ah - (y1 - y0) * k) / (2 if small else 1) - y0 * k
    return f'<g transform="translate({f(x)} {f(y)}) scale({k:.4f})">{body}</g>'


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
    "kite": dict(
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
    if not far.is_empty:
        things += f'<path d="{outline(far)}" fill="{M}"/>'
    return fitted(things + f'<path d="{outline(near)}" fill="{INK}"/>', whole.bounds, small)


# ---- clients: the device. What a client is, somebody has to say; until then it is a plug, something that connects.
DEVICES = ("phone", "terminal", "web", "app", "unsaid")


def device(kind, small=False):
    w = 5 if small else 2.6
    line = lambda d, k=1.0, fill="none": f'<path d="{d}" fill="{fill}" stroke="{E}" stroke-width="{f(w * k)}" stroke-linecap="round" stroke-linejoin="round"/>'
    rect = lambda x, y, a, h, r=2, fill=M: f'<rect x="{x}" y="{y}" width="{a}" height="{h}" rx="{r}" fill="{fill}" stroke="{E}" stroke-width="{f(w)}"/>'
    screen = lambda x, y, a, h: f'<rect x="{x}" y="{y}" width="{a}" height="{h}" fill="{G}"/>'
    if kind == "phone":
        o, size = rect(2, 2, 34, 60, 6) + screen(7.5, 9, 23, 40) + line("M16 55.5H22"), (0, 0, 38, 64)
    elif kind == "terminal":
        o = rect(2, 2, 68, 44, 3) + screen(7.5, 7.5, 57, 33) + line("M15 16L24 24L15 32M32 32H44", 1.15) + line("M36 47V56M22 57H50")
        size = (0, 0, 72, 59)
    elif kind == "web":
        o = rect(2, 2, 68, 56, 3) + screen(7.5, 18, 57, 34.5)
        o += "" if small else "".join(f'<circle cx="{x}" cy="10" r="2.4" fill="{E}"/>' for x in (10, 18, 26))
        o += line("M15 27H57M15 35H48M15 43H53" if not small else "M16 29H56M16 41H46", 0.8)
        size = (0, 0, 72, 60)
    elif kind == "app":
        o = rect(2, 2, 24, 24) + rect(34, 2, 24, 24) + rect(2, 34, 24, 24) + line("M46 30.5L61.5 46L46 61.5L30.5 46Z", 1, M)
        size = (0, 0, 64, 64)
    else:
        o = line("M20 4V18M40 4V18", 1.7) + line("M10 19H50V32Q50 46 36 46H24Q10 46 10 32Z", 1, M) + line("M30 47V54Q30 62 40 62H54")
        size = (6, 0, 58, 65)
    return fitted(o, size, small)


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
    w = 4 if small else 2
    o = f'<path d="{d}" fill="{G if small else M}" stroke="{E}" stroke-width="{w}" stroke-linejoin="round"/>'
    k = 1.75 if small else 1.7
    o += f'<path transform="translate(32 32) scale({k})" d="{MARKS[mark]}" fill="none" stroke="{E if small else G}" stroke-width="{f((4.4 if small else 3.4) / k)}" stroke-linecap="round" stroke-linejoin="round"/>'
    return fitted(o, (2, 2, 62, 62), small)


# ---- a notebook: leaves of a palm on a cord
def leaves(small=False):
    rows = ((1, 12), (7, 25), (3, 38)) if small else ((1, 10), (7, 21), (3, 32), (6, 43))
    w, h = 3.4 if small else 2, 11 if small else 9.5
    o = ""
    for i, (x, y) in enumerate(rows):
        o += f'<path d="M{x + 3} {y}H{x + 53}q3 0 3 {h / 2}t-3 {h / 2}H{x + 3}q-3 0 -3 {-h / 2}t3 {-h / 2}Z" fill="{M if i % 2 == 0 else D}" stroke="{E}" stroke-width="{w}"/>'
    o += f'<path d="{"M32 17V50" if small else "M32 15V55q0 4 5 4"}" fill="none" stroke="{E}" stroke-width="{3.4 if small else 2.2}" stroke-linecap="round"/>'
    return fitted(o, (0, 11, 64, 50) if small else (0, 9, 64, 60), small)


OBJECTS = {
    "machine": {n: lambda small, n=n: animal(n, small) for n in seals.FIG},
    "person": {n: lambda small, n=n: person(n, small) for n in POSES},
    "client": {n: lambda small, n=n: device(n, small) for n in DEVICES},
    "account": {n: lambda small, n=n: coin(n, small) for n in MARKS},
    "notebook": {"leaves": leaves},
}


def animal(name, small=False):
    return seals.figure(name, 20 if small else 40, (G, D, M, E))
