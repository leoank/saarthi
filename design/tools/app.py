"""What the Android app shows before its first screen: the launcher's icon, the status bar's sign, and the logo its boot log
begins with, in a terminal's cells."""

import art
import shapes
import theme
from shapely.affinity import scale, translate
from shapely.geometry import box
from theme import ROOT

RES = ROOT / "android/app/src/main/res"
NOTE = "<!-- Drawn from the design's own wheel by the step `app` of design/tools; edit that. -->"
BITS = ((0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1), (3, 0), (3, 1))  # braille's dots, row and column, from the lowest bit


def vector(size, cut, r, fill):
    """The wheel alone in the middle of a square, as an Android drawing."""
    g = translate(scale(shapes.wheel(cut).simplify(0.02), r / 50, r / 50, origin=(0, 0)), size / 2, size / 2)
    d = shapes.geom_d(g)
    return f"""<?xml version="1.0" encoding="utf-8"?>
{NOTE}
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="{size}dp"
    android:height="{size}dp"
    android:viewportWidth="{size}"
    android:viewportHeight="{size}">
    <path
        android:fillColor="{fill}"
        android:fillType="evenOdd"
        android:pathData="{d}" />
</vector>
"""


def dots(g, x0, y0, w, h, nx, ny, full=0.5):
    """Which of `nx` by `ny` dots of `w` by `h` a shape fills by more than `full`."""
    at = lambda i, j: g.intersection(box(x0 + i * w, y0 + j * h, x0 + (i + 1) * w, y0 + (j + 1) * h)).area / w / h
    return [[at(i, j) > full for i in range(nx)] for j in range(ny)]


def logo():
    """The wheel in braille over सारथी in half blocks, 40 cells wide: 45 go on a folded phone."""
    n = 44
    k = 100 / n
    wheel = dots(shapes.wheel(48), -50, -50, k, k, n, n, 0.45)
    made = ["".join(chr(0x2800 + sum(wheel[y + j][x + i] << b for b, (j, i) in enumerate(BITS))) for x in range(0, n, 2)) for y in range(0, n, 4)]
    # A dot is a third of the letters' strokes, so that each is three wide and the brick's joints are one.
    x0, y0, *_ = art.BW.bounds
    word = dots(art.BW, x0, y0 - 0.4 * 1.35, 1.4, 1.35, 41, 20)
    made += [""] + ["".join(" ▀▄█"[a + 2 * b] for a, b in zip(word[y], word[y + 1])).rstrip() for y in range(0, 20, 2)]
    return "\n".join(made) + "\n"


def run():
    p = theme.DUSK
    files = {
        "drawable/ic_launcher_foreground.xml": vector(108, 48, 26, p["text"]),
        "drawable/ic_notification.xml": vector(24, 16, 11, "#FFFFFF"),
        "values/ic_launcher.xml": f'<?xml version="1.0" encoding="utf-8"?>\n{NOTE}\n<resources>\n    <color name="ic_launcher">{p["ground"]}</color>\n</resources>\n',
        "raw/logo.txt": logo(),
    }
    for name, text in files.items():
        (RES / name).write_text(text)
        print(RES / name)
    print(files["raw/logo.txt"])
    return 0
