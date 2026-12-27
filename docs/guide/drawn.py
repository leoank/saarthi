"""What the guide's theme takes from the design (docs/design/README.md): the colours, the mark, the border's leaves and the
signs as CSS, the fonts cut to what the guide shows, the icon and the social picture. Drawn by design/tools, so that nothing
here can differ from the app."""

import re
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "design/tools"))
import art  # noqa: E402
import shapes  # noqa: E402
import theme  # noqa: E402
import web  # noqa: E402


def tokens():
    """design/tokens.css with mdBook's class for a theme beside the attribute, the system's choice for a reader without
    scripts, and day's ink on paper where no script makes the pages (theme/press.js)."""
    css = (ROOT / "design/tokens.css").read_text()
    block = {name: re.search(rf'\[data-theme="{name}"\] {{(.*?)}}', css, re.S)[1] for name in theme.THEMES}
    css = re.sub(r'\[data-theme="(\w+)"\]', r'[data-theme="\1"], .\1', css)
    return (
        css
        + f"html:not(.js) {{{block['dusk']}}}\n@media (prefers-color-scheme: light) {{ html:not(.js) {{{block['day']}}} }}\n"
        + f"@media print {{ html:not(.press) {{{block['day']}  --theme-ground: #ffffff;\n}} }}\n"
    )


def polygons(draw, shape, k, x, y, ink, ground):
    """The larger first: a hole is painted over with the ground, and what lies in it comes after."""
    for p in sorted(getattr(shape, "geoms", [shape]), key=lambda p: -p.envelope.area):
        draw.polygon([(x + a * k, y + b * k) for a, b in p.exterior.coords], fill=ink)
        for hole in p.interiors:
            draw.polygon([(x + a * k, y + b * k) for a, b in hole.coords], fill=ground)


def icon_png(size=32):
    """The tab's wheel for a browser that takes no SVG, in an ink that is read on a light tab and on a dark one."""
    s = size * 8
    mask = Image.new("L", (s, s), 0)
    polygons(ImageDraw.Draw(mask), shapes.wheel(16), s / 100, s / 2, s / 2, 255, 0)
    image = Image.new("RGBA", (size, size), theme.load("dusk")["text-dim"])
    image.putalpha(mask.resize((size, size), Image.LANCZOS))
    return image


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
    font = ImageFont.truetype(web.PLEX / "IBMPlexMono-Regular.ttf", 30 * z)
    for i, (line, role) in enumerate((("a command centre", "text"), ("for coding agents", "text"), ("", ""), ("the guide", "text-soft"))):
        draw.text((560 * z, (350 + 44 * i) * z), line, font=font, fill=p.get(role))
    return image.resize((w, h), Image.LANCZOS)


def write(book):
    """All of it into the copy of docs/guide that mdBook is about to read."""
    look, src = book / "theme", book / "src"
    masks = "".join(f"  --{name}: {web.url_of('.svg', svg.encode())};\n" for name, svg in web.masks().items())
    page = (web.WEB / "page.css").read_text()
    (look / "css/variables.css").write_text(f"{tokens()}:root {{\n{masks}}}\n{page}")
    index = look / "index.hbs"
    wheel = f'<svg viewBox="-50 -50 100 100"><path fill-rule="evenodd" d="{shapes.geom_d(shapes.wheel(600).simplify(0.005))}"/></svg>'
    x0, y0, x1, y1 = art.BW.bounds
    box, path = f"{x0:g} {y0:g} {x1 - x0:g} {y1 - y0:g}", shapes.geom_d(art.BW)
    word = f'<svg class="word" role="img" aria-label="saarthi" viewBox="{box}"><path fill-rule="evenodd" d="{path}"/></svg>'
    index.write_text(index.read_text().replace("<!-- LIT -->", web.lit()).replace("<!-- WHEEL -->", wheel).replace("<!-- WORD -->", word).replace("<!-- LEAF -->", art.LEAF))
    shown = "".join(p.read_text() for p in (*src.rglob("*.md"), *look.rglob("*.css"), *look.glob("*.hbs")))
    (look / "fonts").mkdir()
    css = ""
    for name, (*what, data) in web.fonts(shown, sans=True).items():
        (look / "fonts" / name).write_bytes(data)
        css += web.face(name, *what, f'{{{{ resource "fonts/{name}" }}}}')
    (look / "fonts/fonts.css").write_text(css)
    for name, text in web.licences().items():
        (look / "fonts" / name).write_text(text)
    (look / "favicon.svg").write_text(web.icon())
    icon_png().save(look / "favicon.png")
    social().save(src / "social.png", optimize=True)
