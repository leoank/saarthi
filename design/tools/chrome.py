"""A headless Chrome, asked for a picture of a page or for what a script finds in it. One at a time."""

import base64
import html
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

HERE = Path(__file__).resolve().parent
OUT = Path(os.environ.get("DESIGN_OUT", HERE.parent / "out"))
OUT.mkdir(parents=True, exist_ok=True)

# What the page shows of IBM Plex: Latin, arrows, box rules and blocks.
GLYPHS = [
    *range(0x20, 0x7F),
    *range(0xA0, 0x180),
    *range(0x2010, 0x2030),
    0x2026,
    *range(0x2190, 0x219A),
    *range(0x2500, 0x2600),
    0x2212,
    0x23CE,
    0x276F,
    0x2713,
]
PLEX = (
    ("Plex Mono", "IBMPlexMono", "Regular", 400),
    ("Plex Mono", "IBMPlexMono", "SemiBold", 600),
    ("Plex Sans", "IBMPlexSans", "Regular", 400),
    ("Plex Sans", "IBMPlexSans", "SemiBold", 600),
)
STILL = ".spin{animation:none!important}"


def face(family, path, weight):
    data = base64.b64encode(Path(path).read_bytes()).decode()
    return f"@font-face{{font-family:'{family}';src:url(data:font/woff2;base64,{data}) format('woff2');font-weight:{weight}}}\n"


def faces():
    """The fonts as CSS. Plex comes from Nix (IBM_PLEX) and is cut to what is shown; Anek is kept beside this file."""
    kept = OUT / "faces.css"
    if not kept.exists():
        css = ""
        for family, file, style, weight in PLEX:
            found = [p for p in Path(os.environ["IBM_PLEX"]).rglob(f"{file}-{style}.*") if p.suffix in (".otf", ".ttf")]
            font, options = TTFont(found[0]), subset.Options()
            options.layout_features, options.flavor = ["kern", "ccmp", "locl", "mark"], "woff2"
            options.drop_tables += ["meta"]
            cut = subset.Subsetter(options)
            cut.populate(unicodes=GLYPHS)
            cut.subset(font)
            font.flavor = "woff2"
            font.save(OUT / f"{file}{weight}.woff2")
            css += face(family, OUT / f"{file}{weight}.woff2", weight)
        kept.write_text(css + face("Anek Devanagari", HERE / "fonts/AnekDevanagari.woff2", "100 800"))
    return kept.read_text()


def page(body, css="", still=True):
    from grid import CSS

    return f"<!doctype html><meta charset=utf-8><style>{faces()}{CSS}body{{margin:0}}{STILL if still else ''}{css}</style>{body}"


def _run(source, *flags):
    with tempfile.TemporaryDirectory() as home:
        file = Path(home) / "page.html"
        file.write_text(source)
        return subprocess.run(
            [
                os.environ["DESIGN_CHROME"],
                "--headless",
                "--hide-scrollbars",
                "--virtual-time-budget=4000",
                f"--user-data-dir={home}/user",
                *flags,
                f"file://{file}",
            ],
            capture_output=True,
            text=True,
            timeout=180,
            check=True,
        ).stdout


def shot(source, path, width, height, scale=2):
    _run(source, f"--window-size={width},{height}", f"--force-device-scale-factor={scale}", f"--screenshot={path}")
    return path


def ask(source, script, width=1600, height=2000):
    """What `script`, a function's body that returns a value, gives once the fonts are there."""
    tail = f"<script>document.fonts.ready.then(()=>{{const p=document.createElement('pre');p.id='answer';p.textContent=JSON.stringify((()=>{{{script}}})());document.body.appendChild(p)}})</script>"
    dom = _run(source + tail, "--dump-dom", f"--window-size={width},{height}")
    return json.loads(html.unescape(re.search(r'<pre id="answer">(.*?)</pre>', dom, re.S)[1]))
