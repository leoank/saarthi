"""What the web pages take of the drawings: masks, seals, the icon and the fonts.

`run` compares design/web with what is drawn here, and writes it with --write: the hub is built without this Python, so its
files are kept. page.css there is written by hand. The guide draws its own when it is built (docs/guide/drawn.py)."""

import base64
import io
import os
import re
from pathlib import Path

import art
import badges
import seals
import shapes
import theme
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from shapely.geometry import Point, Polygon

ROOT = Path(__file__).resolve().parents[2]
WEB = ROOT / "design/web"
ANEK = ROOT / "design/tools/fonts"
PLEX = Path(os.environ["IBM_PLEX"]) / "share/fonts/truetype"


# ---- shapes, each an SVG file


def file(width, height, body, box=None):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width:g}" height="{height:g}" '
        f'viewBox="{box or f"0 0 {width:g} {height:g}"}" preserveAspectRatio="none">{body}</svg>'
    )


def leaves(at, width, height):
    """Leaves as a mask: (middle x, middle y, height, degrees). The rib is cut out, as the ground shows through it."""
    body = "".join(art.leaf(x, y, h, "#fff", "#000", rot=r, vw=0.08) for x, y, h, r in at)
    return file(width, height, f'<mask id="m">{body}</mask><path d="M0 0H{width}V{height}H0Z" mask="url(#m)"/>')


def sign(kind):
    p = dict.fromkeys(("attention", "attention-edge", "text-soft", "bad"), "#fff") | {"attention-vein": "#000"}
    return file(16, 16, f'<mask id="m">{art.mark(kind, 8, 8, p)}</mask><path d="M0 0H16V16H0Z" mask="url(#m)"/>')


def masks():
    """By the name that page.css knows them by. A border's tile is seven leaves, one of each colour."""
    pitch = 72 / 7
    x0, y0, x1, y1 = art.BW.bounds
    word = f'<path fill-rule="evenodd" d="{shapes.geom_d(art.BW, 1, -x0, -y0)}"/>'
    return {
        "leaves": leaves([(pitch * (i + 0.5), 6, 9.4, -90) for i in range(7)], 72, 12),
        "leaves-down": leaves([(6, pitch * (i + 0.5), 9.4, 0) for i in range(7)], 12, 72),
        "turn": leaves([(6, 5.6, 9.4, 0), (6, 14.6, 7, 0)], 12, 22),
        "wheel": file(100, 100, art.wheel_body(48), "-50 -50 100 100"),
        "wheel-small": file(100, 100, art.wheel_body(16), "-50 -50 100 100"),
        "saarthi": file(x1 - x0, y1 - y0, word),
        "sign-note": sign("ready"),
        "sign-needs": sign("needs"),
        "sign-fail": sign("fail"),
    }


def looks():
    """Each theme as a small page of its own, to choose it by: the border, the headline, a few lines."""
    made = {}
    for name in theme.THEMES:
        p = theme.load(name)
        band = "".join(art.leaf(12 + 9.6 * (i + 0.5), 8, 8.8, p["leaves"][i % 7], p["ground"], rot=-90, vw=0.08) for i in range(18))
        x0, y0, x1, y1 = art.BW.bounds
        word = f'<path transform="translate(16 27) scale(.62)" fill-rule="evenodd" fill="{p["text"]}" d="{shapes.geom_d(art.BW, 1, -x0, -y0)}"/>'
        tile = "".join(f'<rect x="{x}" y="3.5" width="9" height="9" fill="{p["ground"]}" stroke="{p["rule-strong"]}"/>' + art.diamond(x + 4.5, 8, 2.6, 2.6, p["corner"]) for x in (2.5, 184.5))
        row = lambda y, w, c, x=16: f'<path d="M{x} {y}h{w}" stroke="{c}" stroke-width="3"/>'
        made[f"look-{name}"] = file(
            196, 112,
            f'<rect width="196" height="112" fill="{p["ground"]}"/><rect width="196" height="8" fill="{p["shade"]}"/>{band}{tile}{word}'
            f'<path d="M64 28.5H180" stroke="{p["rule"]}"/>' + row(60, 60, p["text"]) + row(70, 92, p["text-soft"]) + row(88, 44, p["attention"]) + row(98, 76, p["text-dim"])
            + row(60, 22, p["run"], 158) + f'<rect x=".5" y=".5" width="195" height="111" fill="none" stroke="{p["rule-strong"]}"/>',
        )  # fmt: skip
    return made


def url_of(name, data):
    """A file inside a style sheet, for a page that opens from a disk: a mask from a file of its own does not load there."""
    kind = "image/svg+xml" if name.endswith(".svg") else "font/woff2"
    return f'url("data:{kind};base64,{base64.b64encode(data).decode()}")'


def lit():
    """The one lit leaf, for a 24 px box, in the theme's colours."""
    p = {"place": "var(--theme-place)", "place-vein": "var(--theme-place-vein)", "place-edge": "var(--theme-place-edge)"}
    return art.mark("here", 12, 12, p, s=16)


def icon():
    """The wheel's smallest drawing, dark on a light tab and light on a dark one."""
    dusk, day = theme.load("dusk"), theme.load("day")
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="-50 -50 100 100">'
        f"<style>g{{fill:{day['text']}}}@media (prefers-color-scheme:dark){{g{{fill:{dusk['text']}}}}}</style>"
        f"<g>{art.wheel_body(16)}</g></svg>"
    )


def mark():
    """The wheel as a picture of its own, for a page that is not ours: the README."""
    return icon().replace(art.wheel_body(16), art.wheel_body(48))


def lighter(drawn, body):
    """The same dots in a tenth of the letters: those that the figure cuts away left out, the others as a line's round ends."""
    body = Polygon([(q[0], q[1]) for q in body]).buffer(3)

    def again(found):
        r = float(re.search(r"a([\d.]+)", found[2])[1])
        at = [(float(x) + r, float(y)) for x, y in re.findall(r"M(\S+) ([-\d.]+)a", found[2])]
        ends = "".join(f"M{shapes.f(x)} {shapes.f(y)}h0" for x, y in at if body.contains(Point(x, y)))
        return f'<path stroke="{found[1]}" stroke-width="{2 * r:g}" d="{ends}"/>' if ends else ""

    return re.sub(r'<path fill="([^"]*)" d="(M[^"]*a[^"]*)"/>', again, drawn)


def sprite():
    """The lit leaf, the wheel without its rim, and what stands on the seals: every class's objects, large (28 to 96 px) and small (`-s`, under 28), and the
    seven strokes, in the stone's four tones: --stone-ground, -shade, -figure and -edge, a person in --badge-ink. A page puts tile,
    object and strokes together: `badge` in crates/hub/src/admin/app.js."""
    out = f'<symbol id="leaf" viewBox="0 0 24 24">{lit()}</symbol>'
    out += f'<symbol id="spokes" viewBox="-50 -50 100 100" overflow="visible">{art.spokes_body(48)}</symbol>'  # for a rim that is a dial
    for kind, objects in badges.OBJECTS.items():
        for name, make in objects.items():
            for small, tail in ((False, ""), (True, "-s")):
                drawn = make(small)
                figure = {**seals.FIG, **badges.THINGS}.get(name)
                if figure and not small:
                    drawn = lighter(drawn, figure["body"]).replace("<g clip-path", '<g class="tone" stroke-linecap="round" clip-path')
                drawn = re.sub(r"\bs\d+\b", f"clip-{name}", drawn)
                out += f'<symbol id="{kind}-{name}{tail}" viewBox="0 0 64 64">{drawn}</symbol>'
    for i, d in enumerate(seals.STROKE):
        out += (
            f'<symbol id="stroke-{i}" viewBox="0 0 6 8" overflow="visible"><path d="{d}" fill="none" stroke="var(--stone-edge)" '
            'stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></symbol>'
        )
    return f'<svg width="0" height="0" class="sprite" aria-hidden="true">{out}</svg>\n'


# ---- fonts


def fonts(text, sans=False):
    """{file name: (family, weight, style, bytes)}: Plex Mono and Anek cut to `text`, and Plex Sans for a page of prose.
    Plex's name is reserved for the whole font, so the cut one has another."""
    text += "".join(map(chr, range(0x20, 0x7F)))
    made = {}
    for path, family, weight, style in (
        (PLEX / "IBMPlexMono-Regular.ttf", "Saarthi Mono", 400, "normal"),
        (PLEX / "IBMPlexMono-SemiBold.ttf", "Saarthi Mono", 600, "normal"),
        *(
            (
                (PLEX / "IBMPlexSans-Regular.ttf", "Saarthi Sans", 400, "normal"),
                (PLEX / "IBMPlexSans-SemiBold.ttf", "Saarthi Sans", 600, "normal"),
                (PLEX / "IBMPlexSans-Italic.ttf", "Saarthi Sans", 400, "italic"),
            )
            if sans
            else ()
        ),
        (ANEK / "AnekDevanagari.woff2", "Anek Devanagari", 600, "normal"),
    ):
        font = TTFont(path, recalcTimestamp=False)
        hindi = "fvar" in font
        if hindi:
            font = instancer.instantiateVariableFont(font, {"wght": 600, "wdth": 92})
        options = subset.Options()
        options.name_IDs = [0, 1, 2, 3, 4, 5, 6, 13, 14]
        if not hindi:
            options.layout_features = ["kern", "ccmp", "locl", "mark"]
        options.drop_tables += ["meta"]
        cut = subset.Subsetter(options)
        cut.populate(text="".join(c for c in set(text) if ("\u0900" <= c <= "\u097f") == hindi))
        cut.subset(font)
        if not hindi:
            for record in font["name"].names:
                if record.nameID in (1, 3, 4, 6):
                    record.string = re.sub(r"IBM ?Plex ?(Mono|Sans)", r"Saarthi \1", str(record))
        font.flavor = "woff2"
        data = io.BytesIO()
        font.save(data)
        name = f"{family.replace(' ', '')}-{weight}{'i' if style == 'italic' else ''}.woff2"
        made[name] = (family, weight, style, data.getvalue())
    return made


def licences():
    anek = (ANEK / "OFL.txt").read_text()
    plex = 'Copyright © 2017 IBM Corp. with Reserved Font Name "Plex"\n'
    return {"OFL-Anek.txt": anek, "OFL-Plex.txt": plex + anek[anek.index("\n") :]}


def face(name, family, weight, style, at):
    return (
        f"@font-face {{ font-family: '{family}'; font-weight: {weight}; font-style: {style}; font-display: swap;"
        f" src: url('{at}') format('woff2'); }}\n"
    )


# ---- the hub's copies


def kept():
    """{path under design/web: bytes}."""
    from content import HI

    text = "".join(word for word, _ in HI.values()) + re.sub("[^\u0900-\u097f]", "", (WEB / "page.css").read_text())
    latin = "".join(map(chr, range(0xA0, 0x180))) + "–—‘’“”…←→↑↓−✓"  # names, a policy's text and what the page says
    cut = fonts(text + latin)
    css = "/* Written by `nix run .#design -- web --write`. */\n"
    css += "".join(face(n, *f[:3], f"/{n}") for n, f in cut.items())
    css += ":root {\n" + "".join(f"  --{n}: url('/{n}.svg');\n" for n in masks()) + "}\n"
    made = {f"{n}.svg": svg.encode() for n, svg in masks().items()}
    made |= {f"{n}.svg": svg.encode() for n, svg in looks().items()}
    made |= {"icon.svg": icon().encode(), "mark.svg": mark().encode(), "sprite.svg": sprite().encode(), "drawn.css": css.encode()}
    made |= {n: f[3] for n, f in cut.items()} | {n: t.encode() for n, t in licences().items()}
    return made


def run(write=False):
    wrong = 0
    for name, data in kept().items():
        at = WEB / name
        if at.exists() and at.read_bytes() == data:
            continue
        if write:
            at.write_bytes(data)
            print(f"wrote {at.relative_to(ROOT)}, {len(data) // 1024 or 1} KB")
        else:
            wrong += 1
            print(f"FAIL {at.relative_to(ROOT)} is not what is drawn: nix run .#design -- web --write")
    if not write and not wrong:
        print("ok   design/web is what is drawn")
    return wrong
