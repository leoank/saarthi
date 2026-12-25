"""The terminal's screens: as files to `cat`, and as pictures by kitty's own rasteriser when kitty is on PATH.

What it cannot see: a real window's colours (the cells are blended as sRGB, near to kitty's own and not the same), tmux,
and any other terminal. Kitty's `+runpy` opens no window and reads no running kitty."""

import os
import shutil
import struct
import subprocess
import tempfile
from pathlib import Path

import numpy as np
import terminal
import theme
from chrome import HERE, OUT
from PIL import Image

COLS, ROWS = 100, 41
SCREENS = (
    ("agents", terminal.agents, False),
    ("session", terminal.session, False),
    ("agents-plain", terminal.agents, True),
    ("session-plain", terminal.session, True),
)
FONT = os.environ.get("DESIGN_TERMINAL_FONT", "IosevkaTerm Nerd Font Mono")


def picture(records):
    cols, rows, w, h = struct.unpack_from("<IIII", records)
    out, at = np.zeros((rows * h, cols * w, 3)), 16

    def rgb(v):
        return np.array([(v >> 16) & 255, (v >> 8) & 255, v & 255], float)

    for y in range(rows):
        for x in range(cols):
            fg, bg = struct.unpack_from("<II", records, at)
            cover = np.frombuffer(records, np.uint8, w * h, at + 8).reshape(h, w, 1) / 255
            at += 8 + w * h
            out[y * h : y * h + h, x * w : x * w + w] = rgb(bg) * (1 - cover) + rgb(fg) * cover
    return Image.fromarray(out.round().astype(np.uint8))


def rasterise(source, out):
    ink, ground = (int(theme.DUSK[k][1:], 16) for k in ("text", "ground"))
    with tempfile.TemporaryDirectory() as home:
        cells = Path(home) / "cells"
        call = f"g={{}}; exec(open({str(HERE / 'kitty_cells.py')!r}).read(), g); g['draw']({str(source)!r}, {str(cells)!r}, {COLS}, {ROWS}, {FONT!r}, 13, 144, {ink}, {ground})"
        subprocess.run(["kitty", "+runpy", call], check=True, timeout=120)
        picture(cells.read_bytes()).save(out, optimize=True)


def run():
    for name, make, plain in SCREENS:
        source = OUT / f"tui-{name}.ansi"
        source.write_text(make(plain).ansi())
        print(source)
        if shutil.which("kitty"):
            rasterise(source, OUT / f"tui-{name}.png")
    if not shutil.which("kitty"):
        print("kitty is not on PATH: the files are written, the pictures of them are left out")
    return 0
