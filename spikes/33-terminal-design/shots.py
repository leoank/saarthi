"""Pictures of the cells that `gallery.rs` wrote, by kitty's own rasteriser: `python3 -I shots.py <cells> <pictures>`.
A cell with no colour of its own has the theme's ink or ground, as a terminal set to it would; dim is half way to the
ground."""

import json
import os
import re
import struct
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
CELLS = HERE.parents[1] / "design/tools/kitty_cells.py"
TOKENS = json.loads((HERE.parents[1] / "design/tokens.json").read_text())["theme"]
FONT = os.environ.get("DESIGN_TERMINAL_FONT", "IosevkaTerm Nerd Font Mono")
NAMED = dict(Black="#1d1f21", Red="#cc6666", Green="#87b158", Yellow="#d8a657", Blue="#7b9ec9", Magenta="#b294bb",
             Cyan="#5fb3b3", Gray="#c5c8c6", DarkGray="#707070", White="#f5f5f0")


def colour(name, otherwise):
    if not name:
        return otherwise
    if name[0] == "#":
        return name
    if m := re.match(r"Indexed\((\d+)\)", name):
        n = int(m[1])
        if n >= 232:
            return "#" + f"{8 + 10 * (n - 232):02x}" * 3
        if n >= 16:
            n -= 16
            return "#" + "".join(f"{0 if v == 0 else 55 + 40 * v:02x}" for v in (n // 36, n // 6 % 6, n % 6))
        return list(NAMED.values())[n % 8]
    return NAMED[name]


def rgb(c):
    return tuple(int(c[i : i + 2], 16) for i in (1, 3, 5))


def ansi(cells, ink, ground):
    out, covered = [], set()
    for y, row in enumerate(cells["rows"]):
        at = None
        for x, (sign, fg, bg, how) in enumerate(row):
            if (x, y) in covered:
                at = None
                continue
            if at != x:
                out.append(f"\x1b[{y + 1};{x + 1}H")
            f, b = rgb(colour(fg, ink)), rgb(colour(bg, ground))
            if how & 64:
                f, b = b, f
            if how & 2:
                f = tuple((p + q) // 2 for p, q in zip(f, b))
            style = "".join(f";{n}" for bit, n in ((1, 1), (4, 3), (8, 4), (256, 9)) if how & bit)
            out.append(f"\x1b[0{style};38;2;{f[0]};{f[1]};{f[2]};48;2;{b[0]};{b[1]};{b[2]}m{sign}")
            at = x + 1
            if m := re.match(r"\x1b\]66;s=2:w=(\d+)", sign):
                n = 2 * int(m[1])
                covered |= {(x + i, y + j) for i in range(n) for j in (0, 1)}
                at = None
    return "".join(out)


def picture(records):
    cols, rows, w, h = struct.unpack_from("<IIII", records)
    cell = np.dtype([("fg", "<u4"), ("bg", "<u4"), ("cover", "u1", (h, w))])
    all_ = np.frombuffer(records, cell, cols * rows, 16).reshape(rows, cols)
    part = lambda k: np.stack([(all_[k] >> s) & 255 for s in (16, 8, 0)], -1)[:, :, None, None].astype(float)
    cover = all_["cover"][..., None] / 255
    out = part("bg") * (1 - cover) + part("fg") * cover
    return Image.fromarray(out.transpose(0, 2, 1, 3, 4).reshape(rows * h, cols * w, 3).round().astype(np.uint8))


def draw(source, out):
    cells = json.loads(source.read_text())
    look = source.stem.split("-")[1]
    theme = TOKENS.get(look.split("_")[0], TOKENS["dusk"])
    ink, ground = (theme[k]["$value"]["hex"] for k in ("text", "ground"))
    if "_" in look:
        ground = "#" + look.split("_")[1]
        ink = "#d6d6d6" if sum(rgb(ground)) < 380 else "#202020"
    target = out / (source.stem + ".png")
    text, raw = target.with_suffix(".ansi"), target.with_suffix(".cells")
    text.write_text(ansi(cells, ink, ground))
    size = float(os.environ.get("SHOT_SIZE", "13"))
    call = (f"g={{}}; exec(open({str(CELLS)!r}).read(), g); g['draw']({str(text)!r}, {str(raw)!r}, {cells['w']}, "
            f"{cells['h']}, {FONT!r}, {size}, 108, {int(ink[1:], 16)}, {int(ground[1:], 16)})")
    subprocess.run(["kitty", "+runpy", call], check=True, timeout=300, capture_output=True)
    picture(raw.read_bytes()).quantize(96, dither=Image.Dither.NONE).save(target, optimize=True)
    raw.unlink()
    text.unlink()


if __name__ == "__main__":
    cells, out = Path(sys.argv[1]), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    want = re.compile(sys.argv[3]) if len(sys.argv) > 3 else re.compile("")
    with ThreadPoolExecutor(6) as pool:
        list(pool.map(lambda p: draw(p, out), [p for p in sorted(cells.glob("*.json")) if want.search(p.stem)]))
