"""The phone, on its guides, between two borders that end in corners."""

import math

import art
from content import HI, SESS
from grid import CW, MID, S, W

KIND = dict(input="needs", run="run", ready="ready", fail="fail")
SAY = {
    "Retry failed uploads": "allow git push origin retry-queue",
    "Fix the word count test": 'asks: should "don\'t" be one word?',
    "Move the parser to a state machine": "Lexer tests pass, the table is next",
    "Backfill thumbnails for old albums": "4,120 of 9,800 done, no failures yet",
    "Write the release notes for 2.4": "Two entries need your wording first",
    "Why the nightly import is slow": "It is a missing index on account_id",
    "Rename the config key": "2 of 214 tests failed",
}
FX0, FX1, FT, FB = 8, 404, 40, 880  # the frame's lines: left, right, top, bottom
TABS = ("agents", "yajna", "machines", "more")
XB = (16, 396)  # four tabs of nine leaves; between the corners


def short(a):
    n, u = a.split()
    return n + u[0]


def tones(p):
    return p["leaves"]


def band(s, cy, x0, x1, n, lit=None, skip=(), h=12, vertical=False):
    """A whole number of leaves between two lines, a dot at every joint. `skip`: where something else stands in the border."""
    p = s.p
    w = x1 - x0
    pit = w / n
    m = h / 2
    Z = tones(p)
    o = "".join(art.leaf(pit * (i + 0.5), m, 9.4, Z[i % 7], p["ground"], rot=-90, vw=0.08) for i in range(n) if i != lit and i not in skip)
    o += art.dots(
        [
            (min(max(pit * i, 0.9), w - 0.9), m)
            for i in range(n + 1)
            if (lit is None or i not in (lit, lit + 1)) and not (i in skip or i - 1 in skip)
        ],
        0.9,
        p["leaf-1"],
    )
    if lit is not None:
        o += art.leaf(pit * (lit + 0.5), m, 14, p["place"], p["place-vein"], p["place-edge"], rot=-90, veins=True, vw=0.05, ew=0.06)
    if vertical:
        s.add(
            art.svg(h, w, f'<g transform="translate({h} 0) rotate(90)">{o}</g>', cy - m, x0, k="vband").replace(
                "<svg", '<svg data-n="%d"' % n, 1
            )
        )
    else:
        s.add(art.svg(w, h, o, x0, cy - m, k="band").replace("<svg", '<svg data-n="%d"' % n, 1))


def tile(s, x, y, z=12):
    p = s.p
    s.add(
        art.svg(
            z,
            z,
            f'<rect x=".5" y=".5" width="{z - 1}" height="{z - 1}" fill="{p["ground"]}" stroke="{p["rule-strong"]}"/>'
            + art.diamond(z / 2, z / 2, 3.2, 3.2, p["corner"]),
            x - z / 2,
            y - z / 2,
            k="tile",
        )
    )


def turn(s, x, y, down=True):
    """A corner that is an end: from its tile the border turns inward for two leaves, the second smaller, and stops at a dot."""
    p = s.p
    Z = tones(p)
    o = (
        art.leaf(6, 5.6, 9.4, Z[0], p["ground"], vw=0.08)
        + art.leaf(6, 14.6, 7, Z[1], p["ground"], vw=0.08)
        + art.dots([(6, 20.4)], 0.9, Z[0])
    )
    h = 22
    s.add(
        art.svg(12, h, o if down else f'<g transform="translate(0 {h}) scale(1 -1)">{o}</g>', x - 6, y + 7 if down else y - 7 - h, k="turn")
    )


def frame(s, x0, y0, x1, y1, n, m=None, **b):
    """Two borders of leaves, each closed by a tile at both ends. On a phone the sides are open and the corners turn inward; on a wide page `m` leaves join them."""
    band(s, y0, x0 + 8, x1 - 8, n, lit=b.get("top"))
    band(s, y1, x0 + 8, x1 - 8, n, lit=b.get("bottom"))
    for x in (x0, x1):
        if m:
            band(s, x, y0 + 8, y1 - 8, m, vertical=True)
        else:
            turn(s, x, y0, True)
            turn(s, x, y1, False)
        for y in (y0, y1):
            tile(s, x, y)


def new(p, hi=True, H=916, name=""):
    s = S(p, H, hi=hi, name=name)
    g = s.g
    s.add(f'<i data-k="bar" style="left:0;top:0;width:{W}px;height:{H}px;background:{p["shade"]}"></i>', True)
    s.rect(0, FT, W, H - 916 + FB - FT, "ground", True, k="bar")
    s.text(g["M"], 28, ("9:41", "text-soft"))
    s.text(g["R"], 28, ("84%", "text-soft"), to="r")
    s.rect(W / 2 - 54, H - 8, 108, 4, "text-dim", k="bar")
    return s


def nav(s, on=0):
    """Four tabs; the lit leaf in the border under one of them says where you are."""
    w = (XB[1] - XB[0]) / 4
    y = floor_(s)
    s.rect(s.g["M"], y, s.g["R"] - s.g["M"], 1, "rule")
    for i, l in enumerate(TABS):
        s.text(XB[0] + w * (i + 0.5), y + 28, (l, "text" if i == on else "text-dim", "b" if i == on else ""), to="c", k="tab")


def floor_(s):
    return s.h - 916 + 824


def head(s, b, key, n, kind, size=20, x0=None, x1=None):
    """The open line: the word's own headline is the rule of the pane. Word, English and count stand on one baseline, 20 px under it."""
    g = s.g
    hot = kind == "needs"
    c = {"needs": "attention", "run": "run", "fail": "bad"}.get(kind, "text-soft")
    z = size / 0.638
    y = b - size
    a = x0 or g["M"]
    e = x1 or g["R"]
    t = x0 or g["T"]
    if s.hi:
        y, th, _, xr = s.deva(HI[key][0], t, b, z, c, label=HI[key][1])
        x = xr + 12
    else:
        xr = t
        x = t
    lc = (
        "attention-rule" if hot else "rule"
    )  # the rule stops at the word and goes on after it: भ, थ and ध have a gap in their own headline, and a line over it makes them म, य and घ
    if s.hi:
        s.rect(a, y, t - a, 1, lc) if t > a else None
        s.rect(xr, y, e - xr, 1, lc, k="rest")
    else:
        s.rect(a, y, e - a, 1, lc)
    s.text(x, b, (HI[key][1], "text", "b"), k="inline")
    n = str(n)
    s.text(e, b, (n, c if n.isdigit() else "text-dim", "b" if n.isdigit() else ""), to="r") if n else None


def niche(s, cy, h=56, d=36):
    """The arch and its lamp: only where Claude asks."""
    p = s.p
    e = art.cusped(h, d)
    x = s.g["M"] + 2 + d
    y = cy - h / 2
    q = art.uid("n")
    tone = lambda u, v: max(0, 1 - abs(u - 0.18) * 1.9) ** 1.3 * (0.25 + 0.75 * math.sin(math.pi * min(max(v, 0), 1)))
    s.add(
        art.svg(
            d + 40,
            h,
            f'<clipPath id="{q}"><path d="{e}H40V0Z" transform="translate({d} 0)"/></clipPath><g clip-path="url(#{q})">{art.halftone(d + 40, h, tone, p["attention-wash"], cw=CW, rmax=0.56)}</g>',
            x - d,
            y,
        ),
        True,
    )
    s.add(
        art.svg(
            d,
            h,
            f'<path d="{e}" fill="none" stroke="{p["attention-rule"]}" stroke-width="1.2" transform="translate({d} 0)"/>',
            x - d,
            y,
            k="arch",
        ),
        True,
    )


def row(s, b, x):
    """Three lines: what it is, what it says, and where it runs. The sign stands on the title's line."""
    st, title, _, repo, br, m, age, acct, line = x
    k = KIND[st]
    g = s.g
    s.sign(k, b)
    s.text(g["T"], b, (title, "text", "b"))
    s.text(g["R"], b, (short(age), "text-dim"), to="r")
    s.text(g["T"], b + 20, (SAY[title], dict(needs="attention", fail="bad").get(k, "text-soft")))
    s.seal(m, 18, g["T"], b + 44 - MID)
    s.text(g["T"] + 18 + 8, b + 44, (m, "text-soft"), k="inline")
    s.text(g["T"] + 26 + CW * (len(m) + 2), b + 44, (f"{repo}:{br}", "text-dim"), k="cont")
    s.text(g["R"], b + 44, (acct, "text-dim"), to="r")
    return b + 44


def top(s, right=(("5h ", "text-dim"), ("38%", "text"))):
    p = s.p
    g = s.g
    b = 80
    cy = b - MID
    s.add(art.dial(40, 0.38, p, g["C"] - 20, cy - 20).replace("<svg", '<svg data-k="wheel"', 1))
    q = art.BW.bounds
    hh = 26
    k = hh / (q[3] - q[1])
    s.add(art.brick(hh, p["text"], g["T"], cy + 10 * k - hh).replace("<svg", '<svg data-k="mark"', 1))
    s.text(g["R"], b, *right, to="r")
    return b


def sections(s, b, xs):
    for key, st in (("needs", "input"), ("failed", "fail"), ("working", "run"), ("ready", "ready")):
        q = [x for x in xs if x[0] == st]
        if not q:
            continue
        b += 32 + 20
        head(s, b, key, len(q), KIND[st])
        b += 40
        for i, x in enumerate(q):
            b = row(s, b + (28 if i else 0), x)
    return b


def home(p, hi, name, tab, H=916):
    s = new(p, hi, H, name)
    frame(s, FX0, FT, FX1, H - 916 + FB, 36, bottom=9 * tab + 4)
    return s


def begin(s, take="surface", y=None):
    """A new session is begun where the list ends: the prompt's sign, a cursor that waits, and where it will run. It stays in sight; the list goes on under it. 56 high, and the arrow is a target of its own."""
    g = s.g
    T, C, R, M = g["T"], g["C"], g["R"], g["M"]
    y = floor_(s) - 56 if y is None else y
    b = y + 24
    dark = False
    if take == "surface":
        s.rect(0, y, W, 56, "surface", k="bar")
        s.rect(0, y, W, 1, "text-soft", k="lip")
    if take == "light":
        s.rect(0, y, W, 56, "text-soft", k="bar")
        dark = True
    if take == "headline":  # as a pane of its own: the word hangs from a cream line
        s.rect(0, y - 8, W, 64, "ground", k="bar")
        _, th, _, xr = s.deva(HI["new"][0], T, b - 4, 20 / 0.638, "text", label="new session")
        s.rect(M, b - 24, T - M, 1, "text")
        s.rect(xr, b - 24, R - xr, 1, "text", k="rest")
        s.text(xr + 12, b - 4, ("new session", "text", "b"), k="inline")
        s.rect(xr + 20 + 11 * CW, b - 17, 8, 16, "text", k="cursor")
        s.icon("prompt", C, b - 4, "text")
        s.seal("heron", 16, T, b + 20 - MID)
        s.text(T + 24, b + 20, ("heron, ~/parcel", "text-dim"), k="inline")
        s.icon("down", R, b + 4, "text", to="r", free=True)
        return
    ink, sub = "ground" if dark else "text", "ground" if dark else "text-dim"
    s.icon("prompt", C, b, ink)
    if s.hi:
        _, _, _, xr = s.deva(HI["new"][0], T, b, 12 / 0.638, ink, wdth=90, label="new session")
        s.text(xr + 12, b, ("new session", ink, "b"), k="inline")
        xr += 12 + 11 * CW
    else:
        s.text(T, b, ("new session", ink, "b"))
        xr = T + 11 * CW
    s.rect(xr + 8, b - 13, 8, 16, ink, k="cursor")
    s.seal("heron", 16, T, b + 20 - MID)
    s.text(T + 16 + 8, b + 20, ("heron, ~/parcel", sub), k="inline")
    s.icon("down", R, b + 10, ink, to="r", free=True)


def inbox(p, hi=True, sess=None, name="inbox", take="surface"):
    s = home(p, hi, name, 0)
    b = top(s) + 40
    s.icon("prompt", s.g["C"], b, "text-dim")
    s.text(s.g["T"], b, (f"all {len(sess or SESS)} sessions, 3 of 4 machines", "text-soft"))
    s.icon("down", s.g["R"], b, "text-dim", to="r")
    s.end = sections(s, b, sess or SESS)
    begin(s, take)
    nav(s, 0)
    return s
