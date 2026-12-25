"""The page after the first build on the phone: a session's left side, the steps of a long task, the edge over the prompt's
pane, and the line of a new session. Its screens scroll and open, so that one can feel how far it is to a step; what is
there today is the app's own pictures, if `design/out/today` has them."""

import html

import art
from chrome import OUT, faces
from gallery import css, fig, picture, row
from grid import CSS, CW, ICON, MID, S
from parts import band, head, tile, turn
from task import DONE, HALF, MACHINE, PLAN, PROMPT, STEPS, TITLE, WHERE, patch
from theme import DUSK

esc = html.escape
W, H, TOP, BOTTOM = 360, 880, 40, 844  # a folded phone, and its two borders
WIDE, TALL = 690, 829
# margin, the signs' middle, the text's edge, right; `flush` is where text without a sign begins
TODAY = dict(M=20, C=40, T=72, R=20, flush=72)
MARGIN = dict(M=20, C=28, T=48, R=20, flush=20)
GUTTER = dict(M=16, C=26, T=46, R=16, flush=46)
BARE = dict(M=16, C=24, T=44, R=16, flush=16)


def icon(name, c, size=16, cls=""):
    return f'<svg class="{cls}" width="{size}" height="{size}" viewBox="0 0 16 16"><path d="{ICON[name][0]}" fill="none" stroke="{DUSK.get(c, c)}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>'


def sign(kind, size=16):
    return f'<svg width="24" height="24">{art.mark(kind, 12, 12, DUSK, s=size)}</svg>'


# ---- the conversation, as lines that flow
def line(text, c="text", mark="", end="", cls=""):
    side = f'<i class="sg">{mark}</i>' if mark else ""
    return f'<div class="ln {"" if mark else "fl"} {cls}">{side}<span class="wh" style="color:{DUSK[c]}">{text}</span>{f"<span class=en>{end}</span>" if end else ""}</div>'


def said(text, time=""):
    out = []
    for part in text.split("\n"):
        if not part:
            continue
        t = esc(part)
        for k, piece in enumerate(t.split("`")[1::2]):
            t = t.replace(f"`{piece}`", f"<b>{piece}</b>", 1)
        out.append(line(("·&nbsp;" if part.startswith("- ") else "") + t.removeprefix("- "), cls="li" if part.startswith("- ") else "p"))
    foot = line(time, "text-dim", end="copy") if time else ""
    return f'<div class="say_">{"".join(out)}{foot}</div>'


def asked(g):
    if g is BARE:
        return f'<div class="own">{line(esc(PROMPT))}</div>'
    return f'<div class="say_">{line(esc(PROMPT), mark=icon("prompt", "text-soft"))}</div>'


def lines(change, most=12):
    rows = "".join(f'<div class="{"ad" if l[0] == "+" else "rm"}"><i>{l[0].replace("-", "−")}</i>{esc(l[1:])}</div>' for l in change[:most])
    more = f'<div class="mo">{len(change) - most} more lines</div>' if len(change) > most else ""
    return f'<div class="df">{rows}{more}</div>'


VERB = dict(read="read ", search="search ", agent="agent ", run="", edit="", write="")
OUTPUT = ["running 3 tests", "test queue_is_there_again ... ok", "test half_sent_goes_on ... FAILED", "", "assertion failed: left 0, right 65536", "  at tests/restart.rs:41"]


def result(r):
    if isinstance(r, tuple):
        return f'<b class="g">+{r[0]}</b>' + (f' <b class="b">−{r[1]}</b>' if r[1] else "")
    if r.startswith("!"):
        return '<b class="b">failed</b>'
    good = r.endswith("passed") or r.startswith("no ")
    return f'<b class="{"g" if good else "d"}">{esc(r)}</b>'


def step(k, what, r, open_=False, n=None):
    """One step on one line: what it touched, bright where it changed something, and what came of it."""
    bad = isinstance(r, str) and r.startswith("!")
    c = "text" if k in ("edit", "write") else "text-soft" if k in ("run", "agent") else "text-dim"
    inside = lines(patch(*r)) if isinstance(r, tuple) else '<div class="ot">' + "<br>".join(esc(l) or "&nbsp;" for l in (OUTPUT if bad else [what, str(r)])) + "</div>"
    under = f'<div class="wy">{esc(r[1:])}</div>' if bad else ""
    kind = "failed" if bad else {"write": "edit", "search": "read"}.get(k, k)
    return (
        f'<details class="st" data-kind="{kind}" data-k2="{k}"{" open" if open_ else ""}{f" data-n={n}" if n is not None else ""}><summary>'
        f'<span class="wt" style="color:{DUSK[c]}">{VERB[k]}{esc(what)}</span><span class="rs">{result(r)}</span>{under}</summary>{inside}</details>'
    )


def today_step(k, what, r):
    bad = isinstance(r, str) and r.startswith("!")
    if isinstance(r, tuple):
        return line(esc(what), "text-soft", end=result(r), cls="s0") + lines(patch(*r), 15)
    if len(what) + len(r) < 30 and not bad:
        return line(VERB[k] + esc(what), "text-soft", end=result(r), cls="s0")
    return line(VERB[k] + esc(what), "text-soft", cls="s0") + line(("failed: " if bad else "") + esc(r.lstrip("!")), "bad" if bad else "text-dim")


def groups():
    """The steps between one thing Claude said and the next."""
    made, now = [], []
    for s in STEPS:
        if s[0] == "say":
            made += [now, s[1]]
            now = []
        else:
            now.append(s)
    return [*made, now]


def count(steps):
    n = lambda *ks: sum(k in ks for k, *_ in steps)
    bad = sum(isinstance(r, str) and r.startswith("!") for *_, r in steps)
    edits = n("edit", "write")
    return f"{len(steps)} steps" + (f", {edits} edits" if edits else "") + (f', <b class="b">{bad} failed</b>' if bad else "")


def fold(steps, g, open_=False, opened=()):
    body = "".join(step(*s, open_=i in opened) for i, s in enumerate(steps))
    mark = icon("next", "text-dim", cls="ch")
    return f'<details class="tn"{" open" if open_ else ""}><summary>{line(count(steps), "text-dim", mark=mark)}</summary>{body}</details>'


# ---- the page round it
def shell(g, w=W, h=H, name="", lit=None, low=None):
    s = S(DUSK, h, w, dict(M=g["M"], C=g["C"], T=g["T"], X=w / 2, R=w - g["R"]), name=name)
    foot = h - 36
    s.rect(0, 0, w, h, "shade", True, k="bar")
    s.rect(0, TOP, w, foot - TOP, "ground", True, k="bar")
    n = round((w - 32) / 10.56)
    for y in (TOP, foot):
        band(s, y, 16, w - 16, n, lit=lit if y == TOP else low)
        for x in (8, w - 8):
            tile(s, x, y)
            turn(s, x, y, y == TOP)
    s.text(g["M"], 28, ("4:09", "text-soft"))
    s.text(w - g["R"], 28, ("84%", "text-soft"), to="r")
    s.rect(w / 2 - 54, h - 8, 108, 4, "text-dim", k="bar")
    s.at, s.leaves = foot, n
    return s


def title(s, g):
    s.icon("back", g["M"], 80, "text", to="l") if g is not TODAY else s.icon("back", 40, 80, "text")
    s.text(g["T"], 80, (TITLE, "text", "b"))
    s.text(g["T"], 100, (WHERE, "text-dim"))


def pane(s, g, edge="lip", working=True):
    """The prompt's pane at the foot, 184 high while an agent works. `edge`: how the conversation ends over it."""
    foot, x1 = s.at, s.g["R"]
    top = foot - 56 - (132 if working else 92) - (0 if edge == "lip" else 20)
    y = top + (0 if edge == "lip" else 20)
    if edge in ("lip", "shade"):
        s.rect(0, top, s.w, foot - top, "surface" if edge == "lip" else "shade", True, k="bar")
        for x in (8, s.w - 8):  # the lower corners' ground goes with it
            turn(s, x, foot, False)
        band(s, foot, 16, s.w - 16, round((s.w - 32) / 10.56))
        for x in (8, s.w - 8):
            tile(s, x, foot)
    b = y + 20
    if edge == "lip":  # the pane's edge is the headline's own line, and the word hangs from it
        c = "run" if working else "text-soft"
        _, _, _, xr = s.deva("कार्यरत" if working else "निर्देश", g["flush"], b, 20 / 0.638, c)
        s.rect(0, top, g["flush"], 1, c, k="lip")
        s.rect(xr, top, s.w - xr, 1, c, k="lip")
        s.text(xr + 12, b, ("working" if working else "your prompt", "text", "b"), k="inline")
        s.text(x1, b, ("4m 12s", "text-dim"), to="r") if working else None
    else:
        head(s, b, "working" if working else "prompt", "4m 12s" if working else "", "run" if working else "off", x0=g["flush"] if g is not TODAY else None, x1=x1)
    if working:
        b += 40
        s.sign("run", b)
        s.text(g["T"], b, ("cargo test --release", "text-soft"))
        s.icon("stop", x1, b, "text", to="r")
    b += 40
    s.icon("prompt", g["C"], b, "text")
    s.rect(g["T"], b - 13, 8, 16, "place", k="cursor")
    s.text(g["T"] + 16, b, ("and then?" if working else "what next?", "text-dim"), k="in")
    s.icon("mic", x1, b, "text-soft", to="r")
    s.icon("photo", x1 - 28, b, "text-soft", to="r")
    y = foot - 56
    s.rect(g["M"], y, x1 - g["M"], 1, "rule")
    s.icon("edits", g["C"], y + 28, "text-soft")
    s.text(g["T"], y + 28, ("accept edits", "text-soft"))
    s.effort(3, x1, y + 28)
    s.text(x1 - 30, y + 28, ("opus-5.6", "text-soft"), to="r", k="inr")
    return top


def screen(g, talk, edge="lip", working=True, w=W, h=H, scroll=0, over="", cls="", lit=30, bottom=None, name=""):
    s = shell(g, w, h, name, lit)
    title(s, g)
    top = pane(s, g, edge, working) if bottom is None else bottom(s, g)
    air = 12 if edge == "lip" else 0  # a word's vowel signs stand over the edge: no text comes so near
    end = f"data-scroll={scroll}"
    s.add(
        f'<div class="talk {cls}" {end} style="--m:{g["M"]}px;--c:{g["C"]}px;--t:{g["T"]}px;--r:{g["R"]}px;--f:{g["flush"]}px;top:120px;height:{top - 120 - air}px;width:{w}px">{talk}</div>{over}'
    )
    return s.html().replace('class="scr"', f'class="scr {cls}"', 1)


def excerpt(g, dense=True):
    """The same piece of the talk for each left side: the prompt, what Claude said, steps, a change, and a reply."""
    some = [s for s in STEPS if s[0] != "say"][13:21]
    steps = "".join(step(*s, open_=i == 2) for i, s in enumerate(some)) if dense else "".join(today_step(*s) for s in some)
    return asked(g) + said(PLAN) + f'<div class="gp">{steps}</div>' + said(DONE, "04:09")


def story(g, opened=False):
    a, plan, b, half, c = groups()
    return asked(g) + fold(a, g) + said(plan) + fold(b, g, opened, (11,) if opened else ()) + said(half) + fold(c, g) + said(DONE, "04:09")


def whole(g):
    """Today: everything at once, a change with its first fifteen lines."""
    return asked(g) + "".join(said(s[1]) if s[0] == "say" else today_step(*s) for s in STEPS) + said(DONE, "04:09")


def the_list(cls=""):
    n = 0
    out = ""
    for s in STEPS:
        if s[0] == "say":
            out += f'<div class="mk">{esc(s[1].split(". ")[0])}</div>'
        else:
            out += step(*s, n=n)
            n += 1
    return out


FILTER = '<div class="fi"><a class="on" data-f="">all 42</a><a data-f="edit">edits 15</a><a data-f="failed">failed 5</a><a data-f="agent">agents 3</a></div>'


def sheet(g, w=W, h=660):
    s = S(DUSK, h, w, dict(M=g["M"], C=g["C"], T=g["T"], X=w / 2, R=w - g["R"]))
    s.rect(0, 0, w, h, "shade", True, k="bar")
    s.rect(0, 20, w, h - 56, "ground", True, k="bar")
    n = round((w - 32) / 10.56)
    for y in (20, h - 36):
        band(s, y, 16, w - 16, n)
        for x in (8, w - 8):
            tile(s, x, y)
            turn(s, x, y, y == 20)
    s.text(g["flush"], 64, ("steps", "text", "b"))
    s.icon("down", s.g["R"], 64, "text", to="r")
    s.add(
        f'<div class="list" style="--m:{g["M"]}px;--c:{g["C"]}px;--t:{g["T"]}px;--r:{g["R"]}px;--f:{g["flush"]}px"><div style="position:absolute;top:76px;width:100%">{FILTER}</div>'
        f'<div class="talk" data-scroll="0" style="top:116px;height:{h - 36 - 116 - 56}px;width:{w}px">{the_list()}</div></div>'
    )
    y = h - 36 - 56
    s.rect(g["M"], y, s.g["R"] - g["M"], 1, "rule")
    s.add(f'<div class="jp" style="top:{y + 1}px;padding:0 {g["R"]}px 0 {g["M"]}px"><a data-j="-1">{icon("down", "text-soft", cls="upw")} failure before</a><a data-j="1">next failure {icon("down", "text-soft")}</a></div>')
    return s.html()


def handle(s, g):
    """The pane with the steps' own line over what it does now: a drag or a tap on it opens them."""
    top = pane(s, g, "lip")
    y = top - 40
    s.rect(0, y, s.w, 40, "surface", True, k="bar")
    s.rect(0, y, s.w, 1, "text-soft", True, k="lip")
    s.text(g["flush"], y + 25, ("42 steps", "text", "b"), (", 15 edits, ", "text-dim"), ("5 failed", "bad"))
    s.add(f'<span style="position:absolute;right:{g["R"]}px;top:{y + 12}px">{icon("down", "text", cls="upw")}</span>')
    s.add(f'<a class="hd" style="top:{y}px"></a>')
    return y


def with_sheet(g, open_):
    a, plan, b, half, c = groups()
    talk = asked(g) + said(plan) + said(half) + said(DONE, "04:09")
    return screen(g, talk, cls="hs" + (" up" if open_ else ""), bottom=handle, over=f'<div class="shw"><a class="dim"></a>{sheet(g)}</div>')


def came(g):
    """Not in order but by what came of it: files, checks in all their tries, agents."""
    files, checks, agents, looks = {}, {}, [], 0
    for k, what, r in STEPS:
        if k in ("edit", "write"):
            files.setdefault(what, []).append(r)
        elif k == "run":
            checks.setdefault(what.split(" -- ")[0].replace("RUST_LOG=debug ", ""), []).append(r)
        elif k == "agent":
            agents.append((what, r))
        elif k != "say":
            looks += 1
    o = '<div class="hh">changed <b class="g">+313</b> <b class="b">−41</b></div>'
    for f, rs in files.items():
        a, m = sum(r[0] for r in rs), sum(r[1] for r in rs)
        o += f'<details class="st"><summary><span class="wt" style="color:{DUSK["text"]}">{f}</span><span class="rs"><b class="d">{f"{len(rs)} times  " if len(rs) > 1 else ""}</b>{result((a, m))}</span></summary>{"".join(lines(patch(*r), 6) for r in rs)}</details>'
    o += '<div class="hh">run</div>'
    for f, rs in checks.items():
        t = "".join('<b class="b">×</b> ' if r.startswith("!") else '<b class="g">✓</b> ' for r in rs)
        last = next((r[1:] for r in reversed(rs) if r.startswith("!")), "")
        o += f'<details class="st"><summary><span class="wt" style="color:{DUSK["text-soft"]}">{esc(f)}</span><span class="rs">{t}</span></summary>{"".join(f"<div class=ot>{esc(r.lstrip(chr(33)))}</div>" for r in rs)}</details>'
    o += '<div class="hh">asked other agents</div>'
    for f, r in agents:
        o += f'<details class="st"><summary><span class="wt" style="color:{DUSK["text-soft"]}">{esc(f)}</span></summary><div class="ot">{r}</div></details>'
    o += f'<div class="hh">looked at {looks} files and searches</div>'
    return asked(g) + f'<details class="tn" open><summary>{line("worked for 4m 12s, 42 steps", "text-dim", mark=icon("next", "text-dim", cls="ch"))}</summary>{o}</details>' + said(DONE, "04:09")


def two_panes(g):
    """Unfolded: the talk at the left, its steps in a pane of their own, and what Claude said goes to its steps."""
    a, plan, b, half, c = groups()
    left = WIDE // 2
    s = shell(g, WIDE, TALL, lit=60)
    title(s, g)
    foot = s.at
    jump = lambda steps, k: f'<a class="go" data-to="{k}">{line(count(steps), "text-dim", mark=icon("next", "text-dim"))}</a>'
    talk = asked(g) + jump(a, 0) + said(plan) + jump(b, 1) + said(half) + jump(c, 2) + said(DONE, "04:09")
    half_s = S(DUSK, TALL, left, dict(M=g["M"], C=g["C"], T=g["T"], X=left / 2, R=left - g["R"]))
    half_s.at = foot
    top = pane_only(half_s, g)
    v = f'--m:{g["M"]}px;--c:{g["C"]}px;--t:{g["T"]}px;--r:{g["R"]}px;--f:{g["flush"]}px'
    s.add(f'<div style="position:absolute;left:0;top:0;width:{left}px;height:{TALL}px">{"".join(half_s.u)}{"".join(half_s.o)}</div>')
    s.add(f'<div class="talk" data-scroll="0" style="{v};top:116px;height:{top - 124}px;width:{left}px">{talk}</div>')
    s.rect(left, 47, 1, foot - 54, "rule")
    s.add(
        f'<div class="list" style="{v};left:{left}px;width:{WIDE - left}px"><div style="position:absolute;top:60px;width:100%">{FILTER}</div>'
        f'<div class="talk" data-scroll="0" style="top:116px;height:{foot - 116 - 8}px;width:{WIDE - left}px">{the_list()}</div></div>'
    )
    return s.html()


def pane_only(s, g):
    band_, tile_, turn_ = globals()["band"], globals()["tile"], globals()["turn"]
    none = lambda *a, **k: None
    globals().update(band=none, tile=none, turn=none)
    top = pane(s, g, "lip")
    s.u = [u for u in s.u]
    globals().update(band=band_, tile=tile_, turn=turn_)
    return top


# ---- the line of a new session
def inbox_foot(take):
    g = TODAY | dict(M=20, C=32, T=56, flush=56)
    h = 300
    s = S(DUSK, h, W, dict(M=20, C=32, T=56, X=W / 2, R=W - 20))
    foot = h - 36
    s.rect(0, 0, W, h, "shade", True, k="bar")
    s.rect(0, 0, W, foot, "ground", True, k="bar")
    n = round((W - 32) / 10.56)
    band(s, foot, 16, W - 16, n, lit=4)
    for x in (8, W - 8):
        tile(s, x, foot)
        turn(s, x, foot, False)
    for i, t in enumerate(("agents", "yajna", "machines", "more")):
        s.text(16 + 82 * (i + 0.5), foot - 28, (t, "text" if i == 0 else "text-dim", "b" if i == 0 else ""), to="c", k="tab")
    y = foot - 56 - (56 if take != "sheet" else 60)
    s.sign("ready", 28)
    s.text(56, 28, ("Why the nightly import is slow", "text", "b"))
    s.text(56, 48, ("It is a missing index on accou…", "text-soft"))
    s.seal("kestrel", 18, 56, 72 - MID)
    s.text(82, 72, ("kestrel", "text-soft"), k="inline")
    s.text(56, 112, ("Write the release notes for 2.4", "text", "b"))
    s.sign("ready", 112)
    b = y + 24
    if take == "line":  # one line high in two: the word, and where; the arrow says which way it goes
        s.rect(0, y, W, 56, "surface", k="bar")
        s.rect(0, y, W, 1, "text-soft", k="lip")
        _, _, _, xr = s.deva("नव सत्र", 56, b + 9, 15 / 0.638, "text", wdth=92)
        s.text(xr + 12, b + 9, ("new session", "text", "b"), k="inline")
        s.add(f'<span style="position:absolute;left:24px;top:{b - 4}px">{icon("down", "text", cls="upw")}</span>')
        s.text(W - 20, b + 9, ("heron", "text-dim"), to="r", k="inr")
        s.seal("heron", 18, W - 20 - 5 * CW - 8, b + 4, to="r", free=True)
    if take == "sheet":  # the sheet's own upper border shows
        s.rect(0, y, W, 60, "shade", k="bar")
        s.rect(0, y + 14, W, 46, "ground", k="bar")
        band(s, y + 14, 16, W - 16, n)
        for x in (8, W - 8):
            tile(s, x, y + 14)
        _, _, _, xr = s.deva("नव सत्र", 56, y + 46, 15 / 0.638, "text", wdth=92)
        s.text(xr + 12, y + 46, ("new session", "text", "b"), k="inline")
        s.add(f'<span style="position:absolute;left:24px;top:{y + 33}px">{icon("down", "text", cls="upw")}</span>')
        s.text(W - 20, y + 46, ("heron", "text-dim"), to="r", k="inr")
        s.seal("heron", 18, W - 20 - 5 * CW - 8, y + 41, to="r", free=True)
    s.rect(20, foot - 56, W - 40, 1, "rule")
    return s.html()


STYLE = f"""
.scr .talk{{position:absolute;overflow-y:auto;scrollbar-width:none;overscroll-behavior:contain}}.talk::-webkit-scrollbar{{display:none}}
.scr i.sg{{position:absolute;left:calc(var(--c) - 12px);width:24px;height:20px;display:flex;align-items:center;justify-content:center}}
.ln{{position:relative;display:flex;gap:8px;padding:0 calc(var(--r) - 1px) 0 calc(var(--t) - 1px);line-height:20px;white-space:pre-wrap}}.ln.fl{{padding-left:calc(var(--f) - 1px)}}
.ln .wh{{flex:1;min-width:0;overflow-wrap:anywhere}}.ln .en{{color:{DUSK["text-dim"]};white-space:pre}}.ln.li .wh{{padding-left:17px;text-indent:-17px}}
.say_{{padding:12px 0 16px}}.say_ .p+.p,.say_ .li+.p,.say_ .p+.li{{margin-top:10px}}.own{{background:{DUSK["surface"]};padding:10px 0;margin:4px 0 8px}}
.scr b{{font-weight:600;color:{DUSK["text"]}}}.scr b.g,.scr b.b,.scr b.d{{font-weight:400}}.scr b.g{{color:{DUSK["run-bright"]}}}.scr b.b{{color:{DUSK["bad"]}}}.scr b.d{{color:{DUSK["text-dim"]}}}
.s0{{margin-top:4px}}.scr details>summary{{list-style:none;cursor:pointer}}.scr summary::-webkit-details-marker{{display:none}}
.st>summary{{display:flex;gap:0 10px;align-items:center;flex-wrap:wrap;padding:6px calc(var(--r) - 1px) 6px calc(var(--f) - 1px);white-space:pre}}.st .wt{{flex:1 1 0;min-width:0;overflow:hidden;text-overflow:ellipsis}}.st .rs{{flex:none;max-width:46%;overflow:hidden;text-overflow:ellipsis}}
.st[open]>summary{{background:{DUSK["surface"]}}}.st>summary:active{{background:{DUSK["surface"]}}}.st .wy{{flex:0 0 100%;color:{DUSK["bad"]};overflow:hidden;text-overflow:ellipsis}}
.ot{{padding:4px var(--r) 10px calc(var(--f) - 1px);color:{DUSK["text-soft"]};white-space:pre-wrap}}
.df{{margin:2px 0 8px;overflow:hidden}}.df div{{height:20px;white-space:pre;padding-left:calc(var(--f) - 1px);overflow:hidden}}.scr .df i{{position:static;display:inline-block;width:17px;font-style:normal}}
.df .ad{{background:{DUSK["run-wash"]};color:{DUSK["run-bright"]}}}.df .rm{{background:{DUSK["bad-wash"]};color:{DUSK["bad"]}}}.df .mo{{color:{DUSK["text-dim"]};height:28px;line-height:28px}}
.g72 .df i{{margin-left:-36px;width:36px}}.g72 .df div{{margin-left:20px;padding-left:51px;margin-right:20px}}
.tn>summary .ln{{padding-top:8px;padding-bottom:8px}}.tn .ch{{transition:transform .15s}}.tn[open]>summary .ch{{transform:rotate(90deg)}}.tn>summary{{margin:2px 0}}.upw{{transform:rotate(180deg)}}
.mk{{padding:14px var(--r) 4px calc(var(--f) - 1px);color:{DUSK["text-dim"]};white-space:nowrap;overflow:hidden;text-overflow:ellipsis;border-top:1px solid {DUSK["rule"]};margin-top:8px}}.hh{{padding:14px var(--r) 2px calc(var(--f) - 1px);color:{DUSK["text-dim"]}}}
.fi{{display:flex;gap:16px;padding:0 var(--r) 0 calc(var(--f) - 1px);white-space:pre}}.fi a,.jp a{{color:{DUSK["text-dim"]};line-height:40px;cursor:pointer;text-decoration:none}}.fi a.on{{color:{DUSK["text"]};font-weight:600}}
.jp{{position:absolute;left:0;right:0;display:flex;justify-content:space-between}}.jp a{{line-height:52px;color:{DUSK["text-soft"]}}}.jp svg{{vertical-align:-3px}}.list{{position:absolute;inset:0}}
.shw{{position:absolute;inset:0;visibility:hidden}}.shw .dim{{position:absolute;inset:0;background:{DUSK["ground"]};opacity:0;transition:opacity .25s}}.shw>.scr{{position:absolute;bottom:0;transform:translateY(100%);transition:transform .25s}}
.hs.up .shw{{visibility:visible}}.hs.up .dim{{opacity:.72}}.hs.up .shw>.scr{{transform:none}}.hd{{position:absolute;left:0;right:0;height:40px;cursor:pointer}}.go{{cursor:pointer;display:block}}.go .ln{{padding-top:8px;padding-bottom:8px}}
.hot{{outline:1px solid {DUSK["bad"]};outline-offset:-1px}}.row{{gap:40px 32px}}figcaption{{max-width:360px;min-height:104px}}.wd figcaption{{max-width:690px;min-height:20px}}.pick{{color:{DUSK["run-bright"]}}}
.scr{{border-radius:0}}h2 small{{font-weight:400;color:{DUSK["text-dim"]}}}.bar{{height:10px;background:{DUSK["run"]};display:inline-block;vertical-align:middle;margin-right:10px}}
"""
SCRIPT = """
document.querySelectorAll('.talk').forEach(t=>{if(t.dataset.scroll>0)t.scrollTop=+t.dataset.scroll;if(t.dataset.scroll<0)t.scrollTop=1e6});
document.querySelectorAll('.list').forEach(l=>{const t=l.querySelector('.talk');let at=-1;
 l.querySelectorAll('.fi a').forEach(a=>a.onclick=()=>{l.querySelectorAll('.fi a').forEach(b=>b.classList.toggle('on',a==b));t.querySelectorAll('.st').forEach(s=>s.style.display=!a.dataset.f||s.dataset.kind==a.dataset.f?'':'none');t.querySelectorAll('.mk').forEach(m=>m.style.display=a.dataset.f?'none':'');t.scrollTop=0});
 l.parentNode.querySelectorAll('.jp a').forEach(a=>a.onclick=()=>{const f=[...t.querySelectorAll('[data-kind=failed]')];at=Math.max(0,Math.min(f.length-1,at+ +a.dataset.j));f.forEach((x,i)=>{x.open=i==at});t.scrollTo({top:f[at].offsetTop-40,behavior:'smooth'})})});
document.querySelectorAll('.hs').forEach(h=>{h.querySelector('.hd').onclick=()=>h.classList.add('up');h.querySelector('.dim').onclick=()=>h.classList.remove('up')});
document.querySelectorAll('.go').forEach(g=>g.onclick=()=>{const t=g.closest('.scr').querySelector('.list .talk'),m=t.querySelectorAll('.mk'),k=+g.dataset.to;t.scrollTo({top:k?m[k-1].offsetTop:0,behavior:'smooth'})});
"""


def sections(p):
    from gallery import wide

    now = OUT / "today"
    here = lambda n, c, w=344: fig(c, picture(now / f"{n}.png", w, 88, c)) if (now / f"{n}.png").exists() else ""
    yield f"""<header>{art.svg(56, 56, f'<g fill="{p["text"]}">{art.wheel_body(192)}</g>', vb="-50 -50 100 100")}<h1>A session on the phone: its left side, its steps, its edge</h1>
<p>One long task in every picture: 42 steps, 15 of them edits, 5 that failed, and three times Claude said something. “Today” is the build on your phone, from an emulator at the Fold’s size. The drawn screens scroll and open: touch a line.</p>
<h3>To answer by looking</h3><ol><li><a href="#left">The left side: which of the three?</a> We would take the first.</li><li><a href="#steps">The steps: opened in their place, in a sheet, or by what came of them?</a> We would take the first folded, and the pane unfolded.</li><li><a href="#edge">The edge over “working”: is the lit lip enough?</a> It is in the next build.</li><li><a href="#new">The line of a new session: the lip, or the sheet’s own border?</a> The lip is in the next build.</li></ol></header>"""
    n = lambda g: int((W - g["R"] - g["flush"] + 2) / CW)
    yield (
        f'<section id="left"><h2>1. The left side</h2><p>Today 72 of the folded phone’s 344 go to a column that is empty on most lines. What is left holds {n(TODAY)} letters.</p>'
        + row(
            here("today-top", f"<b>Today.</b> Text from 72. {n(TODAY)} letters on a line."),
            fig(f'<b>A. At the margin.</b> <span class="pick">Our pick.</span> Text, steps and code begin at the page’s own margin; only a line that has a sign stands in, behind it. {n(MARGIN)} letters.', screen(MARGIN, excerpt(MARGIN))),
            fig(f"<b>B. A narrow gutter.</b> As today, one edge for all text, at 46. {n(GUTTER)} letters. The calmest edge, and still a column that is mostly empty.", screen(GUTTER, excerpt(GUTTER))),
            fig(f"<b>C. No signs.</b> What you said lies on a band, as in Claude Code’s terminal; code runs from edge to edge. {n(BARE)} letters. The most room, and the prompt’s chevron is gone from the talk.", screen(BARE, excerpt(BARE))),
        )
        + "</section>"
    )
    yield (
        '<section id="steps"><h2>2. The steps of a task</h2><p>What makes them hard today, on this task: worked out from the design’s distances it is 12.7 screens long; 71% of that height is changed lines; four or five steps show at a time; a step that failed looks like any other until you are on it. Folded, the turn hides all 42 steps and what Claude said between them.</p>'
        + row(
            here("today-mid", "<b>Today, open.</b> A change shows its first 15 lines, each time."),
            here("today-done", "<b>Today, at the end.</b> The reply, with the last of its steps over it."),
            fig('<b>A. Folds between what Claude said.</b> <span class="pick">Our pick.</span> The talk is the story, and the steps are under it, stretch by stretch. This is the whole task.', screen(MARGIN, story(MARGIN), scroll=60)),
            fig("<b>A, one stretch open.</b> One line a step: what was changed is bright, reading is dim, a failure says why. Touch one and it alone opens.", screen(MARGIN, story(MARGIN, True), scroll=420)),
        )
        + row(
            fig("<b>B. The steps in a sheet.</b> The talk is only talk. A line over the pane says how many steps and how many failed; it opens…", with_sheet(MARGIN, False)),
            fig("<b>B, the sheet.</b> …the list, with words that sift it, and two ways to go from failure to failure. Three and a half screens in all. Try them.", with_sheet(MARGIN, True)),
            fig("<b>C. By what came of it.</b> No longer in order: files with their sum, commands with every try, agents. Good for “what did it do”, poor for “how did it get there”.", screen(MARGIN, came(MARGIN))),
        )
        + "<h3>Unfolded</h3>"
        + fig("<b>The steps in a pane of their own.</b> <span class='pick'>Our pick.</span> A line of the talk goes to its steps at the right. The same list as in the sheet.", wide(two_panes(MARGIN)), "wd")
        + here("today-wide", "<b>Today, unfolded, the session whole.</b>", 690).replace("<figure class=\"\"", '<figure class="wd"')
        + "</section>"
    )
    yield (
        '<section id="edge"><h2>3. The edge over “working”</h2><p>Today the pane has the conversation’s own ground and begins with a hairline that stops at the word. Text cut in the middle of a line, a strip that says “the latest”, the hairline and the word follow each other in 60 px, none stronger than the next.</p>'
        + row(
            here("today-mid", "<b>Today.</b>"),
            fig('<b>A lit lip.</b> <span class="pick">Our pick, in the next build.</span> The pane lies on a surface of its own from edge to edge, as the line of a new session does, and the word hangs from its lit edge. Nothing comes nearer to it than 12.', screen(MARGIN, story(MARGIN, True), scroll=560)),
            fig("<b>The strip’s shade.</b> The pane has the colour that stands outside the borders, without a line.", screen(MARGIN, story(MARGIN, True), "shade", scroll=560)),
        )
        + "</section>"
    )
    yield (
        '<section id="new"><h2>4. A new session</h2><p>The arrow points where it goes. One line in place of two: where it will start is said in short at the right, and in full in the sheet. A tap or a drag opens the sheet under the finger.</p>'
        + row(
            here("today-new", "<b>Today.</b>"),
            fig('<b>The lip.</b> <span class="pick">Our pick, in the next build.</span>', inbox_foot("line")),
            fig("<b>The sheet’s own border.</b> It shows that a sheet lies there; with the page’s border it makes two bands close together.", inbox_foot("sheet")),
        )
        + "</section>"
    )


def run():
    p, out = DUSK, OUT / "steps.html"
    out.write_text(
        '<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>saarthi: a session on the phone</title>'
        f"<style>{faces()}{CSS}{css(p)}{STYLE}</style><body>{''.join(sections(p))}<script>{SCRIPT}</script></body></html>"
    )
    print(out, f"{out.stat().st_size / 1e6:.1f} MB")
    return 0
