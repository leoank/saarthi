"""A real page of the web, not a drawing: the guide's or the hub's, a file or a URL, in each theme at three widths.

It measures the contrast of every word on the whole page, how calm the first screen is on the nights, and whether the page
scrolls sideways, and leaves a picture of each first screen in design/out to look at. The share of tinted pixels is counted
with the words made clear: the ink itself is just over that chroma, and a page of prose has more of it than a list. Colour in
words still counts in the mean. What it cannot see: a Hindi word or a sign that CSS puts there, for they are no text of the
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
CLEAR = """
const s = document.createElement('style');
s.textContent = '*,::before,::after{color:transparent!important;text-decoration-color:transparent!important;transition:none!important}';
document.head.append(s);"""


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
                    m = measure(b.shot(OUT / f"page-{short}-{name}-{width}.png"))
                    wide, tall = b.ask("return [document.documentElement.scrollWidth, document.documentElement.scrollHeight]")
                    b.view(width, min(tall, TALLEST))
                    words = b.ask(WORDS)
                    b.ask(CLEAR)
                    b.view(width, height)
                    m["tinted"] = measure(b.shot(OUT / "under.png"))["tinted"]
                    b.view(width, min(tall, TALLEST))
                    r, word = over(words, b.shot(OUT / "under.png"))[0]
                    loud = name != "day" and (
                        m["ground_chroma"] > GROUND or m["mean"] > limit(MEAN, width) or m["tinted"] > limit(TINTED, width)
                    )
                    bad = [t for t, no in (("contrast", r < LEAST), ("calm", loud), ("sideways", wide > width)) if no]
                    wrong += bool(bad)
                    print(
                        f"{'FAIL' if bad else 'ok  '} {short} {name} {width}: {r:.2f} at {word[:16]!r} of {len(words)} words, {line('', m).strip()}",
                        *bad,
                    )
    return wrong
