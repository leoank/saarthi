"""What the guide's theme takes from the design (docs/design/README.md): the colours, the mark, the border's leaves and the
signs as CSS, the fonts cut to what the guide shows, the icon and the social picture. Drawn by design/tools, so that nothing
here can differ from the app."""

import base64
import os
import re
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "design/tools"))
import art  # noqa: E402
import shapes  # noqa: E402
import theme  # noqa: E402

PLEX = Path(os.environ["IBM_PLEX"]) / "share/fonts/truetype"
ANEK = ROOT / "design/tools/fonts"


def url(width, height, body, box=None):
    """A drawing as a CSS value. It is in the style sheet because a mask from a file of its own does not load from a disk."""
    svg = f'<svg xmlns="http://www.w3.org/2000/svg" width="{width:g}" height="{height:g}" viewBox="{box or f"0 0 {width:g} {height:g}"}" preserveAspectRatio="none">{body}</svg>'
    return f'url("data:image/svg+xml;base64,{base64.b64encode(svg.encode()).decode()}")'


# ---- colours


def tokens():
    """design/tokens.css with mdBook's class for a theme beside the attribute, the system's choice for a reader without
    scripts, and paper in day's ink."""
    css = (ROOT / "design/tokens.css").read_text()
    block = {name: re.search(rf'\[data-theme="{name}"\] {{(.*?)}}', css, re.S)[1] for name in theme.THEMES}
    css = re.sub(r'\[data-theme="(\w+)"\]', r'[data-theme="\1"], .\1', css)
    return (
        css
        + f"html:not(.js) {{{block['dusk']}}}\n@media (prefers-color-scheme: light) {{ html:not(.js) {{{block['day']}}} }}\n"
        + f"@media print {{ html:root {{{block['day']}  --theme-ground: #ffffff;\n}} }}\n"
    )


# ---- shapes


def cut(leaves, width, height, turn=""):
    """Leaves as a mask: (middle x, middle y, height, degrees). The rib is cut out, as the ground shows through it."""
    body = "".join(art.leaf(x, y, h, "#fff", "#000", rot=r, vw=0.08) for x, y, h, r in leaves)
    return url(width, height, f'<mask id="m">{body}</mask><path d="M0 0H{width}V{height}H0Z" mask="url(#m)"{turn}/>')


def sign(kind):
    p = dict.fromkeys(("attention", "attention-edge", "text-soft", "bad"), "#fff") | {"attention-vein": "#000"}
    return url(16, 16, f'<mask id="m">{art.mark(kind, 8, 8, p)}</mask><path d="M0 0H16V16H0Z" mask="url(#m)"/>')


def shapes_css():
    pitch = 72 / 7
    row = [(pitch * (i + 0.5), 6, 9.4, -90) for i in range(7)]
    x0, y0, x1, y1 = art.BW.bounds
    word = f'<path fill-rule="evenodd" d="{shapes.geom_d(art.BW, 1, -x0, -y0)}"/>'
    down = [(6, pitch * (i + 0.5), 9.4, 0) for i in range(7)]
    made = {
        "leaves": cut(row, 72, 12),
        "leaves-down": cut(down, 12, 72),
        "turn": cut([(6, 5.6, 9.4, 0), (6, 14.6, 7, 0)], 12, 22),
        "wheel": url(100, 100, art.wheel_body(48), "-50 -50 100 100"),
        "saarthi": url(x1 - x0, y1 - y0, word),
        "sign-note": sign("ready"),
        "sign-needs": sign("needs"),
        "sign-fail": sign("fail"),
    }
    return ":root {\n" + "".join(f"  --{name}: {value};\n" for name, value in made.items()) + "}\n"


def lit():
    """The one lit leaf, in the theme's colours."""
    p = {"place": "var(--theme-place)", "place-vein": "var(--theme-place-vein)", "place-edge": "var(--theme-place-edge)"}
    return re.sub(r'(fill|stroke)="(var\([^"]*\))"', r'style="\1:\2"', art.mark("here", 12, 12, p, s=16).replace('fill="none" ', ""))


# ---- fonts


def fonts(into, text):
    """Plex and Anek cut to `text`. Plex's name is reserved for the whole font, so the cut one has another."""
    into.mkdir(parents=True, exist_ok=True)
    text += "".join(map(chr, range(0x20, 0x7F)))
    css = ""
    for file, family, weight, style in (
        (PLEX / "IBMPlexMono-Regular.ttf", "Saarthi Mono", 400, "normal"),
        (PLEX / "IBMPlexMono-SemiBold.ttf", "Saarthi Mono", 600, "normal"),
        (PLEX / "IBMPlexMono-Italic.ttf", "Saarthi Mono", 400, "italic"),
        (ANEK / "AnekDevanagari.woff2", "Anek Devanagari", 600, "normal"),
    ):
        font = TTFont(file, recalcTimestamp=False)
        hindi = "fvar" in font
        if hindi:
            font = instancer.instantiateVariableFont(font, {"wght": 600, "wdth": 92})
        options = subset.Options()
        options.flavor, options.name_IDs = "woff2", [0, 1, 2, 3, 4, 5, 6, 13, 14]
        if not hindi:
            options.layout_features = ["kern", "ccmp", "locl", "mark"]
        options.drop_tables += ["meta"]
        wanted = {c for c in text if ("\u0900" <= c <= "\u097f") == hindi}
        cut = subset.Subsetter(options)
        cut.populate(text="".join(wanted))
        cut.subset(font)
        if not hindi:
            for record in font["name"].names:
                if record.nameID in (1, 3, 4, 6):
                    record.string = str(record).replace("IBM Plex Mono", family).replace("IBMPlexMono", family.replace(" ", ""))
        name = f"{family.replace(' ', '')}-{weight}{'i' if style == 'italic' else ''}.woff2"
        font.flavor = "woff2"
        font.save(into / name)
        css += (
            f"@font-face {{ font-family: '{family}'; font-weight: {weight}; font-style: {style}; font-display: swap;"
            f" src: url('{{{{ resource \"fonts/{name}\" }}}}') format('woff2'); }}\n"
        )
    return css


# ---- pictures


def polygons(draw, shape, k, x, y, ink, ground):
    """The larger first: a hole is painted over with the ground, and what lies in it comes after."""
    for p in sorted(getattr(shape, "geoms", [shape]), key=lambda p: -p.envelope.area):
        draw.polygon([(x + a * k, y + b * k) for a, b in p.exterior.coords], fill=ink)
        for hole in p.interiors:
            draw.polygon([(x + a * k, y + b * k) for a, b in hole.coords], fill=ground)


def icon():
    """The wheel's smallest drawing, dark on a light tab and light on a dark one."""
    dusk, day = theme.load("dusk"), theme.load("day")
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="-50 -50 100 100">'
        f"<style>g{{fill:{day['text']}}}@media (prefers-color-scheme:dark){{g{{fill:{dusk['text']}}}}}</style>"
        f"<g>{art.wheel_body(16)}</g></svg>"
    )


def icon_png(size=32):
    p, s = theme.load("dusk"), size * 8
    image = Image.new("RGB", (s, s), p["ground"])
    polygons(ImageDraw.Draw(image), shapes.wheel(16), s / 108, s / 2, s / 2, p["text"], p["ground"])
    return image.resize((size, size), Image.LANCZOS)


def social():
    """1200 by 630: the wheel, the word and what saarthi is, between two borders."""
    p, z = theme.load("dusk"), 2
    w, h = 1200, 630
    image = Image.new("RGB", (w * z, h * z), p["ground"])
    draw = ImageDraw.Draw(image)
    polygons(draw, shapes.wheel(600), 3.6 * z, 300 * z, h / 2 * z, p["text"], p["ground"])
    x0, y0, x1, y1 = art.BW.bounds
    k = 130 / (y1 - y0) * z
    polygons(draw, art.BW, k, 560 * z - x0 * k, 170 * z - y0 * k, p["text"], p["ground"])
    font = ImageFont.truetype(PLEX / "IBMPlexMono-Regular.ttf", 30 * z)
    for i, (line, role) in enumerate((("a command centre", "text"), ("for coding agents", "text"), ("", ""), ("the guide", "text-soft"))):
        draw.text((560 * z, (350 + 44 * i) * z), line, font=font, fill=p.get(role))
    return image.resize((w, h), Image.LANCZOS)


def write(book):
    """All of it into the copy of docs/guide that mdBook is about to read."""
    look, src = book / "theme", book / "src"
    (look / "css/variables.css").write_text(tokens() + shapes_css())
    index = look / "index.hbs"
    index.write_text(index.read_text().replace("<!-- LIT -->", lit()))
    shown = "".join(p.read_text() for p in (*src.rglob("*.md"), *look.rglob("*.css"), *look.glob("*.hbs")))
    css = fonts(look / "fonts", shown)
    (look / "fonts/fonts.css").write_text(css)
    licence = (ANEK / "OFL.txt").read_text()
    (look / "fonts/OFL-Anek.txt").write_text(licence)
    plex = 'Copyright © 2017 IBM Corp. with Reserved Font Name "Plex"\n'
    (look / "fonts/OFL-Plex.txt").write_text(plex + licence[licence.index("\n") :])
    (look / "favicon.svg").write_text(icon())
    icon_png().save(look / "favicon.png")
    social().save(src / "social.png", optimize=True)
