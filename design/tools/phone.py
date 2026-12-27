"""The other screens of the phone, on the same guides."""

import math
import random
import textwrap

import art
from charts import line_chart, series, vihara
from content import MACH, PROMPT, Q
from grid import CW, ICON, LEVELS, MID, MODES, S, W
from parts import (
    FB,
    FT,
    FX0,
    FX1,
    SAY,
    band,
    begin,
    floor_,
    frame,
    head,
    home,
    inbox,
    nav,
    new,
    niche,
    tile,
    top,
    turn,
)
from shapes import f

CODE = [("+", "import re"), ("-", "words = text.split()"), ("+", 'words = re.findall(r"\\w+",'), (" ", "    text.lower())")]
ANS = [("Keep the apostrophe", '"don\'t" counts once, as it is written'), ("Split on it", '"don" and "t", as the pattern does now')]
SAID = "It passes now: tally lowercases the text and keeps only runs of word characters. One case needs a decision from you."


def inner(p, hi, name, title, sub=None, mach=None, H=916, lit=None):
    """A page behind another. In a session the upper border's lit leaf is the place in the conversation."""
    s = new(p, hi, H, name)
    g = s.g
    frame(s, FX0, FT, FX1, H - 916 + FB, 36, top=lit)
    b = 80
    s.icon("back", g["C"], b, "text")
    s.text(g["T"], b, (title, "text", "b"))
    if mach:
        s.seal(mach, 24, g["R"], b - MID + (10 if sub else 0), to="r", free=bool(sub))
    if sub:
        s.text(g["T"], b + 20, (sub, "text-dim"))
    return s, b + (20 if sub else 0)


def wrap(s, t):
    return textwrap.wrap(t, int((s.g["R"] - s.g["T"] + 3) / CW))


def talk(s, b):
    g = s.g
    T, C, R, M = g["T"], g["C"], g["R"], g["M"]
    s.icon("prompt", C, b, "text-soft")
    for l in wrap(s, PROMPT):
        s.text(T, b, (l, "text"))
        b += 20
    b += 28
    s.text(T, b, ("tally.py", "text-soft"))
    s.text(R, b, ("+2 ", "run-bright"), ("−1", "bad"), to="r")
    b += 24
    for k, l in CODE:
        a = "+" if k == " " else k
        s.rect(M, b - 15, R - M, 20, "run-wash" if a == "+" else "bad-wash", True, k="bar")
        s.text(T, b, (l, "run-bright" if a == "+" else "bad"))
        if k != " ":
            s.text(C, b, ({"+": "+", "-": "−"}[k], "run-bright" if a == "+" else "bad"), to="c")
        b += 20
    b += 4
    s.text(T, b, ("python3 -m unittest", "text-soft"))
    s.text(R, b, ("1 test, OK", "run-bright"), to="r")
    b += 48
    for l in wrap(s, SAID):
        s.text(T, b, (l, "text"))
        b += 20
    s.text(T, b, ("09:39", "text-dim"))
    s.text(R, b, ("copy", "text-dim"), to="r")
    return b


def controls(s, y, mode="edits", model="opus-5.6", level=3, press=None, changed=None):
    """How freely it goes, at the left; which model and how hard, at the right. Each half is a target 48 high. What is pressed lies on a surface; what was changed is bright until the next reply has taken it."""
    g = s.g
    T, C, R, M = g["T"], g["C"], g["R"], g["M"]
    b = y + 28
    s.rect(M, y, R - M, 1, "rule")
    lab = dict((k, l) for k, l, _ in MODES)[mode]
    mid = T + CW * 13
    if press == "mode":
        s.rect(M, y + 1, mid - M, 47, "surface", True, k="bar")
    if press == "model":
        s.rect(mid, y + 1, R - mid + 4, 47, "surface", True, k="bar")
    a = "text" if changed == "mode" or press == "mode" else "text-soft"
    c = "text" if changed == "model" or press == "model" else "text-soft"
    s.icon(mode, C, b, a)
    s.text(T, b, (lab, a, "b" if changed == "mode" else ""))
    s.effort(level, R, b, on=c)
    s.text(R - 22 - 8, b, (model, c, "b" if changed == "model" else ""), to="r", k="inr")
    s.icon("model", R - 29 - len(model) * CW - 8, b, c, to="r")


def own(s, b, ph, text=None, icons=("mic", "photo"), cur="place", c="text-soft"):
    """The line itself: its sign, your words, and at the right what can be done with them."""
    g = s.g
    T, R = g["T"], g["R"]
    s.icon("prompt", g["C"], b, "text")
    if text:
        s.text(T, b, (text, "text"))
        s.rect(T + len(text) * CW + 1, b - 13, 8, 16, cur, k="cursor")
    else:
        s.rect(T, b - 13, 8, 16, cur, k="cursor")
        s.text(T + 16, b, (ph, "text-dim"), k="in")
    x = R
    for i, n in enumerate(icons):
        s.icon(n, x, b, "text" if i == 0 and text else c, to="r")
        x -= ICON[n][2] - ICON[n][1] + 15


def session(p, hi=True, name="session with a question"):
    """While Claude asks, its answers and your own line are one list: 1, 2, and the prompt's sign."""
    s, b = inner(p, hi, name, "Fix the word count test", "tally:main on laptop", "laptop", lit=30)
    g = s.g
    T, C = g["T"], g["C"]
    q = wrap(s, Q)
    talk(s, 144)
    f0 = floor_(s)
    b = f0 - 32 - 40 - 20 - 32 - 20 - 40 - 20 * (len(q) - 1)
    head(s, b - 40, "question", "2m", "needs")
    niche(s, b - MID + 10 * (len(q) - 1))
    s.sign("needs", b + 10 * (len(q) - 1))
    for i, l in enumerate(q):
        s.text(T, b + 20 * i, (l, "text", "b"))
    b += 20 * (len(q) - 1) + 40
    for i, (a, d) in enumerate(ANS):
        s.text(C, b, (str(i + 1), "attention", "b"), to="c")
        s.text(T, b, (a, "text", "b"))
        s.text(T, b + 20, (d, "text-dim"))
        b += 52
    own(s, b + 8, "or your own words", icons=("mic",))
    controls(s, f0)
    return s


def rest(p, hi=True, name="session at rest"):
    s, b = inner(p, hi, name, "Fix the word count test", "tally:main on laptop", "laptop", lit=35)
    g = s.g
    T, C = g["T"], g["C"]
    b = talk(s, 144) + 40
    s.icon("prompt", C, b, "text-soft")
    s.text(T, b, ("Keep the apostrophe.", "text"))
    b += 40
    s.text(T, b, ("tally.py, test_tally.py", "text-soft"))
    s.text(g["R"], b, ("+6 ", "run-bright"), ("−1", "bad"), to="r")
    b += 24
    s.text(T, b, ("python3 -m unittest", "text-soft"))
    s.text(g["R"], b, ("2 tests, OK", "run-bright"), to="r")
    b += 32
    s.text(T, b, ('"don\'t" counts once now.', "text"))
    b += 20
    s.text(T, b, ("09:41", "text-dim"))
    s.text(g["R"], b, ("copy", "text-dim"), to="r")
    f0 = floor_(s)
    b = f0 - 32
    head(s, b - 40, "prompt", "", "off")
    own(s, b, "what next?")
    controls(s, f0)
    return s


FIVE = [
    ("input", "Retry failed uploads", "spawn", "parcel", "retry-queue", "heron", "26 min", "work", ""),
    ("input", "Move the parser to a state machine", "run", "quill", "parser", "kestrel", "11 min", "personal", ""),
    ("input", "Backfill thumbnails for old albums", "spawn", "darkroom", "thumbs", "heron", "9 min", "work", ""),
    ("input", "Why the nightly import is slow", "run", "ledger", "main", "kestrel", "6 min", "work", ""),
    ("input", "Fix the word count test", "run", "tally", "main", "laptop", "4 min", "work", ""),
    ("run", "Split the settings page", "spawn", "aviary", "settings", "laptop", "2 min", "personal", ""),
]


def five(p, hi=True):
    old = dict(SAY)
    SAY.update(
        {
            "Move the parser to a state machine": "A plan of 5 steps, 3 files",
            "Backfill thumbnails for old albums": "edit config/limits.toml",
            "Why the nightly import is slow": "May I add the index on staging?",
            "Split the settings page": "Reading where a setting is saved",
        }
    )
    s = inbox(p, hi, FIVE, name="five waiting")
    SAY.clear()
    SAY.update(old)
    return s


def machines(p, hi=True):
    s = home(p, hi, "machines", 2)
    b = top(s)
    g = s.g
    T, C, R = g["T"], g["C"], g["R"]
    b += 60
    head(s, b, "machines", "3/4", "off")
    b += 48
    for m, ms, facts, acct, aw, _ in MACH:
        full = [v for k, v in ms if k == "disk" and v >= 90]
        s.seal(m, 40, C, b + 10 - MID, to="c")
        s.text(T, b, (m, "text", "b"))
        s.text(T, b + 20, (facts, "text-soft"))
        s.text(T, b + 40, (f"disk {full[0]}% full", "bad") if full else (acct + (", kept awake" if aw else ", may sleep"), "text-dim"))
        v = dict(ms)
        s.text(R, b, ("cpu ", "text-dim"), (f"{v['cpu']}%", "text"), to="r")
        s.text(R, b + 20, ("mem ", "text-dim"), (f"{v['mem']}%", "text"), to="r")
        s.add(line_chart(p, 80, 16, series(m, "cpu", v["cpu"], 40, 8), R - 80, b + 40 - 12))
        b += 40 + 48
    s.seal("wren", 40, C, b + 10 - MID, to="c", off=True)
    s.text(T, b, ("wren", "text-soft", "b"))
    s.text(T, b + 20, ("off for 3 days", "text-dim"))
    nav(s, 2)
    return s


def empty(p, hi=True):
    s = home(p, hi, "empty", 0)
    b = top(s)
    head(s, b + 60, "empty", "", "off")
    o, h = vihara(p, 264)
    s.add(art.svg(264, h, o, W / 2 - 132, 272, k="chart"))
    s.text(W / 2, 560, ("Nobody is waiting for you.", "text-soft"), to="c")
    begin(s)
    nav(s, 0)
    return s


# ---- the prompt, in its states
def foot(p, state, hi=True, h=272):
    s = S(p, h, hi=hi, name="prompt, " + state)
    g = s.g
    T, C, R, _M = g["T"], g["C"], g["R"], g["M"]
    fb = h - 36
    s.rect(0, 0, W, h, "shade", True, k="bar")
    s.rect(0, 0, W, fb, "ground", True, k="bar")
    band(s, fb, 16, 396, 36)
    for x in (FX0, FX1):
        tile(s, x, fb)
        turn(s, x, fb, False)
    f0 = fb - 56
    b = f0 - 32
    kw = {}
    if state == "at rest":
        head(s, b - 40, "prompt", "", "off")
        own(s, b, "what next?")
    if state == "typing":
        L = ["Keep the apostrophe, and add a case", "for \"rock 'n' roll\" to the test, so", "that nobody splits it again"]
        b0 = b - 40
        head(s, b0 - 40, "prompt", "", "off")
        s.icon("prompt", C, b0, "text")
        for i, l in enumerate(L[:2]):
            s.text(T, b0 + 20 * i, (l, "text"))
        s.text(T, b, (L[2], "text"))
        s.rect(T + len(L[2]) * CW + 1, b - 13, 8, 16, "place", k="cursor")
        s.icon("enter", R, b, "text", to="r")
    if state == "with a photo":
        head(s, b - 108, "prompt", "", "off")
        s.add(photo(p, 96, 60, T, b - 88))
        s.icon("close", C, b - 58 + MID, "text-dim", free=True)
        own(s, b, "", text="Why is this button", icons=("enter",))
    if state == "listening":
        head(s, b - 40, "prompt", "0:07", "off")
        s.icon("mic", C, b, "place-edge")
        s.add(voice(p, R - T - 28 - 10 * CW, 20, T, b - 15))
        s.text(R - 28, b, ("listening", "text-soft"), to="r", k="inr")
        s.icon("stop", R, b, "text", to="r")
    if state == "while it works":
        head(s, b - 80, "working", "38s", "run")
        s.sign("run", b - 40)
        s.text(T, b - 40, ("Running the tests", "text-soft"))
        s.icon("stop", R, b - 40, "text", to="r")
        own(s, b, "", text="And then the docs", icons=("queue",))
    if state == "a mode pressed":
        head(s, b - 40, "prompt", "", "off")
        own(s, b, "what next?")
        kw = dict(press="mode")
    if state == "the model changed":
        head(s, b - 40, "prompt", "", "off")
        own(s, b, "what next?")
        kw = dict(changed="model", model="sonnet", level=2)
    controls(s, f0, **kw)
    return s


STATES = ("at rest", "typing", "with a photo", "listening", "while it works", "a mode pressed", "the model changed")


def photo(p, w, h, x, y):
    t = lambda u, v: 0.85 if (u - 0.68) ** 2 * 2.4 + (v - 0.32) ** 2 < 0.03 else 0.55 if v > 0.62 + 0.12 * math.sin(u * 9) else 0.22
    return art.svg(
        w,
        h,
        f'<rect width="{w}" height="{h}" fill="{p["surface"]}"/>'
        + art.halftone(w, h, t, p["text-dim"], cw=8, lh=16, rmax=0.62)
        + f'<rect x=".5" y=".5" width="{w - 1}" height="{h - 1}" fill="none" stroke="{p["rule-strong"]}"/>',
        x,
        y,
        k="shot",
    )


def voice(p, w, h, x, y):
    g = random.Random(4)
    n = int(w / 4.2)
    o = ""
    for i in range(n):
        a = max(1.2, (h / 2 - 1) * abs(math.sin(i * 0.5)) * abs(math.sin(i * 0.13 + 0.6)) * (0.5 + g.random() * 0.6))
        o += f'<path d="M{f(i * 4.2 + 1)} {f(h / 2 - a)}V{f(h / 2 + a)}"/>'
    return art.svg(w, h, f'<g stroke="{p["text-soft"]}" stroke-width="1.8">{o}</g>', x, y, k="voice")


# ---- the sheets: the same two borders, drawn up from below
def sheet(p, hi, name, under, H, draw):
    s = S(p, H, hi=hi, name=name)
    fb = H - 36
    s.rect(0, 0, W, H, "shade", True, k="bar")
    s.rect(0, 20, W, fb - 20, "ground", True, k="bar")
    frame(s, FX0, 20, FX1, fb, 36)
    s.rect(W / 2 - 54, H - 8, 108, 4, "text-dim", k="bar")
    draw(s, fb)
    return (
        f'<div style="position:relative;width:{W}px;height:916px;overflow:hidden;background:{p["ground"]}"><div style="opacity:.28">{under.html()}</div><div style="position:absolute;left:0;top:{916 - H}px">{s.html()}</div></div>',
        s,
    )


def pick(s, b, icon, label, value, seal=None, level=None, sub=None):
    """What can be changed has one form everywhere: its icon on the signs' line, its name, its value, and an arrow."""
    g = s.g
    T, C, R = g["T"], g["C"], g["R"]
    s.icon(icon, C, b, "text-soft") if level is None else s.effort(level, C, b, to="c")
    s.text(T, b, (label, "text-dim"))
    s.icon("down", R, b, "text-dim", to="r")
    x = R - 11 - 12
    if seal:
        s.seal(seal, 18, x, b - MID, to="r")
        x -= 26
    s.text(x, b, (value, "text"), to="r", k="inr")


def new_sheet(p, hi=True):
    def draw(s, fb):
        b = 80
        head(s, b, "new", "", "off")
        b += 44
        for a in (("machine", "machine", "heron", "heron"), ("folder", "folder", "~/parcel"), ("account", "account", "work")):
            pick(s, b, *a)
            b += 40
        f0 = fb - 56
        b = f0 - 32
        head(s, b - 40, "prompt", "", "off")
        own(s, b, "what should it do?")
        controls(s, f0)

    return sheet(p, hi, "new session", inbox(p, hi), 460, draw)


def model(p, hi=True):
    def draw(s, fb):
        g = s.g
        T, C, R = g["T"], g["C"], g["R"]
        b = 80
        head(s, b, "model", "", "off")
        b += 44
        for i, (m, d) in enumerate(
            (("Fable", "latest"), ("Opus", "latest, now"), ("Sonnet", "latest"), ("Haiku", "latest"), ("Default", "what the account picks"))
        ):
            if i == 1:
                s.sign("here", b)
            s.text(T, b, (m, "text" if i == 1 else "text-soft", "b" if i == 1 else ""))
            s.text(R, b, (d, "text-dim"), to="r")
            b += 40
        b += 20
        head(s, b, "effort", "xhigh", "off")
        b += 80
        w = (R - T - 4 * 8) / 5
        for i, l in enumerate(("low", "med", "high", "xhigh", "max")):
            x = T + i * (w + 8)
            h = 8 + 7 * i
            s.rect(x, b - 24 - h, w, h, "text-soft" if i == 3 else "rule-strong" if i < 3 else "rule", k="bar")
            s.text(x + w / 2, b, (l, "text" if i == 3 else "text-dim", "b" if i == 3 else ""), to="c", k="in")
        b += 60
        head(s, b, "window", "work", "off")
        b += 40
        s.add(art.dial(32, 0.38, s.p, C - 16, b - MID - 16).replace("<svg", '<svg data-k="wheel"', 1))
        s.text(T, b, ("38%", "text", "b"), (" used", "text-dim"))
        s.text(R, b, ("back in 2h 09m", "text-dim"), to="r")

    return sheet(p, hi, "model and effort", rest(p, hi), 592, draw)


def modes(p, hi=True):
    def draw(s, fb):
        g = s.g
        T, C, R = g["T"], g["C"], g["R"]
        b = 80
        head(s, b, "mode", "", "off")
        b += 44
        for k, l, d in MODES:
            on = k == "edits"
            s.icon(k, C, b, "text" if on else "text-soft")
            s.text(T, b, (l, "text" if on else "text-soft", "b" if on else ""))
            s.text(T, b + 20, (d, "text-dim"))
            if on:
                s.sign("here", b, x=R - 8)
            b += 60

    return sheet(p, hi, "permission mode", rest(p, hi), 460, draw)


# ---- a session, and a machine, each opened as itself
def gauge(s, b, frac, name, note):
    g = s.g
    T, R = g["T"], g["R"]
    s.text(T, b, (name, "text-dim"))
    s.text(R, b, *note, to="r")
    y = b + 16
    s.rect(T, y, R - T, 4, "rule", k="bar")
    s.rect(T, y, (R - T) * frac, 4, "text-soft", k="bar")


def about(p, hi=True, asking=False):
    H = 1256 if asking else 1196
    s, b = inner(p, hi, "about a session" + (", asking" if asking else ""), "about this session", H=H)
    g = s.g
    T, C, R, M = g["T"], g["C"], g["R"], g["M"]
    s.icon("copy", R, b, "text-dim", to="r")
    b = 140
    s.sign("needs", b)
    s.text(T - 1, b, ("Fix the word count test", "text", "b"), size=17, lh=24, k="big")
    b += 24
    s.text(T, b, ("waits for your answer", "attention"))
    s.text(R, b, ("2m", "text-dim"), to="r")
    y = b + 20
    s.seal("laptop", 72, T, y + 36, free=True)
    x = T + 72 + 16
    for i, (v, c) in enumerate((("laptop", "text"), ("~/tally", "text-soft"), ("tally:main", "text-soft"))):
        s.text(x, y + 20 + 24 * i, (v, c), k="in")
    s.icon("next", R, y + 44, "text-dim", to="r")
    b = y + 72 + 28
    s.icon("fork", C, b, "text-soft")
    s.text(T, b, ("from ", "text-dim"), ("Count the words in a file", "text-soft"))
    s.icon("next", R, b, "text-dim", to="r")
    b += 60
    head(s, b, "runs", "", "off")
    b += 44
    for a in (
        ("account", "account", "work"),
        ("model", "model", "opus-5.6"),
        ("", "effort", "xhigh", None, 3),
        ("edits", "permission", "accept edits"),
    ):
        pick(s, b, *a)
        b += 40
    b += 20
    head(s, b, "usage", "14 messages", "off")
    b += 44
    s.text(T, b, ("worked ", "text-dim"), ("4m 10s", "text", "b"))
    s.text(R, b, ("3 turns", "text-dim"), to="r")
    y = b + 12
    s.rect(T, y + 11, R - T, 1, "rule-strong", k="bar")
    for a, z in ((0, 0.13), (0.30, 0.34), (0.80, 0.16)):
        s.rect(T + (R - T) * a, y + 3, (R - T) * z - 2, 8, "run", k="bar")
    s.text(T, y + 28, ("09:36", "text-dim"))
    s.text(R, y + 28, ("09:47", "text-dim"), to="r")
    b = y + 28 + 40
    gauge(s, b, 0.19, "context", (("38k", "text", "b"), (" of 200k", "text-dim")))
    b += 56
    s.text(T, b, ("tokens", "text-dim"))
    s.text(R, b, ("$0.82", "text", "b"), (" by list price", "text-dim"), to="r")
    y = b + 12
    x = T
    parts = ((0.72, "run-dot"), (0.20, "run-mid"), (0.055, "run-bright"), (0.025, "text"))
    for q, c in parts:
        w = (R - T) * q
        s.rect(x, y, w - 2, 8, c, k="bar")
        x += w
    b = y + 32
    for i, (n, v, c) in enumerate(
        (("cache read", "71k", "run-dot"), ("cache write", "20k", "run-mid"), ("in", "5k", "run-bright"), ("out", "2k", "text"))
    ):
        s.rect(T, b - 9, 8, 8, c, k="bar")
        s.text(T + 16, b, (n, "text-soft"), k="in")
        s.text(R, b, (v, "text"), to="r")
        b += 24
    b += 24
    s.add(art.dial(40, 0.38, p, C - 20, b + 10 - MID - 20).replace("<svg", '<svg data-k="wheel" data-free="1"', 1))
    s.text(T, b, ("work, 5 hours", "text-dim"))
    s.text(R, b, ("38%", "text", "b"), to="r")
    s.text(T, b + 20, ("back in 2h 09m", "text-soft"))
    b += 20 + 32
    s.rect(M, b, R - M, 1, "rule")
    b += 28
    s.icon("stop", C, b, "text-soft")
    s.text(T, b, ("interrupt", "text"))
    s.text(R, b, ("this turn only", "text-dim"), to="r")
    b += 40
    s.icon("fork", C, b, "text-soft")
    s.text(T, b, ("fork", "text"))
    s.text(R, b, ("here, or to a machine", "text-dim"), to="r")
    b += 28
    s.rect(M, b, R - M, 1, "rule")
    b += 28
    if asking:
        s.rect(0, b - 28, W, 112, "surface", True, k="bar")
        s.icon("close", C, b, "bad")
        s.text(T, b, ("end this session?", "text", "b"))
        s.text(T, b + 20, ("It stops. What was said stays.", "text-soft"))
        s.text(T, b + 60, ("keep it", "text"))
        s.text(R, b + 60, ("end it", "bad", "b"), to="r")
    else:
        s.icon("close", C, b, "bad")
        s.text(T, b, ("end the session", "bad"))
        s.text(R, b, ("asks first", "text-dim"), to="r")
    return s


def machine(p, hi=True, H=1044):
    s, b = inner(p, hi, "one machine", "this machine", H=H)
    g = s.g
    T, C, R, _M = g["T"], g["C"], g["R"], g["M"]
    s.text(R, b, ("0.28.10", "text-dim"), to="r")
    y = 112
    s.seal("heron", 96, T, y + 48, free=True)
    x = T + 112
    s.text(x - 1, y + 24, ("heron", "text", "b"), size=17, lh=24, k="in")
    s.text(x, y + 52, ("up 6 days", "text-soft"), k="in")
    s.text(x, y + 76, ("disk 92% full", "bad"), k="in")
    b = y + 96 + 56
    head(s, b, "load", "1 hour", "off")
    b += 40
    for k, v, r in (("cpu", 41, 8), ("memory", 33, 2.2), ("disk", 92, 0.25)):
        full = v >= 90
        s.text(T, b, (k, "text-dim"))
        s.text(R, b, (f"{v}%", "bad" if full else "text", "b"), to="r")
        s.add(
            line_chart(
                p,
                R - T,
                36,
                series("heron", {"memory": "mem"}.get(k, k), v, 60, r),
                T,
                b + 12,
                c="bad" if full else "run",
                dot="bad-dot" if full else "run-dot",
            )
        )
        b += 80
    b += 28
    head(s, b, "sessions", "2", "off")
    b += 40
    for t_, a, k in (("Retry failed uploads", "26m", "needs"), ("Backfill thumbnails for old albums", "1h", "run")):
        s.sign(k, b)
        s.text(T, b, (t_, "text"))
        s.text(R, b, (a, "text-dim"), to="r")
        b += 40
    b += 20
    head(s, b, "shells", "1", "off")
    b += 40
    s.icon("prompt", C, b, "text-soft")
    s.text(T, b, ("htop", "text"))
    s.text(R, b, ("2h", "text-dim"), to="r")
    b += 40
    s.icon("plus", C, b, "text")
    s.text(T, b, ("new shell", "text", "b"))
    b += 60
    head(s, b, "runs", "", "off")
    b += 44
    pick(s, b, "account", "account", "work")
    b += 40
    pick(s, b, "awake", "awake", "may sleep")
    return s


# ---- the icons, once and large
def icon_sheet(p, hi=True):
    s = S(p, 744, w=1236, hi=hi, name="icons", guides=dict(A=40, B=196, C=352, D=508, E=664, F=820, G=976, R=1196))
    X = [40, 196, 352, 508, 664, 820, 976]
    s.o = []

    def big(n, x, y, z=56, c="text"):
        d, l, r = ICON[n]
        s.add(
            art.svg(
                z,
                z,
                f'<path d="{d}" fill="none" stroke="{p[c]}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>',
                x - l * z / 16,
                y,
                vb="0 0 16 16",
            )
        )

    def cell(n, x, y, l, sub=None):
        big(n, x, y)
        s.text(x, y + 84, (l, "text"))
        s.icon(n, x, y + 108, "text-soft", to="l", free=True)

    b = 40
    s.text(40, b, ("how freely it goes", "text-dim"))
    for i, (k, l, _) in enumerate(MODES):
        cell(k, X[i], b + 20, l)
    b = 224
    s.text(40, b, ("what thinks, how hard, and whose account", "text-dim"))
    cell("model", X[0], b + 20, "model")
    cell("account", X[1], b + 20, "account")
    for i, l in enumerate(LEVELS):
        x = X[2] + i * 156
        o = "".join(
            f'<path d="M{1 + j * 4.8:.1f} 14V{12 - j * 2.2:.1f}" stroke="{p["text" if j <= i else "rule-strong"]}" stroke-width="2.4"/>'
            for j in range(5)
        )
        s.add(art.svg(77, 56, o, x, b + 20, vb="0 0 22 16"))
        s.text(x, b + 104, (l, "text"))
        s.effort(i, x + 22, b + 128)
        s.o[-1] = s.o[-1].replace("<svg", '<svg data-free="1"', 1)
    b = 408
    s.text(40, b, ("the prompt", "text-dim"))
    for i, (n, l) in enumerate(
        (
            ("prompt", "your words"),
            ("photo", "photo"),
            ("mic", "voice"),
            ("enter", "send"),
            ("stop", "stop"),
            ("queue", "queue"),
            ("fork", "fork"),
        )
    ):
        cell(n, X[i], b + 20, l)
    b = 592
    s.text(40, b, ("where it is, and what it may use", "text-dim"))
    for i, (n, l) in enumerate((("machine", "machine"), ("tool", "agent"), ("folder", "folder"), ("project", "project"), ("quota", "quota"), ("key", "runs as"))):
        cell(n, X[i], b + 20, l)
    return s
