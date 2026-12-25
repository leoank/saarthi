"""The page of the chosen tab: today's small leaf, and three ways to say more, each at another place."""

import math

import art
import theme
from chrome import OUT, faces
from gallery import css, fig, row
from grid import CSS, CW, MID, S
from parts import TABS, band, tile, turn
from shapes import f

HOW = ("today", "line", "garland", "leaves")


def mix(a, b, k):
    c = lambda h, i: int(h[i : i + 2], 16)
    return "#" + "".join(f"{round(c(a, i) + (c(b, i) - c(a, i)) * k):02x}" for i in (1, 3, 5))


def leaves_of(w):
    """As the app counts them: whole ones, an odd number to each tab."""
    each = max(3, int((w - 32) / 9.9 / 4))
    return 4 * (each - 1 if each % 2 == 0 else each)


def garland(s, cy, w, n, tab):
    """Seven leaves of the border come up in cream towards the crimson one, each a little larger."""
    p, pit = s.p, (w - 32) / n
    mid = n // 4 * tab + n // 8
    skip = range(mid - 3, mid + 4)
    band(s, cy, 16, w - 16, n, skip=skip)
    o = ""
    for i in skip:
        d = abs(i - mid)
        x = pit * (i + 0.5)
        if d:
            o += art.leaf(x, 9, (0, 12.4, 11.2, 10)[d], mix(p["leaves"][i % 7], p["text-soft"], (0, 0.9, 0.6, 0.3)[d]), p["ground"], rot=-90, vw=0.08)
        else:
            o += art.leaf(x, 9, 15, p["place"], p["place-vein"], p["place-edge"], rot=-90, veins=True, vw=0.05, ew=0.06)
    s.add(art.svg(w - 32, 18, o, 16, cy - 9, k="band"))


def foot(p, w, tab, how, h=210):
    s = S(p, h, w, dict(M=20, C=28, T=48, X=w / 2, R=w - 20))
    fb, n = h - 36, leaves_of(w)
    s.rect(0, 0, w, h, "shade", True, k="bar")
    s.rect(0, 0, w, fb, "ground", True, k="bar")
    y = fb - 56
    if tab == 0:  # the new session's sheet lies closed over the tabs
        top = y - 64
        s.text(48, top - 12, ("Lexer tests pass, the table is n…", "text-soft"))
        s.rect(0, top, w, 14, "shade", k="bar")
        q = dict(p, leaves=[mix(p["ground"], c, 0.4) for c in p["leaves"]], corner=mix(p["ground"], p["corner"], 0.4))
        q |= {"rule-strong": mix(p["ground"], p["rule-strong"], 0.4), "leaf-1": q["leaves"][0]}
        s.p = q
        band(s, top + 14, 16, w - 16, n)
        for x in (8, w - 8):
            tile(s, x, top + 14)
            turn(s, x, top + 14)
        s.p = p
        s.add(f'<svg style="position:absolute;left:20px;top:{top + 34}px" width="16" height="16"><path d="M3 10L8 5L13 10" fill="none" stroke="{p["text"]}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>')
        _, _, _, x = s.deva("नव सत्र", 48, top + 47, 12 / 0.638, "text", wdth=90)
        s.text(x + 12, top + 47, ("new session", "text", "b"), k="inline")
        s.text(w - 20, top + 47, ("heron", "text-dim"), to="r")
        s.seal("heron", 18, w - 20 - 5 * CW - 7, top + 42, to="r")
    else:
        for i, t in enumerate(("off, last seen 3 days ago", "wren") if tab == 2 else ()):
            s.text(72, y - 24 - 20 * i, (t, "text-dim" if i == 0 else "text-soft", *(("b",) if i else ())))
        if tab == 2:
            s.seal("wren", 40, 20, y - 39, off=True)
    s.rect(20, y, w - 40, 1, "rule")
    for x in (8, w - 8):
        tile(s, x, fb)
        turn(s, x, fb, False)
    pit = (w - 32) / 4
    if how == "garland":
        garland(s, fb, w, n, tab)
    else:
        band(s, fb, 16, w - 16, n, lit=None if how == "leaves" else n // 4 * tab + n // 8)
    for i, t in enumerate(TABS):
        x, on = 16 + pit * (i + 0.5), i == tab
        s.text(x, y + 28, (t, "text" if on else "text-dim", "b" if on else ""), to="c", k="tab")
        if not on:
            continue
        half = len(t) * CW / 2
        if how == "line":  # the word hangs from the rule, as every heading does; the line is lit over it and folds round it
            a, b = x - half - 12, x + half + 12
            d = f"M{f(a)} 14V8Q{f(a)} 1 {f(a + 7)} 1H{f(b - 7)}Q{f(b)} 1 {f(b)} 8V14"
            s.rect(a - 1, y, b - a + 2, 1, "ground")
            s.add(art.svg(w, 16, f'<path d="{d}" fill="none" stroke="{p["text-soft"]}" stroke-width="1.6"/>', 0, y - 0.5))
        if how == "leaves":  # the crimson leaf leaves the border and lies at the word, tip to it, with its pair
            o = art.leaf(9, 9, 13, p["place"], p["place-vein"], p["place-edge"], rot=-90, veins=True, vw=0.05, ew=0.06)
            r = art.leaf(9, 9, 13, p["place"], p["place-vein"], p["place-edge"], rot=90, veins=True, vw=0.05, ew=0.06)
            s.add(art.svg(18, 18, o, x - half - 21, y + 28 - MID - 9))
            s.add(art.svg(18, 18, r, x + half + 3, y + 28 - MID - 9))
    s.rect(w / 2 - 54, h - 8, 108, 4, "text-dim", k="bar")
    return s.html()


SAY = dict(
    today="<b>Today.</b> The word is bold and one leaf of the border under it is crimson.",
    line="<b>A. In the line.</b> The word hangs from the rule as every heading does: the line is lit over it and folds round it. It is the loudest, and nearly a box.",
    garland='<b>B. In the border.</b> <span class="pick">Our pick, in the build.</span> Seven leaves come up in cream towards the crimson one.',
    leaves="<b>C. At the word.</b> The crimson leaf leaves the border and lies at the word, with its pair. Folded, the pair nearly touches the words beside it.",
)


def sections(p, day):
    yield f"""<header>{art.svg(56, 56, f'<g fill="{p["text"]}">{art.wheel_body(192)}</g>', vb="-50 -50 100 100")}<h1>The chosen tab</h1>
<p>Three ways to say more than one small leaf does. They differ in where the ornament stands: over the word, under it, or beside it. None is a box, and none colours the ground. Each is shown with <i>agents</i>, where the new session’s sheet lies over the tabs, and then with the other three.</p>
<h3>To answer by looking</h3><ol><li>Which of the three? We would take B: it is ornament where ornament already is, and nothing new comes into the line of words. Our doubt: on a dim screen it may still be quiet, where A is not.</li></ol></header>"""
    for name, q in (("Dusk", p), ("Day", day)):
        yield (
            f"<section><h2>{name}, folded</h2>"
            + row(*(fig(SAY[h], foot(q, 344, 0, h) + "".join(f'<div style="margin-top:12px;height:92px;overflow:hidden"><div style="margin-top:-118px">{foot(q, 344, t, h)}</div></div>' for t in (1, 2, 3))) for h in HOW))
            + "</section>"
        )
    yield "<section><h2>Unfolded</h2>" + "".join(
        fig(SAY[h].split("</b>")[0] + "</b>", f'<div class="wide">{foot(p, 690, 0, h)}<div style="height:12px"></div>{foot(day, 690, 2, h)}</div>', "wd") for h in HOW
    ) + "</section>"


def run():
    p, out = theme.DUSK, OUT / "tabs.html"
    more = f'.pick{{color:{p["run-bright"]}}}figcaption{{max-width:344px;min-height:84px}}.wd{{margin-bottom:28px}}.wd figcaption{{min-height:0}}'
    out.write_text(
        '<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>saarthi: the chosen tab</title>'
        f"<style>{faces()}{CSS}{css(p)}{more}</style><body>{''.join(sections(p, theme.DAY))}</body></html>"
    )
    print(out, f"{out.stat().st_size / 1e6:.1f} MB")
    return 0
