"""Every drawn shape as SVG path data with its box, in one JSON file: what the app, the web page and an icon file take.

Filled with the even-odd rule unless it has a `stroke`, the line's width in the box's units, drawn with round caps and joins.
The app's copy (`APP`) is committed: the same, without the two wheels that no screen of it is large enough for."""

import json
import math
import re
import xml.etree.ElementTree as ET

import art
import badges
import seals
import shapes
from charts import vihara
from chrome import OUT
from grid import ICON
from shapely.ops import unary_union
from theme import ROOT


def path(d, *box, stroke=None):
    return {"d": d, "box": box} | ({"stroke": stroke} if stroke else {})


APP = ROOT / "android/ui/src/main/res/raw/shapes.json"


def tone(name, at):
    """How dense a figure's second tone is: a plane, as three numbers to work out `x * a + y * b + c` with."""
    a, b = (at(80, 40) - at(60, 40)) / 20, (at(60, 60) - at(60, 40)) / 20
    plane = (round(a, 5), round(b, 5), round(at(60, 40) - 60 * a - 40 * b, 5))
    for x, y in ((40, 20), (70, 30), (90, 65)):
        assert abs(max(0, x * plane[0] + y * plane[1] + plane[2]) - max(0, at(x, y))) < 0.01, f"{name}'s tone is no plane"
    return plane


class Roles(dict):
    """A theme that answers with the role's own name, to read back which one paints what."""

    __missing__ = staticmethod(lambda role: role)


def layers(svg):
    """A drawing's shapes in their order, each with the role that fills or strokes it."""
    made = []
    for tag, body in re.findall(r"<(rect|path|circle) ([^>]*?)/?>", svg):
        a = dict(re.findall(r'([\w-]+)="([^"]*)"', body))
        if tag == "rect":
            x, y, w, h = (float(a[k]) for k in ("x", "y", "width", "height"))
            a["d"] = f"M{x:g} {y:g}h{w:g}v{h:g}h{-w:g}Z"
        if tag == "circle":
            x, y, r = (float(a[k]) for k in ("cx", "cy", "r"))
            a["d"] = f"M{x - r:g} {y:g}a{r:g} {r:g} 0 1 0 {2 * r:g} 0a{r:g} {r:g} 0 1 0 {-2 * r:g} 0"
        filled = a.get("fill", "none") != "none"
        made.append(
            {"d": a["d"], "role": a["fill"] if filled else a["stroke"]} | ({} if filled else {"stroke": float(a.get("stroke-width", 1))})
        )
    return made


def placed(svg):
    """A drawing in groups that are moved, turned and made larger: each path or circle with the role that fills or strokes it
    and the six numbers that put it on its tile of 64."""

    def times(m, n):
        a, b, c, d, e, f = m
        g, h, i, j, k, l = n
        return (a * g + c * h, b * g + d * h, a * i + c * j, b * i + d * j, a * k + c * l + e, b * k + d * l + f)

    def read(text):
        m = (1, 0, 0, 1, 0, 0)
        for how, of in re.findall(r"(\w+)\(([^)]*)\)", text or ""):
            v = [float(x) for x in re.split(r"[ ,]+", of.strip())]
            if how == "translate":
                n = (1, 0, 0, 1, v[0], v[1])
            elif how == "scale":
                n = (v[0], 0, 0, v[-1], 0, 0)
            else:
                q = math.radians(v[0])
                n = (math.cos(q), math.sin(q), -math.sin(q), math.cos(q), 0, 0)
            m = times(m, n)
        return m

    role = lambda c: re.sub(r"var\(--(?:stone-|badge-)?|\)", "", c)
    made = []

    def walk(node, m, over):
        m = times(m, read(node.get("transform")))
        a = over | dict(node.attrib)
        if node.tag == "circle":
            x, y, q = (float(node.get(k)) for k in ("cx", "cy", "r"))
            a["d"] = f"M{x - q:g} {y:g}a{q:g} {q:g} 0 1 0 {2 * q:g} 0a{q:g} {q:g} 0 1 0 {-2 * q:g} 0"
        if "d" in a and node.tag in ("path", "circle"):
            at = [round(v, 4) for v in m]
            if a.get("fill", "none") != "none":
                made.append({"d": a["d"], "role": role(a["fill"]), "at": at})
            if a.get("stroke", "none") != "none":
                made.append({"d": a["d"], "role": role(a["stroke"]), "at": at, "stroke": float(a.get("stroke-width", 1))})
        for child in node:
            walk(child, m, {k: v for k, v in a.items() if k in ("fill", "stroke", "stroke-width")})

    walk(ET.fromstring(f"<g>{svg}</g>"), (1, 0, 0, 1, 0, 0), {})
    return made


def figure(name, f):
    return {
        "box": f["box"],
        "most": f.get("most", 9),
        "back": [seals.smooth(b) for b in f["back"]],
        "body": seals.smooth(f["body"]),
        "cut": [{"d": seals.smooth(c, False), "stroke": w} for c, w in f["cut"]],
        "strokes": [{"d": seals.smooth(c, False), "stroke": w} for c, w in f["strokes"]],
        "eye": f["eye"],
        "tone": tone(name, f["tone"]),
    }


def run():
    disc = (-50, -50, 100, 100)
    wheel = shapes.wheel(48, parts=True)
    x0, y0, x1, y1 = art.BW.bounds
    made = {
        "wheel": {size: path(shapes.geom_d(shapes.wheel(size).simplify(0.01)), *disc) for size in shapes.CUT},
        "spokes": path(shapes.geom_d(unary_union([wheel["hub"], *wheel["broad"], *wheel["thin"]])), *disc),
        "saarthi": path(shapes.geom_d(art.BW), *(round(v, 2) for v in (x0, y0, x1 - x0, y1 - y0))),
        "leaf": path(art.LEAF, -0.46, 0, 0.92, 1),
        "leaf-veins": path(art.VEIN, -0.46, 0, 0.92, 1, stroke=0.05),
        "leaf-rib": path(art.RIB, -0.46, 0, 0.92, 1, stroke=0.08),
        "niche": path(art.cusped(), -36, 0, 36, 56, stroke=1.2),
        "icons": {name: path(d, 0, 0, 16, 16, stroke=1.6) | {"ink": (l, r)} for name, (d, l, r) in ICON.items()},
        "seal-figures": {name: figure(name, f) for name, f in (seals.FIG | badges.THINGS).items()},
        # What stands on the seals of people and accounts: large, and small, under 28.
        "seal-objects": {
            kind: {name: [placed(draw(small)) for small in (False, True)] for name, draw in badges.OBJECTS[kind].items()}
            for kind in ("person", "account")
        },
        "seal-strokes": [path(d, 0, 0, 6, 8, stroke=1.1) for d in seals.STROKE],
    }
    plan, high = vihara(Roles(), 264)
    made["monastery"] = {"box": (0, 0, 264, round(high, 2)), "layers": layers(plan)}
    app = made | {"wheel": {size: made["wheel"][size] for size in (16, 24, 48)}}
    APP.parent.mkdir(parents=True, exist_ok=True)
    APP.write_text(json.dumps(app, separators=(",", ":")) + "\n")
    print(APP, f"{APP.stat().st_size // 1024} KB")
    out = OUT / "shapes.json"
    out.write_text(json.dumps(made, indent=1))
    print(out, f"{out.stat().st_size // 1024} KB")
    return 0
