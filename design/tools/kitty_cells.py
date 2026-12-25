"""Draws a file of terminal bytes with kitty's own parser and rasteriser, without a window. Runs inside `kitty +runpy`
(see tui.py) and writes one record a cell: its two colours, then how much of each pixel the glyph covers. The functions
are those of kitty's own tests, seen in kitty 0.51; another version may have renamed them."""

import struct

from kitty.fast_data_types import Screen
from kitty.fonts.render import setup_for_testing, sprite_idx_to_pos, test_render_line


def rgb(value, otherwise):
    return (value >> 8) & 0xFFFFFF if value & 0xFF == 2 else otherwise


def draw(source, out, cols, rows, family, size, dpi, ink, ground):
    with setup_for_testing(family, size, dpi) as (sprites, width, height), open(source, "rb") as src, open(out, "wb") as f:
        screen = Screen(None, rows, cols, 0, width, height)
        data = memoryview(src.read().rstrip(b"\n"))
        while data:
            buffer = screen.test_create_write_buffer()
            data = data[screen.test_commit_write_buffer(data, buffer) :]
            screen.test_parse_written_data(None)
        f.write(struct.pack("<IIII", cols, rows, width, height))
        for y in range(rows):
            line = screen.line(y)
            test_render_line(line)
            for x in range(cols):
                cell = line.cursor_from(x)
                sprite = line.sprite_at(x) & 0x7FFFFFFF
                f.write(struct.pack("<II", rgb(cell.fg, ink), rgb(cell.bg, ground)))
                at = sprite_idx_to_pos(sprite, setup_for_testing.xnum, setup_for_testing.ynum)
                glyph = sprites.get(at) if sprite else None
                f.write(bytes(glyph[0 : width * height * 4 : 4]) if glyph else bytes(width * height))
