"""The pictures of docs/design, small enough for git. The four of rounds 1 to 4 and the four of 5 and 6 are not made here:
they were cut from those rounds' galleries once."""

import io

import admin
import art
import built
import phone
import seals
import shapes
import theme
from browser import Browser
from chrome import HERE, OUT, page, shot
from content import HI
from grid import FRAMED, S
from parts import band, head, niche, tile, turn
from PIL import Image
from views import FILTERS, VIEWS, states

IMG = HERE.parents[1] / "docs/design/img"
GAP = 24


def keep(name, picture, quality=82):
    data = io.BytesIO()
    picture.convert("RGB").save(data, "WEBP", quality=quality, method=6)
    (IMG / f"{name}.webp").write_bytes(data.getvalue())
    print(f"{name}.webp {picture.size[0]}x{picture.size[1]} {len(data.getvalue()) // 1024} KB")


def draw(name, body, width, height, scale=1.5, css=""):
    path = shot(page(body, "body{background:#050505}" + css), OUT / "picture.png", width, height, scale)
    keep(name, Image.open(path))


def beside(sources, height, width=412):
    """Screens side by side, cut at one height."""
    cells = "".join(f'<div style="height:{height}px;overflow:hidden">{s}</div>' for s in sources)
    return f'<div style="display:flex;gap:{GAP}px">{cells}</div>', len(sources) * (width + GAP) - GAP, height


def label(s, x, y, text, to="l", c="text-dim"):
    s.text(x, y, (text, c), to=to, size=12)


def guides(p):
    """The top of the inbox with the guides drawn over it, and beside it what each is for."""
    h = 420

    marks = "".join(f'<i style="left:{x}px;top:0;width:1px;height:{h}px;background:{p["place"]}"></i>' for x in FRAMED.values())
    over = f'<div class="scr" style="position:absolute;left:0;top:0;width:412px;height:{h}px">{marks}</div>'
    says = (
        ("20", "margin: rules and headlines begin"),
        ("40", "signs: the centre of leaf, wheel, icon"),
        ("72", "text: titles, words, seals"),
        ("206", "the middle"),
        ("392", "right: figures, ages, arrows end"),
    )
    t = S(p, h, w=400)
    for i, (x, what) in enumerate(says):
        t.text(20, 40 + 28 * i, (x.rjust(3), "text", "b"), ("  " + what, "text-soft"))
    for i, (d, what) in enumerate(
        (
            (20, "from line to line; 24 to the third"),
            (28, "from row to row"),
            (52, "from a row to the next rule"),
            (40, "from a headline to its first row"),
        )
    ):
        t.text(20, 208 + 28 * i, (str(d).rjust(3), "text", "b"), ("  " + what, "text-soft"))

    top = f'<div style="position:relative;height:{h}px;overflow:hidden">{phone.inbox(p).html()}{over}</div>'
    draw("guides", f'<div style="display:flex;gap:{GAP}px">{top}{t.html()}</div>', 412 + GAP + 400, h, 2)


def headline(p):
    """Right, and round 6's fault: भ and थ have a gap in their own headline, and a line over it makes other letters of them."""
    s = S(p, 168, w=836, guides=dict(FRAMED, R=816))
    for x0, over, say in ((20, False, "the rule stops at the word"), (436, True, "wrong: the rule runs over it")):
        head(s, 64, "load", "", "off", x0=x0, x1=x0 + 380)
        if over:
            y, thick, left, right = s.deva(HI["load"][0], s.g["T"] if x0 == 20 else x0, 64, 20 / 0.638, "text-soft")
            s.rect(left, y, right - left, 1.5, "text-soft")
        label(s, x0, 120, say)
    draw("headline", s.html(), 836, 168, 2)


def sheet_of_seals(p):
    s = S(p, 268, w=836)
    for i, name in enumerate(seals.MINE):
        x = 20 + i * 102
        s.add(seals.seal(name, 80, p, x, 20))
        s.add(seals.seal(name, 24, p, x, 112))
        s.add(seals.seal(name, 18, p, x + 36, 115))
        label(s, x, 156, name)
    taken = []
    for i, name in enumerate(("orchard", "lantern", "cobalt", "juniper", "saddle", "thimble", "quarry", "meadow")):
        given = seals.from_name(name, taken)
        taken.append(given)
        seals.MINE[name] = given
        s.add(seals.seal(name, 48, p, 20 + i * 102, 184))
        del seals.MINE[name]
        label(s, 20 + i * 102, 252, name)
    draw("seals", s.html(), 836, 268, 2)


def ornament(p):
    s = S(p, 340, w=836)
    x = 20
    for size in (16, 24, 48, 96, 192):
        body = f'<g fill="{p["text"]}">{art.wheel_body(shapes.cut(size))}</g>'
        s.add(art.svg(size, size, body, x, 212 - size, vb="-50 -50 100 100"))
        label(s, x, 236, str(size))
        x += size + 24
    s.add(art.dial(80, 0.38, p, x, 132))
    label(s, x, 236, "the rim as a dial")
    art_x = 660
    for i, (kind, what) in enumerate(
        (("needs", "waits for you"), ("run", "works"), ("ready", "is done"), ("fail", "failed"), ("here", "your place"))
    ):
        s.sign(kind, 48 + 40 * i, x=art_x)
        s.text(art_x + 32, 48 + 40 * i, (what, "text-soft"))
    band(s, 280, 28, 388, 36, lit=13)
    for end in (20, 396):
        tile(s, end, 280)
    turn(s, 20, 280)
    turn(s, 396, 280)
    label(s, 20, 324, "36 leaves, the lit one at your place; corners that end")
    s.g = dict(FRAMED, M=476)
    niche(s, 288)
    s.sign("needs", 293, x=500)
    label(s, 548, 292, "the niche, only where Claude asks")
    draw("ornament", s.html(), 836, 340, 2)


def built_hub():
    """The hub's page itself, and the sheets of its badges and buttons."""
    admin.run()
    at = OUT / "sheet.html"
    with Browser() as b:

        def take(name, url, width, height, scale, light=False):
            b.view(width, height, scale, light)
            b.open(f"file://{url}")
            b.ask("await new Promise((r) => setTimeout(r, 300))")
            keep(name, Image.open(b.shot(OUT / "picture.png")))

        take("hub", f"{OUT}/admin.html#/overview", 1280, 728, 1.2)
        take("hub-day", f"{OUT}/admin.html#/nodes", 1280, 728, 1, light=True)
        for name, body, width, height in (("badges", built.sets(sizes=(48,), notebooks=1), 580, 380), ("buttons", built.buttons(), 1290, 580)):
            at.write_text(built.sheet(body, "dusk"))
            take(name, at, width, height, 1.5 if name == "badges" else 1.2)


def themes():
    body, w, h = beside([phone.inbox(theme.load(n)).html() for n in theme.THEMES], 500)
    draw("themes", body, w, h, 1.2)


def run():
    p = theme.DUSK
    IMG.mkdir(parents=True, exist_ok=True)
    draw("phone", *beside([phone.inbox(p).html(), phone.session(p).html(), phone.machines(p).html()], 916))
    draw("phone-pages", *beside([phone.about(p).html(), phone.machine(p).html(), phone.new_sheet(p)[0]], 1196))
    themes()
    built_hub()
    draw("prompt", *beside([phone.foot(p, q).html() for q in ("at rest", "typing", "while it works")], 272))
    draw("icons", phone.icon_sheet(p).html(), 1236, 560, 1)
    draw("states", FILTERS + '<div style="display:flex">' + "".join(states(p, v) for _, v in VIEWS) + "</div>", 412 * len(VIEWS), 324, 1)
    guides(p)
    headline(p)
    sheet_of_seals(p)
    ornament(p)
    for name in ("agents", "session"):
        made = OUT / f"tui-{name}.png"
        if made.exists():
            keep(
                f"terminal-{name}",
                Image.open(made).resize((1300, 1300 * Image.open(made).size[1] // Image.open(made).size[0]), Image.LANCZOS),
            )
        else:
            print(f"no {made}: run `tui` first, with kitty on PATH")
    print(f"{sum(f.stat().st_size for f in IMG.iterdir()) / 1e6:.2f} MB of 1.5 in {IMG}")
    return 0
