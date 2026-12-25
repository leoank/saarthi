"""The hub's page as it is built, to look at in one file: the page itself with invented answers, live; every state of its two
forms of button; and what stands on the seals, class by class. `sheet` is the part that is no page of the hub's."""

import base64
import re

import admin
import badges
import seals
import web
from chrome import HERE, OUT

BUILT = HERE.parent / "gallery-hub2/hub-built.html"
STONES = sorted({m[1] for m in seals.MINE.values()})

CSS = """
:root{--g:#070606;--t:#e9e2d2;--s:#b3aea3;--d:#8d9693}
*{box-sizing:border-box}html{background:var(--g);color:var(--s);-webkit-text-size-adjust:none}
body{margin:0;padding:40px 28px 120px;font:400 15px/24px 'Saarthi Sans','Anek Devanagari',sans-serif}
main{max-width:1312px;margin:0 auto}
h1,h2,p b,li b,figcaption,.switch{font-family:'Saarthi Mono',monospace}
h1{color:var(--t);font-size:22px;line-height:32px;margin:0 0 12px}
h2{color:var(--t);font-size:20px;line-height:28px;margin:88px 0 12px;border-top:1px solid #575352;padding-top:20px}
p,li{max-width:76ch;margin:0 0 12px}ul{padding-left:24px;margin:0 0 12px}p b,li b{color:var(--t);font-size:14px}
figure{margin:24px 0 0;max-width:100%;overflow-x:auto}figcaption{font-size:13px;line-height:20px;margin:0 0 12px;color:var(--d)}
.row{display:flex;flex-wrap:wrap;gap:0 28px}
iframe{display:block;border:0;background:#121010}
.switch{display:flex;flex-wrap:wrap;gap:8px 32px;margin:20px 0;font-size:13px;color:var(--d)}
.switch button{font:inherit;color:var(--s);background:none;border:1px solid transparent;padding:4px 8px;cursor:pointer}
.switch button:hover{color:var(--t)}.switch button[aria-pressed=true]{color:var(--t);border-color:#575352}
"""

SHEET = """
body{max-width:none;padding:24px}
.states{width:auto}.states :is(th,td){height:68px;padding:0 12px 0 0;vertical-align:middle;white-space:nowrap}
.states th{height:40px}.states td:first-child{padding-right:20px}.states .btn.main{width:auto;margin:0}
.states .btn.row{margin:0}
.set{display:flex;gap:16px;margin-bottom:16px}.set>*{flex:none}.set+p{margin-top:40px}
.grey{filter:grayscale(1)}.blur{filter:grayscale(1) blur(1px)}
"""

JS = """
const BASE = document.getElementById('base').textContent.replaceAll('<\\\\/script', '<' + '/script');
const SHEETS = document.getElementById('sheets').textContent.split('<!--cut-->'); // what they share, then each
const fill = (i) => {
  const [what, theme, open] = [i.dataset.view, i.dataset.theme, i.dataset.open || ''];
  i.srcdoc = i.dataset.sheet
    ? SHEETS[0].replace('__THEME__', theme) + SHEETS[+i.dataset.sheet]
    : BASE.replace('__HUB__', JSON.stringify({ view: what, theme, open, list: i.dataset.list || 'every' }));
};
const near = new IntersectionObserver((all) => all.forEach((e) => { if (e.isIntersecting) { near.unobserve(e.target); fill(e.target); } }), { rootMargin: '1200px' });
document.querySelectorAll('iframe').forEach((f) => near.observe(f));
const live = document.getElementById('live');
for (const b of document.querySelectorAll('.switch button')) b.onclick = () => {
  const [k, v] = b.dataset.set.split('=');
  for (const o of document.querySelectorAll(`.switch [data-set^="${k}="]`)) o.setAttribute('aria-pressed', o === b);
  if (k === 'width') live.width = v; else live.dataset[k] = v;
  fill(live);
};
"""


def badge(kind, name, size, i=0, extra=""):
    """As `badge` in crates/hub/src/admin/app.js draws it."""
    small = size < 28
    stone = "ash" if kind == "account" else STONES[i % 8]
    strokes = [(i * 3 + 2 * k) % 7 for k in range(3)]
    return (
        f'<svg class="badge {"small" if small else ""} stone-{stone} {extra}" width="{size}" height="{size}" viewBox="0 0 64 64">'
        f'<rect class="tile" x="1" y="1" width="62" height="62" rx="{4 if small else 2.5}"/><use href="#{kind}-{name}{"-s" if small else ""}"/>'
        + ("" if small else "".join(f'<use href="#stroke-{k}" x="{9 + j * 9.5}" y="7" width="6" height="8"/>' for j, k in enumerate(strokes)))
        + "</svg>"
    )


def styles():
    """The page's own styles, with what a pointer and a keyboard do held still by a class."""
    css = re.search(r"<style>(.*?)</style>", admin.html(), re.S)[1]
    for state, held in ((":hover", ".on"), (":active", ".down"), (":focus-visible", ".focus")):
        css = css.replace(state, f":is({state}, {held})")
    return css + SHEET


def buttons():
    states = ("at rest", ""), ("pointed at", "on"), ("pressed", "down"), ("by the keyboard", "focus"), ("working", "works"), ("not allowed", "not")
    main = lambda t: f"<span>{t}</span>"
    rows = (
        ("the page's one act", "prompt main", main("add a client"), "adding"),
        ("a dialog's act", "prompt does", "make the token", "making"),
        ("a dialog's other", "prompt", "cancel", None),
        ("a question's yes", "prompt sure end", "revoke", "revoking"),
        ("in an open row", "", "rotate the token", "rotating"),
        ("in a table's row", "row", "new link", "making"),
        ("it cannot be undone", "end", "revoke", "revoking"),
    )

    def one(cls, text, during, state):
        if during is None and state in ("works", "not") or state == "not" and "sure" in cls:
            return ""
        busy, no = state == "works", state == "not"
        return f'<button type="button" class="btn {cls} {"" if busy or no else state}"{" aria-busy=true" if busy else ""}{" disabled" if no else ""}>{during if busy else text}</button>'

    head = "".join(f"<th>{t}</th>" for t, _ in states)
    body = "".join(f"<tr><td>{label}</td>" + "".join(f"<td>{one(cls, text, during, s)}</td>" for _, s in states) + "</tr>" for label, cls, text, during in rows)
    return f'<table class="states"><thead><tr><th></th>{head}</tr></thead><tbody>{body}</tbody></table>'


def sets(sizes=(80, 40, 20), notebooks=8, only=None):
    names = dict(machine="machines", person="people", client="clients", account="accounts, without a colour", notebook="notebooks")
    out = ""
    for kind, objects in badges.OBJECTS.items():
        if only and kind != only:
            continue
        many = list(objects) * (notebooks if kind == "notebook" else 1)
        out += f"<p>{names[kind]}</p>" + "".join(f'<div class="set">{"".join(badge(kind, n, size, i) for i, n in enumerate(many))}</div>' for size in sizes)
    return out


def letters():
    """The other answer for the clients, shown beside the one taken: one thing, a letter, and eight signs on its seal."""
    out = ""
    for size in (80, 40, 20):
        small, row = size < 28, ""
        for i, d in enumerate(badges.MARKS.values()):
            drawn = seals.figure(badges.THINGS["letter"] | dict(strokes=[]), 20 if small else 40, (badges.G, badges.D, badges.M, badges.E))
            drawn = re.sub(r"\bs\d+\b", f"letter-{i}-{size}", drawn)
            y, r = (32, 13) if small else (44, 9.5)
            sign = f'<circle cx="32" cy="{y}" r="{r}" fill="{badges.G}" stroke="{badges.E}" stroke-width="{2.2 if small else 1.3}"/><path transform="translate(32 {y}) scale({r / 17})" d="{d}" fill="none" stroke="{badges.E}" stroke-width="{3.4 if small else 2.4}"/>'
            row += badge("client", "", size, i).replace(f'<use href="#client-{"-s" if small else ""}"/>', drawn + sign)
        out += f'<div class="set">{row}</div>'
    return out


def kinds():
    """Every object once, the classes mixed, in one stone: told by the object alone."""
    left = {k: list(v) for k, v in badges.OBJECTS.items()}
    mixed = []
    while any(left.values()):
        mixed += [(k, v.pop(0)) for k, v in left.items() if v]
    line = lambda cls: f'<div class="set {cls}">{"".join(badge(k, n, 20) for k, n in mixed)}</div>'
    return line("") + line("grey") + line("blur")


def sheet(body, theme="__THEME__"):
    return f'<!doctype html><html lang="en" data-theme="{theme}"><meta charset="utf-8"><title>sheet</title><style>{styles()}</style>{web.sprite()}{body}</html>'


def base():
    """The page with its view, theme and open rows from HUB, for a frame that has no address or storage of its own."""
    page = admin.html()

    def put(old, new):
        nonlocal page
        assert page.count(old) == 1, (old, page.count(old))
        page = page.replace(old, new)

    put('<html lang="en">', '<html lang="en"><script>const HUB = __HUB__;</script>')
    put("return localStorage.getItem(key);", "return { 'saarthi-theme': HUB.theme, 'saarthi-list': HUB.list }[key] || null;")
    put("localStorage.setItem(key, value);", "")
    put('location.hash.replace(/^#\\/?/, "")', "HUB.view")
    put('JSON.parse(localStorage.getItem("saarthi-badges"))', "{}")
    put('localStorage.setItem("saarthi-badges", JSON.stringify(badges));', "")
    put("const opened = new Set();", "const opened = new Set(HUB.open ? HUB.open.split('+') : []);")
    return page + (
        "<script>document.addEventListener('click',(e)=>{const a=e.target.closest('a[href^=\"#\"]');if(!a)return;e.preventDefault();HUB.view=a.getAttribute('href').slice(2)||'overview';route()})</script>"
    )


def html():
    frame = lambda w, h, view="", theme="dusk", id_="", **more: (
        f'<iframe width="{w}" height="{h}" title="{view or "sheet"}" data-view="{view}" data-theme="{theme}"{f" id={id_}" if id_ else ""}'
        + "".join(f' data-{k}="{v}"' for k, v in more.items()) + "></iframe>"
    )  # fmt: skip
    fig = lambda caption, *a, **k: f"<figure><figcaption>{caption}</figcaption>{frame(*a, **k)}</figure>"
    group = lambda name, key, *of: f"<span>{name} " + "".join(f'<button type="button" data-set="{key}={v}" aria-pressed="{str(i == 0).lower()}">{t}</button>' for i, (t, v) in enumerate(of)) + "</span>"
    switch = group("theme", "theme", *((t, t) for t in ("dusk", "day", "soot", "lac"))) + group("list", "list", ("at every page", "every"), ("at the open one", "here")) + group("width", "width", ("1280", "1280"), ("phone", "412"))
    body = f"""
<h1>The hub's page, as built</h1>
<p>Built after your last look, and not merged. Every picture is the page itself with invented answers. Nothing changes a hub.</p>
<h2>What is new since you looked</h2>
<ul>
<li><b>Opening a row.</b> Try it here, and press one while another still closes. Nothing goes sideways; only what is below moves, in 200 ms.</li>
<li><b>What can be done</b> begins on the edge of the name, in every table. <i>offboard</i> hung alone at the far end.</li>
<li><b>The clients' badges</b> are things a messenger has, drawn as the animals are and no larger. No phones, no screens.</li>
</ul>
{fig("People. Open rows, press <i>offboard</i>.", 1280, 728, "people")}
{fig("Clients, eight things that carry word: the ones that are built.", 875, 290, sheet=4)}
{fig("The other answer: one thing, a letter, and eight signs on its seal. Clearer as a kind, harder to tell one from another.", 875, 250, sheet=5)}
{fig("Clients in their place.", 1280, 800, "clients", open="client phone")}

<h2>The whole page</h2>
<div class="switch">{switch}</div>
<figure>{frame(1280, 728, "overview", id_="live")}</figure>

<h2>The list, both ways</h2>
<p>A choice in settings, beside the Hindi. With the Hindi off there is one list, and the choice is grey.</p>
<div class="row">{fig("At every page, the default.", 620, 560, "people")}{fig("At the open one.", 620, 560, "people", list="here")}</div>
{fig("Settings.", 1280, 980, "settings")}

<h2>The table and its two forms of button</h2>
<p>Every cell of a row stands on the name's line now, the button and the arrow too, and the button's word stands under its column's name. In a table a button has a ground; the page's one act, the answers to a question and a dialog's begin with the prompt.</p>
{fig("Machines, one row open.", 1280, 860, "nodes", open="node heron")}
{fig("Every state.", 1310, 600, sheet=1)}

<h2>Badges</h2>
<p>One square seal with three strokes for everything; the object says the kind. Two of the seven strokes looked like an H and a T. They are two others now, on machines too.</p>
{fig("At 80, 40 and 20 px.", 875, 1310, sheet=2)}
{fig("By day.", 875, 1310, theme="day", sheet=2)}
{fig("Every object at 20 px in one stone, the kinds mixed; without colour; blurred.", 1300, 156, sheet=3)}
{fig("Accounts, by day.", 1280, 620, "claude", theme="day")}

<h2>On a phone</h2>
<div class="row">{fig("People.", 412, 860, "people", open="person tomas")}{fig("Clients.", 412, 860, "clients", open="client phone")}{fig("Settings.", 412, 860, "settings")}</div>
"""
    faces = "".join(
        f"@font-face{{font-family:'{family}';font-weight:{weight};font-style:{style};src:url(data:font/woff2;base64,{base64.b64encode(data).decode()}) format('woff2')}}"
        for family, weight, style, data in web.fonts(body, sans=True).values()
    )
    keep = lambda text: text.replace("</script", "<\\/script")
    sheets = "<!--cut-->".join((sheet(""), buttons(), sets(), kinds(), sets(only="client"), letters()))
    return (
        f'<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Hub, as built</title><style>{faces}{CSS}</style>'
        f'<main>{body}</main><script type="text/plain" id="base">{keep(base())}</script><script type="text/plain" id="sheets">{keep(sheets)}</script><script>{JS}</script>'
    )


def run():
    BUILT.parent.mkdir(exist_ok=True)
    BUILT.write_text(html())
    for name, body in (("buttons", buttons()), ("badges", sets() + kinds())):  # for `page` to measure
        (OUT / f"sheet-{name}.html").write_text(sheet(body, "dusk"))
    print(BUILT, f"{BUILT.stat().st_size // 1024} KB")
    return 0
