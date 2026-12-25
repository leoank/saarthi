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
    scripts, and paper in day's ink."""
    css = (ROOT / "design/tokens.css").read_text()
    block = {name: re.search(rf'\[data-theme="{name}"\] {{(.*?)}}', css, re.S)[1] for name in theme.THEMES}
    css = re.sub(r'\[data-theme="(\w+)"\]', r'[data-theme="\1"], .\1', css)
    return (
        css
        + f"html:not(.js) {{{block['dusk']}}}\n@media (prefers-color-scheme: light) {{ html:not(.js) {{{block['day']}}} }}\n"
        + f"@media print {{ html:root {{{block['day']}  --theme-ground: #ffffff;\n}} }}\n"
    )


def polygons(draw, shape, k, x, y, ink, ground):
    """The larger first: a hole is painted over with the ground, and what lies in it comes after."""
    for p in sorted(getattr(shape, "geoms", [shape]), key=lambda p: -p.envelope.area):
        draw.polygon([(x + a * k, y + b * k) for a, b in p.exterior.coords], fill=ink)
        for hole in p.interiors:
            draw.polygon([(x + a * k, y + b * k) for a, b in hole.coords], fill=ground)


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
    index.write_text(index.read_text().replace("<!-- LIT -->", web.lit()))
    shown = "".join(p.read_text() for p in (*src.rglob("*.md"), *look.rglob("*.css"), *look.glob("*.hbs")))
    (look / "fonts").mkdir()
    css = ""
    for name, (*what, data) in web.fonts(shown).items():
        (look / "fonts" / name).write_bytes(data)
        css += web.face(name, *what, f'{{{{ resource "fonts/{name}" }}}}')
    (look / "fonts/fonts.css").write_text(css)
    for name, text in web.licences().items():
        (look / "fonts" / name).write_text(text)
    (look / "favicon.svg").write_text(web.icon())
    icon_png().save(look / "favicon.png")
    social().save(src / "social.png", optimize=True)
