"""The hub's page against its frame, measured on the page itself.

Nothing goes under the borders or through them: whatever the page is scrolled to, the strips in which they lie look as they did
before, at every width, with a row open, words that have no end and a dialog that is higher than the window. And on a phone the
left is used: what opens under a row begins on the page's edge and not under the row's name, where its whole height had nothing
at its left. What it cannot see: a browser's own bar as it comes and goes."""

import base64
import io

from PIL import Image, ImageChops

import admin
from browser import Browser
from chrome import OUT

VIEWS = ("overview", "projects", "projects/quill", "people", "clients", "nodes", "claude", "policies", "refusals", "settings")
NOW = 1_798_453_440_000  # Monday 2026-12-28, 10:24 UTC: what the page invents is the same each time, and so is what is measured
SIZES = ((1600, 700), (1280, 560), (900, 560), (412, 700), (345, 640))
LEFT = 0.17  # of the page's height, at most, may have nothing in the first 48 px of a phone's page beside something at their right; the most is 16%

# A row open, as it is when somebody reads it, and a word and a line that find no place to break in.
READY = """
document.head.append(Object.assign(document.createElement('style'), { textContent: '#lit { display: none !important; } * { caret-color: transparent !important; }' }));
await new Promise((r) => setTimeout(r, 120));
const more = [...document.querySelectorAll('main section:not([hidden]) .more')].find((e) => e.checkVisibility());
if (more) more.click();
if (WORDS) for (const e of [...document.querySelectorAll('main section:not([hidden]) :is(p.lead, dd, #project-name, .name strong)')].slice(0, 6)) e.append(' ' + 'verylongword'.repeat(24));
await new Promise((r) => setTimeout(r, 350));
return document.documentElement.scrollHeight;
"""
# Each line of 4 px of the page: whether its first 48 px hold something, where what is at their right does.
EMPTY = """
const page = document.querySelector('main section:not([hidden])').getBoundingClientRect(), left = page.left, y0 = page.top + scrollY, n = Math.ceil(page.height / 4);
const first = new Uint8Array(n), rest = new Uint8Array(n);
const put = (q) => { if (q.width < 1 || q.height < 1) return; for (let i = Math.max(0, Math.floor((q.top + scrollY - y0) / 4)); i < Math.min(n, (q.bottom + scrollY - y0) / 4); i++) { if (q.left < left + 48) first[i] = 1; if (q.right > left + 48) rest[i] = 1; } };
const w = document.createTreeWalker(document.querySelector('main section:not([hidden])'), NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
for (let e = w.nextNode(); e; e = w.nextNode()) {
  if (e.nodeType === 3) { if (!e.data.trim() || !e.parentElement.checkVisibility()) continue; const r = document.createRange(); r.selectNodeContents(e); for (const q of r.getClientRects()) put(q); }
  else if (e.matches('.head, .bar, svg, .badge, input, select, textarea, .btn, .sign, .ring, .dial, .chart') && e.checkVisibility()) put(e.getBoundingClientRect());
}
let bare = 0, all = 0;
for (let i = 0; i < n; i++) if (rest[i]) { all++; if (!first[i]) bare++; }
return [bare * 4, all * 4];
"""


def strips(b, width, height, phone):
    """What is seen where the borders lie, and beyond them."""
    side = b.ask("const f = document.querySelector('.frame i.left'); return f.checkVisibility() ? f.getBoundingClientRect().right : 0")
    got = Image.open(io.BytesIO(base64.b64decode(b.call("Page.captureScreenshot", format="png")["data"]))).convert("RGB")
    head, side = 20 if phone else 26, int(side)
    boxes = {"head": (0, 0, width, head), "foot": (0, height - 20 if phone else height - 26, width, height)}
    if side:
        boxes |= {"left side": (0, 0, side, height), "right side": (width - side, 0, width, height)}
    return {k: got.crop(v) for k, v in boxes.items()}


def run(page=None):
    if page is None:
        admin.run(at=NOW)
    url = f"file://{page or OUT / 'admin.html'}#/"
    wrong = 0

    def say(what, said):
        nonlocal wrong
        wrong += bool(said)
        print(f"{'FAIL' if said else 'ok  '} frame {what}", *said[:4], sep="; " if said else "")

    with Browser() as b:
        b.call("Emulation.setTimezoneOverride", timezoneId="UTC")
        for width, height in SIZES:
            phone, said, most = width < 760, [], (0, "")
            for view in VIEWS:
                b.view(width, height, 1)
                b.open(url + view)
                high = b.ask("const WORDS = false;" + READY)
                if phone:
                    bare, all_ = b.ask(EMPTY)
                    most = max(most, (bare / all_, view))
                    if bare / all_ > LEFT:
                        said.append(f"{view}: {bare} of {all_} px have nothing in the first 48")
                b.open(url + view)
                high = b.ask("const WORDS = true;" + READY)
                if b.ask("return document.documentElement.scrollWidth - document.documentElement.clientWidth") > 0:
                    said.append(f"{view}: the page is wider than the window")
                was = strips(b, width, height, phone)
                for part in (0.13, 0.31, 0.5, 0.77, 1):
                    b.ask(f"scrollTo(0, {int((high - height) * part)}); await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))")
                    for where, now in strips(b, width, height, phone).items():
                        if ImageChops.difference(was[where], now).getbbox():
                            said.append(f"{view}: something is seen through the {where}")
            # A dialog, whatever it holds, ends before the borders, and scrolls in itself.
            b.open(url + "people")
            said += b.ask("""
              const said = [], f = document.querySelector('.frame i.top').getBoundingClientRect(), g = document.querySelector('.frame i.foot').getBoundingClientRect();
              for (const d of document.querySelectorAll('dialog')) {
                d.showModal(); d.append(Object.assign(document.createElement('p'), { textContent: 'one more line of it. '.repeat(400) }));
                const q = d.getBoundingClientRect();
                if (q.top < f.bottom || q.bottom > g.top) said.push(`the dialog ${d.id} goes over the borders`);
                d.close();
              }
              return said;""")
            say(f"{width} by {height}" + (f", at most {most[0]:.0%} with nothing at the left, {most[1]}" if phone else ""), list(dict.fromkeys(said)))
    return wrong
