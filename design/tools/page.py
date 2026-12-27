"""A real page of the web, not a drawing: the guide's or the hub's, a file or a URL, in each theme at three widths.

It measures the contrast of every word on the whole page, how calm the first screen is on the nights, whether the page
scrolls sideways, whether the rows of its tables are straight and whether each button has the form of its place, and leaves a
picture of each first screen in design/out to look at. The share of tinted pixels is counted with the words made clear: the ink itself is just over that chroma, and a page
of prose has more of it than a list. Colour in words still counts in the mean. What it cannot see: a Hindi word or a sign that CSS puts there, for they are no text of the
page, and whatever is closed when the page opens."""

import re

import theme
from browser import Browser
from calm import GROUND, MEAN, TINTED, line, measure
from chrome import OUT
from contrast import LEAST, over

SIZES = ((1440, 900), (1024, 768), (412, 916))
TALLEST = 7000  # as much of a page as Chrome puts into one picture at two pixels to one
WORDS = """
const end = innerHeight - (document.documentElement.scrollHeight > innerHeight ? 40 : 0);   // where the page goes on, it goes under the frame
const found = [], walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
let n;
while (n = walk.nextNode()) {
  const e = n.parentElement;
  if (!e.checkVisibility({visibilityProperty: true, opacityProperty: true}) || e.closest('script,style,noscript,template')) continue;
  const colour = getComputedStyle(e).color;
  for (const g of n.data.matchAll(/\\S+/g)) {
    const r = document.createRange(); r.setStart(n, g.index); r.setEnd(n, g.index + g[0].length);
    const q = r.getClientRects()[0];
    if (!q || q.right > innerWidth || q.bottom > end) continue;
    // what has scrolled out of a box, or lies under another, is not seen
    const top = document.elementFromPoint(q.left + q.width / 2, q.top + q.height / 2);
    if (top && e.contains(top)) found.push([g[0], colour, q.left, q.top, q.width, q.height]);
  }
}
return found;"""
WEAR = "const h = document.documentElement; h.classList.remove(...ALL); h.classList.add('NAME'); h.dataset.theme = 'NAME'"
ROWS = """
// A row's cells stand on one line, and a column's cells under its name. What is a middle: a line's, or that of a badge or a sign.
const off = [], lines = (e) => {
  const found = [], walk = document.createTreeWalker(e, NodeFilter.SHOW_TEXT);
  for (let n; (n = walk.nextNode()); ) {
    if (!n.data.trim() || !n.parentElement.checkVisibility()) continue;
    const r = document.createRange();
    r.selectNodeContents(n);
    found.push(r.getClientRects()[0]);
  }
  return found;
};
const middle = (r) => r.top + r.height / 2;
for (const table of document.querySelectorAll('table')) {
  if (!table.checkVisibility()) continue;
  const heads = [...(table.tHead ? table.tHead.rows[0].cells : [])].filter((c) => c.checkVisibility());
  for (const row of table.tBodies[0].rows) {
    if (!row.checkVisibility() || row.matches('.rest')) continue;
    const cells = [...row.cells].filter((c) => c.checkVisibility());
    const own = cells.map(lines), line = middle(own.find((l) => l.length)[0]);
    const say = (i, what, by) => Math.abs(by) > 0.5 && off.push(`${row.innerText.trim().split(/\\s/)[0]}, column ${i + 1}: ${what} off by ${by.toFixed(1)}`);
    let at = 0;
    cells.forEach((c, i) => {
      const badge = c.querySelector(':scope > .badge'), sign = c.querySelector('.more'), drawn = c.querySelector('.chart, .dial, .with > .badge'), led = drawn && drawn.checkVisibility();
      // a row that lays itself out may have a second line of cells, or a cell beside both
      const second = getComputedStyle(row).display === 'grid' && own[i].length && (middle(own[i][0]) - line > 14 || getComputedStyle(c).gridRowEnd === '3');
      if (own[i].length && !second) say(i, 'its line', middle(own[i][0]) - line);
      if (badge) say(i, 'its badge', middle(badge.getBoundingClientRect()) - line - 10); // between the name and what stands under it
      if (sign) say(i, 'its sign', middle(sign.getBoundingClientRect()) - line);
      const head = heads[at] && heads[at].colSpan === c.colSpan && lines(heads[at])[0];
      at += c.colSpan;
      const first = led ? drawn.getBoundingClientRect() : own[i][0];
      if (!head || !first) return;
      if (getComputedStyle(c).textAlign === 'right') say(i, 'its end', own[i][0].right - head.right);
      else say(i, 'its start', first.left - head.left);
    });
  }
}
// A button has a ground in a table and the prompt's chevron everywhere else, a question in a row being no part of the table.
const forms = [...document.querySelectorAll('.btn')].filter((b) => (!!b.closest('td') && !b.closest('.asks')) === b.matches('.prompt'));
off.push(...forms.map((b) => `${b.textContent}: the other form of button`));
for (const v of document.querySelectorAll('main > section')) if (v.querySelectorAll('.btn.main').length > 1) off.push(`${v.dataset.view}: more than one act`);
return off;"""
CLEAR = """
const s = document.createElement('style');
s.textContent = '*,::before,::after{color:transparent!important;text-decoration-color:transparent!important;transition:none!important}';
document.head.append(s);"""


# A picture of a theme to choose has that theme's colours, not the page's: how calm the page is is measured without it.
PICTURES = "const i = document.querySelectorAll('img'); i.forEach((e) => (e.style.visibility = 'hidden')); return i.length"


def limit(of, width):
    """The hub's limit at its 1280, the phone's at its 412, and between them what lies between: a frame takes a larger share
    of a smaller page."""
    return of["hub"] + (of["phone"] - of["hub"]) * min(max((1280 - width) / (1280 - 412), 0), 1)


def run(pages):
    wrong = 0
    with Browser() as b:
        for url in pages:
            url = url if "://" in url else f"file://{(OUT.parent.parent / url).resolve()}"
            short = re.sub(r"\W+", "-", "/".join(url.split("://")[1].removesuffix(".html").split("/")[-2:]))
            for name in theme.THEMES:
                for width, height in SIZES:
                    b.view(width, height)
                    b.open(url)
                    b.ask(WEAR.replace("NAME", name).replace("ALL", str(list(theme.THEMES))))
                    seen = b.shot(OUT / f"page-{short}-{name}-{width}.png")
                    m = measure(b.shot(OUT / "under.png") if b.ask(PICTURES) else seen)
                    wide, tall = b.ask("return [document.documentElement.scrollWidth, document.documentElement.scrollHeight]")
                    b.view(width, min(tall, TALLEST))
                    words = b.ask(WORDS)
                    b.ask(CLEAR)
                    b.view(width, height)
                    crooked = b.ask(ROWS)
                    m["tinted"] = measure(b.shot(OUT / "under.png"))["tinted"]
                    b.view(width, min(tall, TALLEST))
                    r, word = over(words, b.shot(OUT / "under.png"))[0]
                    loud = name != "day" and (
                        m["ground_chroma"] > GROUND or m["mean"] > limit(MEAN, width) or m["tinted"] > limit(TINTED, width)
                    )
                    bad = [t for t, no in (("contrast", r < LEAST), ("calm", loud), ("sideways", wide > width), ("rows", crooked)) if no]
                    wrong += bool(bad)
                    print(
                        f"{'FAIL' if bad else 'ok  '} {short} {name} {width}: {r:.2f} at {word[:16]!r} of {len(words)} words, {line('', m).strip()}",
                        *bad,
                        *crooked[:4],
                    )
    return wrong
