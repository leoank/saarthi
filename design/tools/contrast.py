"""The contrast of every word and icon against the pixels that lie under it.

Each screen is drawn twice, at two pixels to one: as it is, to ask where the words are and what colour they have, and with
them made clear, to see what is under them. The worst single dp under a word counts. The terminal's cells are counted from
their colours. What it cannot see: whether a word is understood, and what a phone's panel makes of a dark colour."""

import json
import re

import numpy as np
import terminal
from chrome import OUT, ask, page, shot
from PIL import Image
from screens import every, size

LEAST = 4.5
CLEAR = (
    ".scr pre,.scr pre *{color:transparent!important}.scr svg[data-k=deva],.scr svg[data-k=mark],.scr svg[data-k=icon]{visibility:hidden}"
)
WORDS = """
const found = [], rect = (what, colour, q) => found.push([what, colour, q.left, q.top, q.width, q.height]);
document.querySelectorAll('.scr pre').forEach(e => {
  const walk = document.createTreeWalker(e, 4); let n;
  while (n = walk.nextNode()) for (const g of n.data.matchAll(/\\S+/g)) {
    const r = document.createRange(); r.setStart(n, g.index); r.setEnd(n, g.index + g[0].length);
    rect(g[0], getComputedStyle(n.parentElement).color, r.getBoundingClientRect());
  }
});
document.querySelectorAll('.scr svg[data-k=deva]').forEach(e => {
  const q = e.getBoundingClientRect();   // a vowel sign over the headline may stand on another ground: the letters are asked
  found.push(['the word for ' + e.getAttribute('aria-label'), getComputedStyle(e.querySelector('path')).fill, q.left, q.top + 4, q.width, q.height * .6]);
});
document.querySelectorAll('.scr svg[data-k=icon]').forEach(e => {
  const p = e.querySelector('path'); rect('an icon', getComputedStyle(p).stroke, p.getBoundingClientRect());
});
return found;"""


def light(rgb):
    rgb = np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
    return rgb @ np.array([0.2126, 0.7152, 0.0722])


def ratio(a, b):
    return float((max(a, b) + 0.05) / (min(a, b) + 0.05))


def of_screen(source):
    """[(contrast, word)], the lowest first."""
    width, height = size(source)
    words = ask(page(source), WORDS, width, height)
    return over(words, shot(page(source, CLEAR), OUT / "under.png", width, height))


def over(words, under):
    """The contrast of each [word, colour, x, y, width, height] with the picture `under` it, two pixels to one."""
    a = light(np.asarray(Image.open(under).convert("RGB"), float) / 255)
    a = a.reshape(a.shape[0] // 2, 2, a.shape[1] // 2, 2).mean((1, 3))
    found = []
    for word, colour, x, y, w, h in words:
        ink = light(np.array([int(v) for v in re.findall(r"\d+", colour)[:3]]) / 255)
        ground = a[max(0, int(y + h * 0.15)) : int(y + h * 0.85) + 1, max(0, int(x)) : int(x + w) + 1]
        if ground.size:
            found.append((min(ratio(ink, ground.min()), ratio(ink, ground.max())), word))
    return sorted(found)


def of_terminal(cells):
    ornament = set("▐▸─│┌┐└┘█ ▁▂▃▅▇")

    def ink(hex_):
        return light(np.array([int(hex_[i : i + 2], 16) for i in (1, 3, 5)]) / 255)

    return sorted(
        (ratio(ink(cells.fg[y][x]), ink(cells.bg[y][x])), c)
        for y, row in enumerate(cells.ch)
        for x, c in enumerate(row)
        if c not in ornament and not "\u2800" <= c <= "\u28ff" and (x, y) not in cells.skip
    )


def run():
    lowest = {}
    for name, source in every():
        lowest[name] = of_screen(source)[0]
    for name, make in (("terminal, agents", terminal.agents), ("terminal, session", terminal.session)):
        lowest[name] = of_terminal(make())[0]
    for name, (r, word) in lowest.items():
        print(f"{'ok  ' if r >= LEAST else 'FAIL'} {r:5.2f}  {name}: {word!r}")
    (OUT / "contrast.json").write_text(json.dumps({n: r for n, (r, _) in lowest.items()}, indent=1))
    return sum(r < LEAST for r, _ in lowest.values())
