"""What stands on a seal, by the class of the thing it names. Every class has the same square seal with three strokes over it;
the object alone says which it is: an animal for a machine (seals.py), a human figure for a person, a thing that carries word for a client, a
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


# ---- clients: the page calls them messengers, and these are what one carries word with, or travels with. Drawn as the animals
# are, by seals.figure. The boat and the jar were machines' until machines had animals alone.
THINGS = {
    "boat": dict(
        box=(2, 2, 96, 68),
        most=0.48,
        back=[[(50, 4, 1), (80, 9), (84, 28), (78, 42), (50, 42, 1)]],
        body=[
            (2, 36, 1),
            (12, 44),
            (28, 49),
            (50, 50),
            (72, 49),
            (88, 43),
            (98, 33, 1),
            (94, 54),
            (82, 66),
            (66, 69),
            (34, 69),
            (18, 66),
            (7, 54),
        ],
        cut=[([(8, 50), (28, 57), (50, 58), (72, 57), (92, 49)], 1.6)],
        strokes=[
            ([(48, 2), (48, 50)], 2.6),
            ([(48, 8), (28, 24), (16, 44)], 1.3),
            ([(56, 12), (74, 15)], 1.1),
            ([(56, 20), (77, 22)], 1.1),
            ([(56, 28), (76, 30)], 1.1),
        ],
        eye=None,
        tone=lambda x, y: (x - 10) / 80 * 0.8,
    ),
    "cart": dict(
        box=(-4, 3, 98, 76),
        most=0.46,
        back=[],
        body=[(9, 48, 1), (11, 28), (20, 13), (36, 6), (52, 4), (68, 6), (82, 14), (90, 28), (92, 48, 1)],
        cut=[([(31, 9), (27, 28), (27, 46)], 1.6), ([(71, 8), (76, 28), (76, 46)], 1.6), ([(51, 6), (51, 34)], 1.4)],
        strokes=[
            ([(-3, 62), (10, 48), (93, 48)], 3),
            ([(51, 41), (64, 46), (70, 59), (64, 72), (51, 77), (38, 72), (32, 59), (38, 46), (51, 41)], 3.4),
            ([(51, 42), (51, 76)], 2),
            ([(34, 59), (68, 59)], 2),
            ([(39, 47), (63, 71)], 2),
            ([(63, 47), (39, 71)], 2),
        ],
        eye=None,
        tone=lambda x, y: (x - 10) / 80 * 0.85,
    ),
    "drum": dict(
        box=(4, -6, 92, 72),
        most=0.44,
        back=[[(18, 20), (9, 27), (6, 39), (9, 51), (18, 58)], [(82, 20), (91, 27), (94, 39), (91, 51), (82, 58)]],
        body=[(16, 20, 1), (33, 14), (50, 12), (67, 14), (84, 20, 1), (87, 39), (84, 58, 1), (67, 64), (50, 66), (33, 64), (16, 58, 1), (13, 39)],
        cut=[([(20, 22, 1), (32, 62, 1), (44, 15, 1), (56, 63, 1), (68, 17, 1), (80, 56, 1)], 1.7)],
        strokes=[([(17, 20), (30, 3), (50, -4), (70, 3), (83, 20)], 2.6)],
        eye=None,
        tone=lambda x, y: (y - 14) / 50 * 0.9,
    ),
    "jar": dict(
        box=(12, 3, 76, 68),
        most=0.44,
        back=[],
        body=[
            (35, 4, 1),
            (65, 4, 1),
            (67, 9),
            (60, 14),
            (61, 20),
            (76, 27),
            (87, 42),
            (82, 58),
            (68, 68),
            (60, 71, 1),
            (40, 71, 1),
            (32, 68),
            (18, 58),
            (13, 42),
            (24, 27),
            (39, 20),
            (40, 14),
            (33, 9),
        ],
        cut=[
            ([(18, 33), (50, 38), (82, 33)], 1.6),
            ([(14, 46), (50, 52), (86, 46)], 1.6),
            ([(20, 39), (26, 45), (32, 41), (38, 47), (44, 42), (50, 49), (56, 42), (62, 47), (68, 41), (74, 45), (80, 39)], 1.3),
        ],
        strokes=[],
        eye=None,
        tone=lambda x, y: (x - 34) / 50 * 0.85,
    ),
    "flag": dict(
        box=(14, 0, 82, 78),
        most=0.49,
        back=[],
        body=[(22, 7, 1), (38, 4), (56, 9), (74, 12), (94, 7, 1), (89, 26), (94, 46, 1), (74, 51), (56, 48), (38, 43), (22, 46, 1)],
        cut=[([(24, 18), (40, 15), (56, 20), (74, 23), (89, 19)], 1.6), ([(24, 35), (40, 32), (56, 37), (74, 40), (89, 36)], 1.6)],
        strokes=[([(20, 1), (20, 77)], 4)],
        eye=None,
        tone=lambda x, y: (x - 26) / 66 * 0.85,
    ),
    "letter": dict(
        box=(8, 10, 84, 54),
        most=0.48,
        back=[],
        body=[(12, 12), (88, 12), (91, 15), (91, 59), (88, 62), (12, 62), (9, 59), (9, 15)],
        cut=[([(10, 14), (50, 42), (90, 14)], 2.2), ([(10, 60), (36, 34)], 1.6), ([(90, 60), (64, 34)], 1.6)],
        strokes=[([(50, 40), (50, 41)], 15)],
        eye=None,
        tone=lambda x, y: (x - 10) / 80 * 0.85,
    ),
    "satchel": dict(
        box=(10, -6, 80, 80),
        most=0.45,
        back=[],
        body=[(14, 32), (19, 25), (81, 25), (86, 32), (88, 62), (81, 72), (19, 72), (12, 62)],
        cut=[([(15, 34), (27, 48), (42, 55), (58, 55), (73, 48), (85, 34)], 2)],
        strokes=[([(20, 27), (28, 6), (50, -4), (72, 6), (80, 27)], 3.4), ([(50, 50), (50, 60)], 5)],
        eye=None,
        tone=lambda x, y: (y - 40) / 34 * 0.9,
    ),
    "lantern": dict(
        box=(20, -4, 60, 82),
        most=0.46,
        back=[[(24, 26, 1), (36, 13), (64, 13), (76, 26, 1)], [(28, 66, 1), (24, 77, 1), (76, 77, 1), (72, 66, 1)]],
        body=[(28, 26, 1), (72, 26, 1), (76, 46), (72, 66, 1), (28, 66, 1), (24, 46)],
        cut=[([(37, 27), (35, 46), (37, 65)], 1.6), ([(63, 27), (65, 46), (63, 65)], 1.6)],
        strokes=[([(38, 13), (41, 1), (50, -3), (59, 1), (62, 13)], 2.8), ([(50, 34), (55, 46), (50, 57), (45, 46), (50, 34)], 2.8)],
        eye=None,
        tone=lambda x, y: (x - 52) / 26 * 0.8,
    ),
}  # fmt: skip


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
    "client": {n: lambda small, n=n: animal(THINGS[n], small) for n in THINGS},
    "account": {n: lambda small, n=n: coin(n, small) for n in MARKS},
    "notebook": {"leaves": leaves},
}


def animal(name, small=False):
    return seals.figure(name, 20 if small else 40, (G, D, M, E))


def run():
    """How much of its tile each object takes, in shares of the pixels, for both sizes. A client's is held to what the animals
    take: its first ones, devices, were half as much again and looked it."""
    import numpy as np
    import web
    from browser import Browser
    from chrome import OUT
    from PIL import Image

    red = "".join(f"--stone-{t}:#f00;" for t in ("shade", "figure", "edge")) + "--stone-ground:#0f0;--badge-ink:#f00;--tone:0"
    every = [(kind, name) for kind, names in OBJECTS.items() for name in names]
    share = {}
    with Browser() as b:
        for tail in ("", "-s"):
            drawn = "".join(f'<svg width="256" height="256" viewBox="0 0 64 64" style="position:absolute;left:{i % 6 * 256}px;top:{i // 6 * 256}px"><use href="#{k}-{n}{tail}"/></svg>' for i, (k, n) in enumerate(every))
            at = OUT / "objects.html"
            at.write_text(f"<!doctype html><style>:root{{{red}}}body{{margin:0}}</style>{web.sprite()}{drawn}")
            b.view(1536, 256 * math.ceil(len(every) / 6), 1)
            b.open(f"file://{at}")
            ink = np.asarray(Image.open(b.shot(OUT / "objects.png")).convert("RGB")).min(2) < 200
            for i, (kind, _) in enumerate(every):
                y, x = i // 6 * 256, i % 6 * 256
                share.setdefault((tail, kind), []).append(float(ink[y : y + 256, x : x + 256].mean()))
    wrong = 0
    for (tail, kind), of in share.items():
        low, high = min(share[tail, "machine"]), max(share[tail, "machine"])
        bad = kind == "client" and (min(of) < low or max(of) > high)
        wrong += bad
        print(f"{'FAIL' if bad else 'ok  '} {kind:9} {'small' if tail else 'large'}  {sum(of) / len(of):5.1%} of the tile, {min(of):.1%} to {max(of):.1%}")
    return wrong
