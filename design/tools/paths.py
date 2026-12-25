"""Every drawn shape as SVG path data with its box, in one JSON file: what the app, the web page and an icon file take.

Filled with the even-odd rule unless it has a `stroke`, the line's width in the box's units, drawn with round caps and joins."""

import json

import art
import seals
import shapes
from chrome import OUT
from grid import ICON
from shapely.ops import unary_union


def path(d, *box, stroke=None):
    return {"d": d, "box": box} | ({"stroke": stroke} if stroke else {})


def figure(name):
    f = seals.FIG[name]
    return {
        "box": f["box"],
        "back": [seals.smooth(b) for b in f["back"]],
        "body": seals.smooth(f["body"]),
        "cut": [{"d": seals.smooth(c, False), "stroke": w} for c, w in f["cut"]],
        "strokes": [{"d": seals.smooth(c, False), "stroke": w} for c, w in f["strokes"]],
        "eye": f["eye"],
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
        "icons": {name: path(d, 0, 0, 16, 16, stroke=1.6) for name, (d, _, _) in ICON.items()},
        "seal-figures": {name: figure(name) for name in seals.FIG},
        "seal-strokes": [path(d, 0, 0, 6, 8, stroke=1.1) for d in seals.STROKE],
    }
    out = OUT / "shapes.json"
    out.write_text(json.dumps(made, indent=1))
    print(out, f"{out.stat().st_size // 1024} KB")
    return 0
