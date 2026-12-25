"""The hub, 1280 wide, in one frame of leaves. The leaf beside the current item is lit and turned to its word."""

import json
from pathlib import Path

import art
from charts import line_chart, series
from content import HI, MACH
from grid import CW, MID, S
from parts import band, head, tile

D = json.loads((Path(__file__).parent / "admin.json").read_text())["clients"]
HH = 728
X0, Y0, X1, Y1 = 16, 16, 1264, 712
G = dict(M=44, T=96, E=140, S=264, L=320, B=557, N2=762, X=794, CH=920, CX=1160, D=1031, R=1236)
SIDE = (
    ("overview", "overview", ""),
    ("people", "people", "3"),
    ("clients", "clients", "5"),
    ("machines", "machines", "3/4"),
    ("accounts", "accounts", "2"),
    ("policies", "policies", ""),
    ("refusals", "refusals", "2"),
    ("passkeys", "passkeys", ""),
)


def shell(p, on, name, guides=G, hi=True):
    s = S(p, HH, w=1280, guides=guides, name=name, hi=hi, cols=(288,))
    n0 = 68
    ib = 144 + 40 * on
    lit = int((ib - MID - (Y0 + 8)) // 10)
    band(s, Y0, X0 + 8, X1 - 8, 120)
    band(s, Y1, X0 + 8, X1 - 8, 120)
    band(s, X1, Y0 + 8, Y1 - 8, n0, vertical=True)
    band(s, X0, Y0 + 8, Y1 - 8, n0, vertical=True, skip=(lit,))
    for x in (X0, X1):
        for y in (Y0, Y1):
            tile(s, x, y)
    s.add(art.svg(24, 24, art.mark("here", 12, 12, p, s=16), X0 - 12, ib - MID - 12, k="lit"))
    b = 64
    cy = b - MID
    s.add(art.svg(40, 40, f'<g fill="{p["text"]}">{art.wheel_body(48)}</g>', 44, cy - 20, vb="-50 -50 100 100", k="wheel"))
    q = art.BW.bounds
    k = 26 / (q[3] - q[1])
    s.add(art.brick(26, p["text"], 96, cy + 10 * k - 26).replace("<svg", '<svg data-k="mark" data-free="1"', 1))
    s.text(96 + (q[2] - q[0]) * k + 13, b, ("hub", "text-soft"), k="inline")
    s.text(1236, b, ("sign out", "text"), to="r")
    s.text(1236 - 8 * CW - 24, b, ("maya", "text-soft"), to="r", k="inr")
    s.rect(44, 96, 1236 - 44, 1, "rule")
    s.rect(288, 97, 1, Y1 - 97 - 16, "rule", k="bar")
    for i, (key, en, n) in enumerate(SIDE):
        b = 144 + 40 * i
        o = i == on
        if hi:
            s.deva(HI[key][0], 44, b, 11 / 0.638, "text" if o else "text-soft", wdth=88, wght=600 if o else 500, label=en)
        s.text(140 if hi else 44, b, (en, "text" if o else "text-soft", "b" if o else ""))
        n and s.text(264, b, (n, "text-dim"), to="r")
    return s


def overview(p, hi=True):
    s = shell(p, 0, "hub, overview", hi=hi)
    head(s, 144, "overview", "", "off", x0=320)
    b = 144 + 48
    for x, (a, v, c) in zip(
        (320, 557, 794, 1031),
        (
            ("machines up", "3/4", "wren is off"),
            ("open streams", "11", "7 clients, 4 machines"),
            ("people", "3", "2 in today"),
            ("refusals", "2", "one 38 min ago"),
        ),
    ):
        s.text(x, b, (a, "text-dim"))
        s.text(x, b + 40, (v, "text", "b"), size=30, lh=40, k="big")
        s.text(x, b + 72, (c, "text-soft"))
    b += 72 + 68
    head(s, b, "machines", "all", "off", x0=320, x1=762)
    head(s, b, "clients", "7 days", "off", x0=794, x1=1236)
    b += 48
    for i, (m, v, a) in enumerate(
        (("heron", "0.28.10", "2m"), ("kestrel", "0.28.10", "now"), ("laptop", "0.28.10", "now"), ("wren", "0.28.9", "3d"))
    ):
        o = m == "wren"
        bb = b + 56 * i
        s.seal(m, 40, 320, bb - MID, off=o)
        s.text(376, bb, (m, "text-soft" if o else "text", "b"), k="in")
        s.text(557, bb, (v, "text-dim"))
        s.text(762, bb, ("off, " if o else "", "text-dim"), (a, "text-dim"), to="r")
    T_ = max(max(c[2]) for c in D)
    for i, (n, who, c) in enumerate(D[:4]):
        bb = b + 56 * i
        s.text(794, bb, (n, "text", "b"))
        s.add(line_chart(p, 240, 32, c, 920, bb - MID - 16, top=T_))
        s.text(1236, bb, (str(sum(c)), "text"), to="r")
    return s


GM = dict(M=44, T=96, E=140, S=264, L=320, NM=392, V=520, C1=624, C1R=752, C2=784, C2R=912, C3=944, C3R=1072, R=1236)


def machines_page(p, hi=True):
    s = shell(p, 3, "hub, machines", GM, hi)
    head(s, 144, "machines", "3 of 4 up", "off", x0=320)
    b = 192
    for x, l in ((392, "name"), (520, "version"), (624, "cpu"), (784, "memory"), (944, "disk")):
        s.text(x, b, (l, "text-dim"))
    s.text(1236, b, ("last seen", "text-dim"), to="r")
    b += 60
    for m, ms, facts, acct, aw, _ in MACH:
        s.seal(m, 56, 320, b + 10 - MID)
        v = dict(ms)
        s.text(392, b, (m, "text", "b"))
        s.text(392, b + 20, (facts.split(",")[0], "text-soft"))
        s.text(520, b, ("0.28.10", "text-dim"))
        for x, k, r in ((624, "cpu", 8), (784, "mem", 2.2), (944, "disk", 0.25)):
            full = k == "disk" and v[k] >= 90
            s.add(
                line_chart(
                    p, 84, 32, series(m, k, v[k], 50, r), x, b - 15, c="bad" if full else "run", dot="bad-dot" if full else "run-dot"
                )
            )
            s.text(x + 128, b, (f"{v[k]}%", "bad" if full else "text"), to="r")
        s.text(1236, b, ({"heron": "2 min ago"}.get(m, "just now"), "text-soft"), to="r")
        s.text(1236, b + 20, (acct, "text-dim"), to="r")
        b += 100
        s.rect(320, b - 48 - 4, 916, 1, "rule", k="bar")
    s.seal("wren", 56, 320, b + 10 - MID, off=True)
    s.text(392, b, ("wren", "text-soft", "b"))
    s.text(392, b + 20, ("off", "text-dim"))
    s.text(520, b, ("0.28.9", "text-dim"))
    s.text(1236, b, ("3 days ago", "text-dim"), to="r")
    return s
