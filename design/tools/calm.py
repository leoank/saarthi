"""How calm a picture is, in numbers: the design's first principle, measured.

For a picture: the mean OKLCH chroma of its pixels, its commonest colour (the ground) with its chroma, and the share of
pixels over two chromas, what is tinted and what is coloured. What it cannot see: whether a page is pleasant. It says why
one is not."""

import json
import sys
from pathlib import Path

import hub
import numpy as np
import phone
import theme
from chrome import OUT, page, shot
from PIL import Image
from screens import size

GROUND = 0.0055  # a night's ground, to three places 0.005
MEAN = {"phone": 0.0080, "hub": 0.0060}
TINTED = {"phone": 0.040, "hub": 0.020}


def chroma(rgb):
    rgb = np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
    l = np.cbrt(rgb @ [0.4122214708, 0.5363325363, 0.0514459929])
    m = np.cbrt(rgb @ [0.2119034982, 0.6806995451, 0.1073969566])
    s = np.cbrt(rgb @ [0.0883024619, 0.2817188376, 0.6299787005])
    a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s
    b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
    return np.hypot(a, b)


def measure(path):
    pixels = np.asarray(Image.open(path).convert("RGB")).reshape(-1, 3)
    c = chroma(pixels / 255.0)
    codes = (pixels[:, 0].astype(int) << 16) | (pixels[:, 1].astype(int) << 8) | pixels[:, 2]
    values, counts = np.unique(codes, return_counts=True)
    ground = values[counts.argmax()]
    rgb = np.array([[ground >> 16, (ground >> 8) & 255, ground & 255]]) / 255.0
    return dict(
        mean=float(c.mean()),
        ground=f"#{ground:06x}",
        ground_chroma=float(chroma(rgb)[0]),
        tinted=float((c > 0.02).mean()),
        coloured=float((c > 0.05).mean()),
    )


def line(name, m):
    return f"{name:24} mean {m['mean']:.4f}  ground {m['ground']} {m['ground_chroma']:.4f}  over .02 {m['tinted']:6.1%}  over .05 {m['coloured']:6.2%}"


def run(pictures=()):
    """The three nights on the inbox and the hub's overview, or the pictures named."""
    if pictures:
        for p in pictures:
            print(line(Path(p).name, measure(p)))
        return 0
    found, wrong = {}, 0
    for where, make in (("hub", hub.overview), ("phone", phone.inbox)):
        for name in ("dusk", "soot", "lac"):
            source = make(theme.load(name)).html()
            m = found[f"{where}, {name}"] = measure(shot(page(source), OUT / "calm.png", *size(source)))
            bad = m["ground_chroma"] > GROUND or m["mean"] > MEAN[where] or m["tinted"] > TINTED[where]
            wrong += bad
            print("FAIL" if bad else "ok  ", line(f"{where}, {name}", m))
    (OUT / "calm.json").write_text(json.dumps(found, indent=1))
    return wrong


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
