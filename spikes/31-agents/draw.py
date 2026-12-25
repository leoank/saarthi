#!/usr/bin/env python3
"""The agents of a session, drawn for the owner to choose from (ADR-0104): the talk with them in it, their list, one agent's
conversation, the session's card, and the same in the terminal. One file, all names invented.

It draws with the design branch's tools, whose conversation page is newer than main's. TOOLS=<a copy of its design/tools>, and the
Python, fonts and Chrome of `nix run .#design`; DESIGN_OUT=<a scratch directory>."""

import os
import sys
import textwrap
from pathlib import Path

sys.path.insert(0, os.environ["TOOLS"])
import art
import terminal
import tui
from browser import Browser
from chrome import OUT, faces
from gallery import css, fig, picture, row
from grid import CSS, CW, MID, S
from parts import band, tile, turn
from steps import DUSK, MARGIN, SCRIPT, STYLE, W, esc, icon, line, result, said, sheet, shell
from talk import MORE as STRAND
from talk import one
from theme import load

G = MARGIN
TITLE, WHERE = "Keep uploads across a restart", "parcel:durable-queue on heron"
WHO, HOW, OLD, IN = "Who calls Queue::push", "How servers answer a resumed upload", "What old queue files look like", "Read the servers' release notes"
PROMPT = "Uploads must survive a restart. Keep the queue on disk, and move the old one over."
PLAN = "Three things to find out first. An agent is on each; I write the new queue meanwhile."
REPORT = "Seven callers in four files. All of them push, and none reads the queue back, so its order is free to change. The one in `src/watch.rs` pushes from a signal handler, which must not touch the disk."
MORE_ = "Does anything push before the folder exists?"
BACK = "No. Both ways to start make the folder first."
NOW = "The queue is on disk and its callers are safe. I go on with the old files when both agents are back."
ARROWS = dict(to="M2 8H14M9.5 3.5L14 8L9.5 12.5", of="M14 8H2M6.5 3.5L2 8L6.5 12.5")


def arrow(way, c="text-soft"):
    return f'<svg width="16" height="16" viewBox="0 0 16 16"><path d="{ARROWS[way]}" fill="none" stroke="{DUSK[c]}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>'


def wheel(size=16):
    return f'<svg width="24" height="24">{art.mark("run", 12, 12, DUSK, s=size)}</svg>'


def words(text, c="text-soft", most=0, rest=""):
    """Text under a line with a sign, from the text's edge, folded to `most` lines."""
    t = esc(text)
    for piece in t.split("`")[1::2]:
        t = t.replace(f"`{piece}`", f"<b>{piece}</b>", 1)
    clamp = f"display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:{most};overflow:hidden" if most else ""
    more = f'<div class="wr" style="color:{DUSK["text-dim"]}">{rest}</div>' if rest else ""
    return f'<div class="wr" style="color:{DUSK[c]};{clamp}">{t}</div>{more}'


STATE = dict(works=("", "run-bright"), done=("reported", "text-dim"), limit=("limit reached", "bad"), stopped=("stopped", "text-dim"))


def agent(name, state, cls="li2"):
    """An agent where it was started: its state is said here, and moves on by itself."""
    end = f'<b style="font-weight:400;color:{DUSK[STATE[state][1]]}">{STATE[state][0] or "works"}</b>'
    mark = wheel() if state == "works" else icon("agent", "bad" if state == "limit" else "text-soft")
    return f'<div class="sx {cls}">{line(esc(name), "text" if state == "works" else "text-soft", mark=mark, end=end)}</div>'


def letter(way, name, text, most=0, rest="", end=""):
    """A message between Claude and an agent: whose it is, and its words under it."""
    return f'<div class="lt">{line(esc(name), "text", mark=arrow(way), end=end, cls="nm")}{words(text, "text-soft", most, rest)}</div>'


def asked():
    return f'<div class="say_">{line(esc(PROMPT), mark=icon("prompt", "text-soft"))}</div>'


FOLD = lambda t: line(t, "text-dim", mark=icon("next", "text-dim"), cls="fo")
STARTS = lambda first="done": "".join((agent(WHO, first), agent(HOW, "works"), agent(OLD, "limit")))


def in_order():
    return (
        asked() + said(PLAN) + STARTS() + FOLD("9 steps, 4 edits") + letter("of", WHO, REPORT, 3, "6 more lines", "1m 40s")
        + said("Good: they only push. One thing more.") + letter("to", WHO, MORE_) + FOLD("14 steps, 6 edits") + letter("of", WHO, BACK, end="22s") + said(NOW, "04:09")
    )


def gathered():
    def thread(name, state, end, body):
        c = STATE[state][1]
        mark = wheel() if state == "works" else icon("agent", "bad" if state == "limit" else "text-soft")
        return f'<div class="sx li2 th">{line(esc(name), "text", mark=mark, end=f"""<b style="font-weight:400;color:{DUSK[c]}">{end}</b>""")}{body}</div>'

    small = lambda way, t, most=0: f'<div class="sm"><span>{arrow(way, "text-dim")}</span>{words(t, "text-soft", most)}</div>'
    back = lambda n: line(f"{esc(n)} answered", "text-dim", mark=icon("up", "text-dim"), cls="fo")
    return (
        asked() + said(PLAN)
        + thread(WHO, "done", "2m 02s", small("of", REPORT, 3) + small("to", MORE_) + small("of", BACK))
        + thread(HOW, "works", "works", words("reads docs/tus.md", "text-dim"))
        + thread(OLD, "limit", "limit reached", words("You've hit your 5-hour limit", "bad"))
        + FOLD("9 steps, 4 edits") + back("Who calls Queue::push") + said("Good: they only push. One thing more.") + FOLD("14 steps, 6 edits") + back("Who calls Queue::push") + said(NOW, "04:09")
    )


def frame_of(s, top):
    foot = s.at
    for x in (8, s.w - 8):
        s.rect(x - 7, foot - 30, 14, 24, "ground", k="bar")
    s.rect(20, top, s.w - 40, 1, "ground", True, k="bar")
    d = f"M.5 {foot - top - 6}V12.5Q.5 .5 12.5 .5M{s.w - 28.5} .5Q{s.w - 16.5} .5 {s.w - 16.5} 12.5V{foot - top - 6}"
    s.add(art.svg(s.w - 16, foot - top, f'<path d="{d}" fill="none" stroke="{DUSK["text-dim"]}"/>', 8, top))


def headline(s, top, word, name, c, end="", size=20):
    """A Hindi word that hangs from the pane's own edge, which goes on at its right."""
    b = top + 20
    _, _, _, xr = s.deva(word, G["flush"], b, size / 0.638, c)
    s.rect(xr, top, s.w - 20 - xr, 1, "text-dim", k="lip")
    s.text(xr + 12, b, (name, "text", "b"), k="inline")
    if end:
        s.text(s.w - G["R"], b, (end, "text-dim"), to="r")
    return b


def pane(kind):
    """The prompt's pane while the turn is over and agents work: `prompt`, it is the person's; `agents`, it is theirs."""

    def draw(s, _):
        foot, x1 = s.at, s.w - G["R"]
        top = foot - 56 - 132
        frame_of(s, top)
        b = headline(s, top, *(("निर्देश", "your prompt", "text-soft") if kind == "prompt" else ("दल", "2 agents at work", "run")), end="" if kind == "prompt" else "6m 20s")
        b += 40
        s.sign("run", b)
        s.text(G["T"], b, ("2 agents at work" if kind == "prompt" else "reads docs/tus.md", "text" if kind == "prompt" else "text-soft"))
        s.icon("up", x1, b, "text", to="r")
        b += 40
        s.icon("prompt", G["C"], b, "text")
        s.rect(G["T"], b - 13, 8, 16, "place", k="cursor")
        s.text(G["T"] + 16, b, ("what next?" if kind == "prompt" else "and then?", "text-dim"), k="in")
        s.icon("mic", x1, b, "text-soft", to="r")
        s.icon("photo", x1 - 28, b, "text-soft", to="r")
        y = foot - 56
        s.rect(G["M"], y, x1 - G["M"], 1, "rule")
        s.icon("edits", G["C"], y + 28, "text-soft")
        s.text(G["T"], y + 28, ("accept edits", "text-soft"))
        s.effort(3, x1, y + 28)
        s.text(x1 - 30, y + 28, ("opus-5.6", "text-soft"), to="r", k="inr")
        return top - 8

    return draw


def ledge(state):
    """Under an agent's conversation: how it is, and that nobody writes here."""

    def draw(s, _):
        foot, x1 = s.at, s.w - G["R"]
        top = foot - 76
        frame_of(s, top)
        s.rect(20, top, s.w - 40, 1, "text-dim", k="lip")
        b = top + 32
        if state == "works":
            s.sign("run", b)
            s.text(G["T"], b, ("works", "run-bright"))
            s.text(x1, b, ("2m 10s", "text-dim"), to="r")
            s.text(G["T"], b + 24, ("reads docs/tus.md", "text-soft"))
        else:
            s.icon("agent", G["C"], b, "text-soft")
            s.text(G["T"], b, ("reported", "text"))
            s.text(x1, b, ("2m 02s", "text-dim"), to="r")
            s.text(G["T"], b + 24, ("woken once, 18 steps, 61k tokens", "text-dim"))
        return top - 8

    return draw


def page(talk, bottom, title=TITLE, under=WHERE, scroll=0, lit=30):
    s = shell(G, W, 880, "", lit)
    s.icon("back", G["M"], 80, "text", to="l")
    s.text(G["T"], 80, (title if len(title) < 36 else title[:34] + "…", "text", "b"))
    s.text(G["T"], 100, (under, "text-dim"))
    top = bottom(s, G)
    v = f'--m:{G["M"]}px;--c:{G["C"]}px;--t:{G["T"]}px;--r:{G["R"]}px;--f:{G["flush"]}px'
    s.add(f'<div class="talk" data-scroll="{scroll}" style="{v};top:120px;height:{top - 124}px;width:{W}px">{talk}</div>')
    return s.html()


def one_agent(over=True):
    """An agent's own page: what it was told, what it did, what it says; as a session's, and nobody writes in it."""
    step = lambda *s: one(*s, cls="li2")
    if not over:
        ask = "Find out what a server answers when a half-sent upload is taken up again, and from which byte we have to go on. Read our docs first, then the protocol's."
        done = (("search", "resume in docs", "5 matches"), ("read", "docs/upload.md", "142 lines"), ("run", "curl -sI -X HEAD localhost:8080/files/7", "9 lines"))
        return (
            letter("to", "Claude asked", ask) + "".join(step(*s) for s in done) + agent(IN, "works")
            + said("Our server answers 308 with the last byte it has. The protocol has a newer way; an agent reads up on it.") + step("read", "docs/tus.md", "…")
        )
    first = letter("to", "Claude asked", "Find every caller of Queue::push in this repository. For each say the file, whether it reads the queue back, and what thread it is on. Change nothing.", 4)
    return (
        first + FOLD("16 steps") + letter("of", "Its report", REPORT.replace("`", ""), 5, "4 more lines", "1m 40s")
        + letter("to", "Claude asked", MORE_) + step("read", "src/main.rs", "120 lines") + step("read", "src/watch.rs", "96 lines") + letter("of", "Its report", BACK, end="22s")
    )


def listed():
    """The sheet with a session's agents: those at work first; one started by another hangs under it."""
    h = 560
    s = S(DUSK, h, W, dict(M=20, C=28, T=48, X=W / 2, R=W - 20))
    s.rect(0, 0, W, h, "shade", True, k="bar")
    s.rect(0, 20, W, h - 56, "ground", True, k="bar")
    for y in (20, h - 36):
        band(s, y, 16, W - 16, round((W - 32) / 10.56))
        for x in (8, W - 8):
            tile(s, x, y)
            turn(s, x, y, y == 20)
    b = headline(s, 48, "दल", "agents", "run", "2 at work, 188k tokens") + 40
    rows = (
        (0, "run", HOW, "2m 10s", "reads docs/tus.md", "text-soft", "31k tokens, opus-5.6, general-purpose"),
        (1, "run", IN, "40s", "searches the web: tus 2.0 offset", "text-soft", "8k tokens, haiku-5.5, Explore"),
        (0, "limit", OLD, "3m 05s", "You've hit your 5-hour limit", "bad", "88k tokens, opus-5.6, general-purpose"),
        (0, "done", WHO, "2m 02s", "No. Both ways to start make the folder first.", "text-soft", "61k tokens, haiku-5.5, Explore"),
    )
    last = None
    for deep, state, name, age, now, c, facts in rows:
        x = 20 * deep
        most = int((W - 20 - 48 - x) / CW)
        cut = lambda t, n: t if len(t) <= n else t[: n - 1] + "…"
        if deep:
            s.rect(28, last + 10, 1, b - MID - last - 10, "rule-strong")
            s.rect(28, b - MID, 10, 1, "rule-strong")
        if state == "run":
            s.sign("run", b, x=28 + x)
        else:
            s.icon("agent", 28, b, "bad" if state == "limit" else "text-soft")
        s.text(48 + x, b, (cut(name, most - len(age) - 2), "text", "b"))
        s.text(W - 20, b, (age, "text-dim"), to="r", k="inr")
        s.text(48 + x, b + 20, (cut(now, most), c))
        s.text(48 + x, b + 40, (cut(facts, most), "text-dim"))
        last = b + 4
        b += 80
    return s.html()


def cards(kind):
    """The session in the list of agents, its turn over and two agents at work."""
    h = 300
    s = S(DUSK, h, W, dict(M=20, C=32, T=56, X=W / 2, R=W - 20))
    s.rect(0, 0, W, h, "ground", True, k="bar")
    _, _, _, xr = s.deva("कार्यरत", 56, 40, 20 / 0.638, "run")
    s.rect(20, 20, W - 40, 1, "rule-strong", True)
    s.text(xr + 12, 40, ("working", "text", "b"), k="inline")
    s.text(W - 20, 40, ("2", "run", "b"), to="r")

    def one_(b, name, age, second, c, where, at, tail=None):
        s.sign("run", b)
        s.text(56, b, (name, "text", "b"))
        s.text(W - 20, b, (age, "text-dim"), to="r", k="inr")
        s.text(56, b + 20, (second, c))
        s.seal(at, 18, 56, b + 44 - MID)
        s.text(82, b + 44, (at, "text-soft"), (f"  {where}", "text-dim"), k="inline")
        if tail:
            s.text(W - 20, b + 44, (tail, "run-bright"), to="r", k="inr")

    agents = ("2 agents at work", "run-bright") if kind == "count" else ("The queue is on disk and its ca…", "text-soft")
    one_(80, TITLE if len(TITLE) < 31 else TITLE[:28] + "…", "4m", *agents, "parcel", "heron", None if kind == "count" else "2 agents")
    one_(168, "Backfill thumbnails for old…", "1h", "4,120 of 9,800 done and no fai…", "text-soft", "darkroom", "kestrel")
    return s.html()


# ---- the terminal
T_NAMES = ((WHO, "reported", "text-dim", "done"), (HOW, "works", "run-bright", "run"), (IN, "works", "run-bright", "deep"), (OLD, "limit reached", "bad", "limit"))


def t_letter(s, y, way, name, text, width, end="", most=3):
    s.t(3, y, ("→" if way == "to" else "←", "text-soft"))
    s.t(5, y, (name, "text", "b"))
    s.r(5 + width, y, (end, "text-dim"))
    ls = textwrap.wrap(text.replace("`", ""), width)
    for l in ls[:most]:
        y += 1
        s.t(5, y, (l, "text-soft"))
    if len(ls) > most:
        y += 1
        s.t(5, y, (f"… {len(ls) - most + 3} more lines", "text-dim"))
    return y + 2


def t_top(s, title, under, right):
    terminal.frame(s)
    s.t(18, 1, (title, "text", "b"))
    s.t(18, 2, (under, "text-dim"))
    s.r(98, 1, *right)


def t_session():
    s = terminal.T(41)
    t_top(s, TITLE, "heron, parcel:durable-queue", (("◈ ", "text-soft"), ("opus-5.6 ", "text-soft"), ("▁▂▃▅", "text-soft"), ("▇", "rule-strong")))
    V, w = 62, 53
    y = 5
    s.t(3, y, ("❯", "text", "b"))
    for l in textwrap.wrap(PROMPT, w):
        s.t(5, y, (l, "text"))
        y += 1
    y += 1
    for l in textwrap.wrap(PLAN, w):
        s.t(5, y, (l, "text"))
        y += 1
    y += 1
    for n, st, c, k in T_NAMES[:2] + T_NAMES[3:]:
        s.t(3, y, ("⊕" if k == "run" else "×" if k == "limit" else "◦", c))
        s.t(5, y, (n, "text" if k == "run" else "text-soft"))
        s.r(5 + w, y, (st, c))
        y += 1
    y += 1
    s.t(3, y, ("›", "text-dim"), (" 9 steps, 4 edits", "text-dim"))
    y = t_letter(s, y + 2, "of", WHO, REPORT, w, "1m 40s", 2)
    s.t(5, y, ("Good: they only push. One thing more.", "text"))
    y = t_letter(s, y + 2, "to", WHO, MORE_, w)
    y = t_letter(s, y, "of", WHO, BACK, w, "22s")
    for l in textwrap.wrap(NOW, w):
        s.t(5, y, (l, "text"))
        y += 1
    [s.t(V, r, ("│", "rule")) for r in range(4, 33)]
    s.head(V + 1, V + 3, 98, 6, "sessions", "2 at work", "run", 2)
    s.big = {k: v for k, v in s.big.items() if k != (V + 3, 6)}
    s.word(V + 3, 6, "दल", 2, "run")
    s.t(V + 7, 6, (" agents ", "text", "b"), ("─" * 3, "rule-strong"))
    y = 9
    for i, (n, st, c, k) in enumerate((T_NAMES[1], T_NAMES[2], T_NAMES[3], T_NAMES[0])):
        d = 2 if k == "deep" else 0
        now = dict(run="reads docs/tus.md", deep="searches the web", limit="You've hit your 5-hour limit", done="reported, 61k tokens")[k]
        s.t(V + 3 + d, y, ("⊕" if k in ("run", "deep") else "◦" if k == "done" else "×", c, "b"))
        s.t(V + 5 + d, y, (textwrap.shorten(n, 98 - V - 5 - d, placeholder="…"), "text", "b"))
        s.t(V + 5 + d, y + 1, (now, "bad" if k == "limit" else "text-soft"))
        y += 3
    s.head(2, 5, 98, 33, "prompt", "", "off", 4, box=37)
    s.t(5, 36, ("❯ ", "text", "b"), ("█", "place"), (" what next?", "text-dim"))
    s.r(95, 36, ("⊕ ", "run-bright"), ("2 agents at work", "text"))
    terminal.keys(s, (("⏎", "send"), ("ctrl-a", "agents"), ("esc", "back"), ("?", "keys")))
    return s


def t_agent():
    s = terminal.T(41)
    t_top(s, WHO, "agent of Keep uploads across a restart", (("Explore, ", "text-dim"), ("haiku-5.5", "text-soft")))
    w = 84
    y = t_letter(s, 6, "to", "Claude asked", "Find every caller of Queue::push in this repository. For each say the file, whether it reads the queue back, and what thread it is on. Change nothing.", w)
    for k, what, r in (("⌕", "Queue::push in src", "7 matches"), ("▤", "src/upload.rs", "188 lines"), ("▤", "src/watch.rs", "96 lines"), (">", "cargo tree -i parcel-queue", "3 lines")):
        s.t(3, y, (k, "text-dim"))
        s.t(5, y, (what, "text-dim" if k != ">" else "text-soft"))
        s.r(5 + w, y, (r, "text-dim"))
        y += 1
    s.t(3, y, ("›", "text-dim"), (" 12 more steps", "text-dim"))
    y = t_letter(s, y + 2, "of", "Its report", REPORT, w, "1m 40s")
    y = t_letter(s, y, "to", "Claude asked", MORE_, w)
    y = t_letter(s, y, "of", "Its report", BACK, w, "22s")
    s.t(2, 35, ("─" * 96, "rule"))
    s.t(3, 36, ("◦", "text-soft"), (" reported", "text", "b"), ("   woken once, 18 steps, 61k tokens, 2m 02s", "text-dim"))
    terminal.keys(s, (("↑↓", "scroll"), ("[ ]", "agent before, next"), ("esc", "back to the session")))
    return s


LOOK = f"""
.wr{{padding:0 calc(var(--r) - 1px) 0 calc(var(--t) - 1px);line-height:20px;overflow-wrap:anywhere;white-space:pre-wrap}}.lt{{padding:10px 0 12px}}.lt .nm .wh{{font-weight:600}}
.ln .wh{{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}.say_ .ln .wh{{white-space:pre-wrap}}.fo{{padding-top:8px!important;padding-bottom:8px!important}}
.sx.th{{padding-bottom:10px}}.sm{{position:relative;margin-top:6px}}.sm>span{{position:absolute;left:calc(var(--t) - 1px);top:2px}}.sm .wr{{padding-left:calc(var(--t) + 23px)}}
.tw figcaption{{max-width:none;min-height:0}}.scr{{outline:1px solid {DUSK["rule"]}}}
"""


def shot(html_, name):
    """A terminal screen as kitty draws it, else nothing."""
    source = OUT / f"{name}.ansi"
    source.write_text(html_().ansi())
    tui.rasterise(source, OUT / f"{name}.png")
    return picture(OUT / f"{name}.png", 900, 92)


def sections(p):
    pick = '<span class="pick">Our pick.</span>'
    yield f"""<header>{art.svg(56, 56, f'<g fill="{p["text"]}">{art.wheel_body(192)}</g>', vb="-50 -50 100 100")}<h1>A session’s agents</h1>
<p>One story in every picture: Claude set three agents to work. One reported, was asked again and answered; one still works and started one of its own; one met the account’s limit. Claude’s own turn is over. Today the reports stand in the talk as if you had written them, and the session says it is ready.</p>
<h3>To answer by looking</h3><ol>
<li><a href="#talk">The talk: in the order it happened, or gathered at each agent?</a> We would take the order. Our doubt: with ten agents, their messages come mixed.</li>
<li><a href="#pane">The turn is over and agents work: is the pane yours, or theirs?</a> We would call it yours, as you can write.</li>
<li><a href="#card">The session in the list: how many work, or what Claude said last?</a> We would say how many. Our doubt: what it said last is what you know a session by.</li>
<li><a href="#word">The word: दल, a team, or सहायक, a helper?</a> We would take दल: it is short, and it is about all of them.</li></ol></header>"""
    yield (
        '<section id="talk"><h2>1. The talk</h2><p>An arrow to the left came from an agent, one to the right went to it. A line with an agent’s name opens that agent’s own conversation; a folded message opens in its place. No notification is shown: what it says is the state behind the agent’s name.</p>'
        + row(
            fig(f"<b>A. In order.</b> {pick} Each agent where it was started, and each message where it was sent.", page(in_order(), pane("prompt"))),
            fig("<b>A, further down.</b> What came back, what was asked again, and Claude’s last word.", page(in_order(), pane("prompt"), scroll=-1)),
            fig("<b>B. Gathered.</b> All that went to and from an agent stands under it, where it was started. In its place in time there is only a line that points up.", page(gathered(), pane("prompt"))),
        )
        + "</section>"
    )
    yield (
        '<section id="pane"><h2>2. The pane while agents work</h2><p>Claude is done for now and wakes when an agent reports. You can write to it meanwhile. Touch the line with the wheel and the list comes up.</p>'
        + row(
            fig(f"<b>A. Yours.</b> {pick} The headline says that it is your turn; the wheel says that something goes on.", page(in_order(), pane("prompt"), scroll=-1)),
            fig("<b>B. Theirs.</b> As while Claude works: the headline is the work’s, and what an agent does is under it.", page(in_order(), pane("agents"), scroll=-1)),
        )
        + "</section>"
    )
    yield (
        '<section id="list"><h2>3. The agents, and one of them</h2><p>The list is a sheet, as the steps are; unfolded it takes the right pane. One that an agent started hangs under it. An agent’s page is a session’s page, only that nobody writes in it: Claude does.</p>'
        + row(
            fig("<b>The list.</b> Those at work first. What each did last, or how it ended; its kind, its model, its tokens.", listed()),
            fig("<b>One at work.</b> What Claude asked of it, and its steps as they come.", page(one_agent(False), ledge("works"), HOW, "agent of Keep uploads across a re…", lit=20)),
            fig("<b>One that reported,</b> and was woken once.", page(one_agent(), ledge("done"), WHO, "agent of Keep uploads across a re…")),
        )
        + "</section>"
    )
    yield (
        '<section id="card"><h2>4. The session in the list</h2><p>It stands with the ones that work, not with the ready ones. You are told that it is done when the last agent is, not before.</p>'
        + row(fig(f"<b>A. How many work.</b> {pick}", cards("count")), fig("<b>B. What Claude said last,</b> and how many at the end of the third line.", cards("said")))
        + "</section>"
    )

    def word(w, c="run"):
        s = S(DUSK, 72, 300, dict(M=20, C=28, T=48, X=150, R=280))
        s.rect(0, 0, 300, 72, "ground", True, k="bar")
        s.rect(20, 24, 260, 1, "rule-strong", True)
        _, _, _, xr = s.deva(w, 20, 44, 20 / 0.638, c)
        s.text(xr + 12, 44, ("agents", "text", "b"), k="inline")
        s.text(280, 44, ("2 at work", "text-dim"), to="r")
        return s.html()

    yield (
        '<section id="word"><h2>5. The word</h2>'
        + row(fig(f"<b>dal,</b> a team, a troop. {pick}", word("दल")), fig("<b>sahāyak,</b> a helper, an assistant.", word("सहायक")))
        + "</section>"
    )
    yield (
        '<section id="tui"><h2>6. The terminal</h2><p>100 cells by 41, as kitty draws it. With less than 100 columns the list is a sheet, opened by the same key.</p><div class="tw">'
        + fig("<b>The session.</b> The talk in order, and its agents beside it while any of them works.", shot(t_session, "tui-agents-session"))
        + fig("<b>One agent.</b>", shot(t_agent, "tui-agents-one"))
        + "</div></section>"
    )


def run():
    p, out = DUSK, OUT / "agents.html"
    out.write_text(
        '<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>saarthi: a session’s agents</title>'
        f"<style>{faces()}{CSS}{css(p)}{STYLE}{STRAND}{LOOK}</style><body>{''.join(sections(p))}<script>{SCRIPT}</script></body></html>"
    )
    print(out, f"{out.stat().st_size / 1e6:.1f} MB")
    if len(sys.argv) > 1:
        with Browser() as b:
            b.view(1440, 1100, 1)
            b.open(out.as_uri())
            for i, (x, y, w, h) in enumerate(b.ask("return [...document.querySelectorAll('header,section')].map(s=>{const r=s.getBoundingClientRect();return [r.x,r.y+scrollY,r.width,r.height]})")):
                import base64

                got = b.call("Page.captureScreenshot", format="png", captureBeyondViewport=True, clip=dict(x=x, y=y, width=w, height=h, scale=1.5))
                (Path(sys.argv[1]) / f"s{i}.png").write_bytes(base64.b64decode(got["data"]))


run()
