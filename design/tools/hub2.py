"""The hub's page, second round: the real page of crates/hub/src/admin with what is proposed drawn over it (hub2.css, hub2.js,
badges.py), and the gallery that shows it beside the first version. Nothing of it is in crates/hub.

`page` gives one page as it opens from a disk: which view, whose answers it wears, and what is open in it."""

import json
import re

import admin
import art
import badges
import seals
import shapes
import theme
import web
from chrome import HERE, OUT

SLUG = lambda s: s.replace(" ", "-")
GALLERY = HERE.parent / "gallery-hub2/hub-round-2.html"


def looks():
    """Each theme as a small page of its own: the border, the headline, a row."""
    made = {}
    for name in theme.THEMES:
        p = theme.load(name)
        band = "".join(art.leaf(12 + 9.6 * (i + 0.5), 8, 8.8, p["leaves"][i % 7], p["ground"], rot=-90, vw=0.08) for i in range(18))
        x0, y0, x1, y1 = art.BW.bounds
        word = f'<path transform="translate(16 27) scale(.62)" fill-rule="evenodd" fill="{p["text"]}" d="{shapes.geom_d(art.BW, 1, -x0, -y0)}"/>'
        tile = "".join(f'<rect x="{x}" y="3.5" width="9" height="9" fill="{p["ground"]}" stroke="{p["rule-strong"]}"/>' + art.diamond(x + 4.5, 8, 2.6, 2.6, p["corner"]) for x in (2.5, 184.5))
        row = lambda y, w, c, x=16: f'<path d="M{x} {y}h{w}" stroke="{c}" stroke-width="3"/>'
        made[name] = art.svg(
            196, 112,
            f'<rect width="196" height="112" fill="{p["ground"]}"/><rect width="196" height="8" fill="{p["shade"]}"/>{band}{tile}{word}'
            f'<path d="M64 28.5H180" stroke="{p["rule"]}"/>' + row(60, 60, p["text"]) + row(70, 92, p["text-soft"]) + row(88, 44, p["attention"]) + row(98, 76, p["text-dim"])
            + row(60, 22, p["run"], 158) + f'<rect x=".5" y=".5" width="195" height="111" fill="none" stroke="{p["rule-strong"]}"/>',
        )  # fmt: skip
    return made


def given():
    """Every name's badge, by the rule and in the order in which the hub knows them."""
    known = [n["name"] for n in admin.answers()["/api/activity"]["nodes"]]
    machines = badges.given([*known, "magpie"], badges.FIGURES)
    kinds = {"phone": "phone", "tomas-phone": "phone", "old-phone": "phone", "desk": "terminal", "ines-tui": "terminal", "review-bot": "app"}
    painted = badges.given(list(kinds), badges.PATTERNS)
    return {
        "machine": {n: v for n, v in machines.items()},
        "person": {n: (SLUG(f), s) for n, (f, s) in badges.given(["maya", "tomas", "ines", "ravi"], badges.POSES).items()},
        "client": {n: (kinds[n], s, f) for n, (f, s) in painted.items()},
        "account": {n: (f, "ash") for n, (f, _) in badges.given(["work", "personal", "trial"], badges.MARKS).items()},
    }


def strokes(names):
    return {n: seals.from_name(n)[2] for n in names}


def sets():
    stones = badges.STONES
    return [
        ["machines: animals only, on a square seal", "machine", badges.FIGURES, stones],
        ["people: one body in eight poses, in a roundel", "person", [SLUG(n) for n in badges.POSES], stones],
        ["clients: the thing itself, its face painted by the name", "client", ["phone-scale", "phone-rings", "terminal-teeth", "terminal-water", "web-check", "web-eyes", "app-grain", "app-reed"], stones],
        ["accounts: a punched coin, without a colour", "account", list(badges.MARKS), ["ash"]],
        ["a notebook: palm leaves on a cord, one for all", "notebook", ["leaves"], ["sand"]],
    ]  # fmt: skip


KINDS = [
    ["machine", "bull", "moss"], ["person", "runs", "clay"], ["client", "phone", "sea"], ["account", "sun", "ash"], ["machine", "crane", "clay"],
    ["notebook", "leaves", "sand"], ["person", "waves", "moss"], ["client", "terminal", "clay"], ["account", "hills", "ash"], ["machine", "hare", "sea"],
    ["person", "rests", "sea"], ["client", "web", "moss"], ["client", "app", "clay"], ["machine", "fish", "moss"], ["person", "climbs", "clay"], ["account", "well", "ash"],
]  # fmt: skip


def base(new):
    """The page as text with a place for HUB2. `new` is the second round's, else ef60613's."""
    html = admin.html()

    def put(old, by, n=1):
        nonlocal html
        assert html.count(old) == n, (old, html.count(old))
        html = html.replace(old, by)

    put('<html lang="en">', "<html lang=\"en\" __ATTRS__>\n<script>const HUB2 = __HUB2__;</script>")
    if new:  # a sheet has no page's parts
        put('const menu = $("themes"), pages', 'if (HUB2.sheet) return;\n    const menu = $("themes"), pages')
    put("return localStorage.getItem(key);", "return { 'saarthi-theme': HUB2.theme }[key] || null;")
    put("localStorage.setItem(key, value);", "")
    put('location.hash.replace(/^#\\/?/, "")', "HUB2.view")
    put("}, 30000);", "}, 1e9);")
    put("  if (v !== shown) {", "  HUB2.shown = v;\n  if (v !== shown) {")
    put('seals = JSON.parse(localStorage.getItem("saarthi-seals")) || {};', "")
    put('localStorage.setItem("saarthi-seals", JSON.stringify(seals));', "")
    put("  act(load);\n}\n\nstart();", "  act(load);\n}\n__NEW__\nif (!HUB2.sheet) start();" if new else "  act(load);\n}\n\nstart();")
    if not new:
        # its links as in a page that is not inside another
        return html + '<script>document.addEventListener("click",(e)=>{const a=e.target.closest(\'a[href^="#/"]\');if(a){e.preventDefault();HUB2.view=a.getAttribute("href").slice(2)||"overview";route()}})</script>'
    put('current.querySelector("span").getBoundingClientRect()', '(current.querySelector(".la") || current).getBoundingClientRect()')
    wheel = web.url_of("wheel.svg", web.file(100, 100, art.wheel_body(16), "-50 -50 100 100").encode())
    put("</style>", (HERE / "hub2.css").read_text() + f":root {{ --wheel-small: {wheel}; }}</style>")
    names = given()
    data = dict(GIVEN=names, STROKES_OF=strokes(names["machine"]), LOOKS=looks(), SETS=sets(), KINDS=KINDS)
    code = "".join(f"const {k} = {json.dumps(v)};\n" for k, v in data.items()) + (HERE / "hub2.js").read_text().replace('"use strict";\n', "", 1)
    put("__NEW__", code.replace("</script", "<\\/script"))
    return html.replace("<!-- The hub adds design/web/sprite.svg here: the leaf and the seals. -->", badges.sprite())


def page(new=True, **how):
    how = {"view": "overview", "theme": "dusk", "side": "line", "btn": "ground"} | how
    return base(new).replace("__ATTRS__", f'data-side="{how["side"]}" data-btn="{how["btn"]}"').replace("__HUB2__", json.dumps(how))


def run():
    import hub2_gallery

    GALLERY.parent.mkdir(exist_ok=True)
    GALLERY.write_text(hub2_gallery.html(base(True), base(False)))
    print(GALLERY, f"{GALLERY.stat().st_size // 1024} KB")
    return 0
