"""The page after the third build in the hand: how the pane under a conversation ends, the steps as they hang from a line,
where a turn's line stands, and the ways through a talk. What is built is the app's own pictures, from an emulator at the Fold's
size, if `design/out/talk` has them; what is not is drawn."""

import base64
from itertools import groupby

import art
from chrome import OUT, faces
from gallery import css, fig, picture, row, wide
from grid import CSS, CW
from steps import DUSK, MARGIN, SCRIPT, STYLE, W, asked, esc, fold, groups, icon, line, lines, pane, patch, result, said, screen

KIND = dict(read="read", search="find", agent="agent", run="shell", edit="edit", write="write")
INK = dict(read="text-dim", search="text-dim", agent="text-soft", run="text-soft", edit="text", write="text")


def one(k, what, r, cls="", open_=False):
    """A step behind the sign of its kind."""
    bad = isinstance(r, str) and r.startswith("!")
    c = INK[k]
    body = lines(patch(*r)) if open_ and isinstance(r, tuple) else ""
    why = line(esc(r[1:]), "bad", cls="hg") if bad else ""
    return f'<div class="sx {cls}">{line(esc(what), c, mark=icon(KIND[k], "bad" if bad else c), end=result(r))}{why}{body}</div>'


def ruled(steps, open_=None):
    return "".join(one(*s, cls="ru", open_=i == open_) for i, s in enumerate(steps))


def runs(steps):
    """Steps of one kind that follow each other are one: what a stretch did, in its order, on fewer lines."""
    out = ""
    for k, some in groupby(steps, key=lambda s: "failed" if isinstance(s[2], str) and s[2].startswith("!") else dict(write="edit", search="read").get(s[0], s[0])):
        some = list(some)
        if k == "failed" or len(some) == 1:
            out += "".join(one(*s, cls="li2") for s in some)
            continue
        names = ", ".join(dict.fromkeys(s[1].split("/")[-1].split(" in ")[0] for s in some))
        adds = [s[2] for s in some if isinstance(s[2], tuple)]
        end = result((sum(a for a, _ in adds), sum(b for _, b in adds))) if adds else f'<b class="d">{len(some)}</b>'
        out += f'<div class="sx li2">{line(f"{len(some)} times " + esc(names) if adds else esc(names), INK[some[0][0]], mark=icon(KIND[some[0][0]], INK[some[0][0]]), end=end, cls="cut")}</div>'
    return out


def framed(s, g):
    """The pane as it is built: its edge's sides go down into the corners' tiles."""
    foot = s.at
    for x in (8, s.w - 8):
        s.rect(x - 7, foot - 30, 14, 24, "ground", k="bar")
    top = pane(s, g, "none") + 20
    line_ = DUSK["text-dim"]
    s.rect(20, top, s.w - 40, 1, "ground", True, k="bar")
    d = f"M.5 {foot - top - 6}V12.5Q.5 .5 12.5 .5M{s.w - 28.5} .5Q{s.w - 16.5} .5 {s.w - 16.5} 12.5V{foot - top - 6}"
    s.add(art.svg(s.w - 16, foot - top, f'<path d="{d}" fill="none" stroke="{line_}"/>', 8, top))
    return top - 8


def drawn(talk, over="", scroll=330):
    return screen(MARGIN, talk, scroll=scroll, over=over, bottom=framed)


def rows_of(body):
    return body.count('class="sx')


def talk_with(body):
    a, plan, b, half, c = groups()
    head = line('20 steps, 8 edits, <b class="b">4 failed</b>', "text-dim", mark=icon("down", "text-dim"))
    return asked(MARGIN) + fold(a, MARGIN) + said(plan) + head + body(b) + said(half) + fold(c, MARGIN)


def later(body):
    """The same, from what Claude said before it."""
    a, plan, b, half, c = groups()
    return said(plan) + line('20 steps, 8 edits, <b class="b">4 failed</b>', "text-dim", mark=icon("down", "text-dim")) + body(b) + said(half)


def turn_line(over):
    """The line over a turn with the ways on it."""
    way = lambda n, up=False: icon(n, "text", cls="upw" if up else "")
    return (
        f'<div class="tl">{line(over, "text-dim", mark=icon("prompt", "text-dim"), end=f"<b class=s>43</b> <b class=b>×5</b>&nbsp; {way("down", True)}&nbsp; {way("down")}&nbsp; {way("end")}")}</div>'
    )


def rail():
    """At the right edge, where the marks of the prompts are."""
    b = lambda n, up=False: f'<a>{icon(n, "text", cls="upw" if up else "")}</a>'
    return f'<div class="rl">{b("down", True)}{b("down")}{b("end")}</div>'


MORE = f"""
.sx{{position:relative}}.sx .ln{{padding-top:4px;padding-bottom:4px}}.sx .ln.hg{{padding:0 20px 4px 47px}}
.ru{{padding:4px 0}}.ru:after{{content:"";position:absolute;left:48px;right:20px;bottom:0;height:1px;background:{DUSK["rule"]}}}.ru .df{{margin:0 0 6px;margin-left:40px}}.ru .df div{{padding-left:7px}}
.li2{{padding:5px 0}}.li2:before,.li2:after{{content:"";position:absolute;left:27.5px;width:1px;background:{DUSK["rule-strong"]}}}.li2:before{{top:0;height:8px}}.li2:after{{top:30px;bottom:0}}
.ln.cut .wh{{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}.ln .wh{{overflow:hidden;text-overflow:ellipsis}}.sx .ln:not(.hg) .wh{{white-space:nowrap}}
.tl{{--c:28px;--t:48px;--f:20px;--r:20px;position:absolute;top:116px;left:0;right:0;height:40px;background:{DUSK["ground"]};border-bottom:1px solid {DUSK["rule"]}}}.tl .ln{{padding-top:10px}}.tl svg{{vertical-align:-3px}}.tl .ln .wh{{white-space:nowrap}}
.rl{{position:absolute;right:0;bottom:236px;width:48px;display:flex;flex-direction:column;align-items:center}}.rl a{{height:44px;display:flex;align-items:center}}
.trs{{display:flex;flex-direction:column;gap:8px}}video{{display:block;max-width:100%}}
"""


def sections(p):
    now = OUT / "talk"
    have = lambda n: (now / f"{n}.png").exists()
    here = lambda n, c, w=344, cls="": fig(c, picture(now / f"{n}.png", w, 88), cls) if have(n) else ""
    n = lambda left: int((W - 16 - 20 - left + 2) / CW)
    yield f"""<header>{art.svg(56, 56, f'<g fill="{p["text"]}">{art.wheel_body(192)}</g>', vb="-50 -50 100 100")}<h1>A conversation: its frame, its steps, the ways through it</h1>
<p>Everything marked as built is in the fourth test build and shown by the app itself, on an emulator at your phone’s size. “Before” is the build you have now.</p>
<h3>To answer by looking</h3><ol>
<li><a href="#line">The line of a turn: does it stay, or scroll?</a> We would let it stay. Both are in the build; the switch is in the settings under <i>agents</i>.</li>
<li><a href="#steps">The steps: on a line, between rules, or like ones together?</a> We would take the line. Our doubt: 200 of them are still 200 lines, where C has fewer.</li>
<li><a href="#ways">The ways through the talk: in the pane’s first line, on the turn’s line, or at the right edge?</a> We would take the first: the thumb is there and it covers nothing. Our doubt: “latest” stood there before, in grey and alone, and you did not find it.</li></ol></header>"""
    yield (
        '<section id="frame"><h2>1. The frame</h2><p>The sides run down and end in the corners’ tiles, which take their colour, so that the edge, the sides and the border are one frame. The leaves that hung at the lower corners are gone on this page: line and leaves would have run over each other. When Claude waits for you all of it is apricot.</p>'
        + row(here("before", "<b>Before.</b>"), here("frame", '<b>Now.</b> <span class="pick">Built.</span>'), here("frame-asks", "<b>Now, while it waits for you.</b>"), here("frame-day", "<b>Now, by day.</b>"))
        + here("frame-corner", "<b>Where side and tile meet,</b> four times as large.", 516)
        + "</section>"
    )
    yield (
        f'<section id="steps"><h2>2. The steps</h2><p>A sign says what a step did: a command, reading, an edit, a new file, a search, the web, an agent, a list, a question, another tool. The signs stand in the narrow place that chevrons and leaves already have. A step’s line has {n(48)} letters, where it had {n(20)}.</p>'
        + row(
            here("before-steps", "<b>Before.</b>"),
            here("steps", '<b>A. On a line.</b> <span class="pick">Our pick, built.</span> The line goes down the stretch, and each step hangs from it by its sign.'),
            here("steps-open", "<b>A, one step open.</b> What it holds hangs from its place, and the line goes on to the next."),
            here("steps-sheet", "<b>A, in the sheet.</b> The same drawing."),
        )
        + row(
            fig("<b>B. Between rules.</b> No line down; a hairline under each step. The clearest break between two, and the page becomes a table.", drawn(talk_with(lambda b: ruled(b, 1)))),
            fig("<b>C. Like ones together.</b> Steps of one kind that follow each other are one, with their files; a failure always stands alone. " + f"Here {len(groups()[2])} steps are {rows_of(runs(groups()[2]))} lines; the more it reads at a stretch, the more it saves. An edit’s own numbers are a touch away.", drawn(talk_with(runs))),
        )
        + "<h3>Unfolded</h3>"
        + here("wide", "<b>A, unfolded.</b> The side that ends in the middle of the border has a tile there.", 690, "wd")
        + "</section>"
    )
    yield (
        '<section id="line"><h2>3. A turn’s line</h2><p>It has left the prompt’s pane and stands over the turn whose steps it counts. A tap opens their sheet. Under it, the folds between what Claude said have their own numbers.</p>'
        + row(
            here("before", "<b>Before.</b> On the pane, where it looked like a part of it."),
            here("line-top", '<b>A. It stays.</b> <span class="pick">Our pick, and how the build begins.</span> At the head of the talk…'),
            here("line-stays", "<b>A, further down.</b> …with your prompt on it once that has scrolled away. The next turn’s line pushes it out. One line, never two."),
            here("line-scrolls", "<b>B. It scrolls.</b> Also built. Each turn’s line is at its place, and once you are past it your last prompt stands at the top."),
        )
        + "</section>"
    )
    yield (
        '<section id="ways"><h2>4. The ways through the talk</h2><p>To the prompt before, to the next one, and to the end, whenever you are not there.</p>'
        + row(
            here("ways", '<b>A. In the pane’s first line.</b> <span class="pick">Our pick, built.</span> Where the time or a note stands while you are at the end. Touched again, the first goes on to the prompt before that.'),
            fig("<b>B. On the turn’s line.</b> All that is about turns in one place. The thumb has far to go, and your prompt has half the room.", drawn(later(ruled), turn_line("Uploads must survive"), 60)),
            fig("<b>C. At the right edge.</b> Over the marks that stand for your prompts. The thumb is there too, and they lie on the ends of lines.", drawn(later(ruled), rail(), 60)),
        )
        + "</section>"
    )
    film = now / "tabs.mp4"
    clip = f'<video controls muted loop playsinline style="width:344px" src="data:video/mp4;base64,{base64.b64encode(film.read_bytes()).decode()}"></video>' if film.exists() else ""
    if have("pass"):
        yield (
            '<section id="area"><h2>5. The area over the tabs</h2><p>On every tab it carries what the tab is for: a session, a project, a shell, the search. Its border, ground and arrow stay; the words go the way of the tabs, and the light in the border with them, by one clock of 260 ms. The leaves do not move, their light does.</p>'
            + row(
                here("pass", "<b>From yajna to machines,</b> in six moments, ten times as slow."),
                fig("<b>As it runs,</b> five times as slow. Recorded from the emulator, which draws with the computer’s processor: how smooth it is a phone has to say.", clip) if clip else "",
                here("enter", "<b>Into a session.</b> Its pane comes up from where the area was."),
            )
            + row(*(here(f"area-{t}", f"<b>{t}</b>") for t in ("agents", "yajna", "machines", "more")))
            + "</section>"
        )


def run():
    p, out = DUSK, OUT / "talk.html"
    out.write_text(
        '<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>saarthi: a conversation on the phone</title>'
        f"<style>{faces()}{CSS}{css(p)}{STYLE}{MORE}</style><body>{''.join(sections(p))}<script>{SCRIPT}</script></body></html>"
    )
    print(out, f"{out.stat().st_size / 1e6:.1f} MB")
    return 0
