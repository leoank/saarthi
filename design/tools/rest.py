"""The page of the screens that no round had drawn: history, notebooks, statistics, settings and a shell, folded and unfolded.
They stand on the guides of the list as it is built. What they say is what the app knows today; nothing on them needs the hub to
count or send more, unless the caption says so."""

import html

import art
import seals
from chrome import OUT, faces
from content import HI
from gallery import css, fig, picture, row
from grid import CSS, MID, S
from parts import head, top
from steps import STYLE, TALL, TODAY, WIDE, H, W, icon, line, shell, sign
from theme import DUSK

esc = html.escape
G = TODAY
VARS = f'--m:{G["M"]}px;--c:{G["C"]}px;--t:{G["T"]}px;--r:{G["R"]}px;--f:{G["flush"]}px'
TABS = ("agents", "yajna", "machines", "more")
dim = lambda t: f'<b class="d">{t}</b>'


def seal(name, size=18):
    return f'<span class="sl">{seals.seal(name, size, DUSK)}</span>'


def flow(body, y, h, w=W, x=0, cls=""):
    return f'<div class="talk {cls}" style="{VARS};left:{x}px;top:{y}px;height:{h}px;width:{w}px">{body}</div>'


def section(key, note="", w=W, first=False):
    """A headline that scrolls with what is under it."""
    s = S(DUSK, 60, w, dict(M=G["M"], C=G["C"], T=G["T"], X=w / 2, R=w - G["R"]))
    b = 32 if first else 48
    head(s, b, key, note, "off")
    return f'<div style="position:relative;height:{b + 14}px">{"".join(s.o)}</div>'


def act(name, note="", ic=None, c="text", leads=False):
    end = dim(note) + (" " + icon("next", "text-dim", cls="in") if leads else "")
    return f'<div class="ac">{line(esc(name), c, mark=icon(ic, "text-soft") if ic else "", end=end)}</div>'


def change(name, value, why="", ic=None):
    """What can be changed: a word and its value. *on* and *off* are switched by the tap itself, the rest opens a sheet."""
    switch = value in ("on", "off")
    v = f'<b class="{"g" if value == "on" else "d" if switch else ""}" style="{"" if switch else "font-weight:400"}">{esc(value)}</b>'
    end = v + ("" if switch else " " + icon("down", "text-dim", cls="in"))
    out = line(esc(name), "text", mark=icon(ic, "text-soft") if ic else "", end=end)
    return f'<div class="ch_">{out}{line(esc(why), "text-dim") if why else ""}</div>'


def page(body, tab=3, w=W, h=H, title=None, note="", mach=None, under="", over="", foot=True, brand=False, at=None, half=None):
    """A page of the tabs, with the wheel and the name or with a way back and a title; `over` is laid on it as it is."""
    low = None
    if foot:
        n = round((w - 32) / 10.56)
        low = int((tab + 0.5) * n / 4)
    s = shell(G, w, h, low=low)
    y0 = 108
    if brand:
        right, s.g["R"] = s.g["R"], (half or w) - G["R"]
        top(s)
        s.g["R"] = right
    else:
        s.icon("back", G["C"], 80, "text")
        if title in HI:  # its own word in the line, as the new session has
            _, _, _, x = s.deva(HI[title][0], G["T"], 80, 15 / 0.638, "text", label=HI[title][1])
            s.text(x + 12, 80, (HI[title][1], "text", "b"), k="inline")
        else:
            s.text(G["T"], 80, (title, "text", "b"))
        if mach:
            s.seal(mach, 24, s.g["R"], 80 - MID + (10 if under else 0), to="r", free=bool(under))
        elif note:
            s.text(s.g["R"], 80, (note, "text-dim"), to="r")
        if under:
            s.text(G["T"], 100, (under, "text-dim"))
            y0 += 12
    end = s.at - 8
    if foot:
        end = s.at - 56
        s.rect(G["M"], end, w - 2 * G["M"], 1, "rule")
        for i, t in enumerate(TABS):
            s.text(16 + (w - 32) / 4 * (i + 0.5), s.at - 28, (t, "text" if i == tab else "text-dim", "b" if i == tab else ""), to="c", k="tab")
    s.end = end
    s.add(over(s) if callable(over) else over)
    s.add(flow(body, at or y0, end - (at or y0), half or w))
    return s.html()


def two(left, right, tab=3, title=None, brand=False, note="", rhead="", rtop=60):
    """Unfolded: what one chooses from at the left, what was chosen at the right."""
    mid = WIDE // 2

    def lay(s):
        s.rect(mid, 48, 1, s.end - 48, "rule")
        return (
            f'<div style="position:absolute;left:{mid}px;top:0;width:{mid}px;height:100%;{VARS}"><div style="position:absolute;top:{rtop}px;width:100%">{rhead}</div></div>'
            + flow(right, 116, s.end - 116, mid, mid)
        )

    return page(left, tab, WIDE, TALL, title=title, brand=brand, note=note, over=lay, half=mid)


# ---- history
PAST = (
    ("today", (
        ("run", "Keep uploads across a restart", "heron", "parcel:durable-queue", "live", "$4.10", ()),
        ("ready", "Fix the word count test", "laptop", "tally:main", "12 min", "$0.62", ("the apostrophe, once more",)),
        ("ended", "Write the release notes for 2.4", "laptop", "quill:main", "41 min", "$1.94", ()),
    )),
    ("yesterday", (
        ("ended", "Why the nightly import is slow", "kestrel", "ledger:main", "8 min", "$0.38", ()),
        ("ended", "Retry failed uploads", "heron", "parcel:retry-queue", "2 h 5 min", "$6.71", ("continued on kestrel", "continued")),
        ("ended", "Split the settings page", "laptop", "aviary:settings", "55 min", "$2.30", ()),
    )),
    ("21 December", (
        ("ended", "Rename the config key", "kestrel", "aviary:main", "6 min", "$0.21", ()),
        ("ended", "Make the thumbnails smaller", "heron", "darkroom:thumbs", "1 h 12 min", "$3.05", ()),
        ("ended", "An index for the entries", "kestrel", "ledger:index", "24 min", "$1.12", ()),
    )),
)  # fmt: skip
STATE = dict(run=lambda: sign("run"), ready=lambda: sign("ready"), ended=lambda: "")


def past(st, title, m, place, ran, cost, more, by="place"):
    where = f'{seal(m)}<b class="s">{m}</b>&nbsp;&nbsp;{dim(place)}' if by == "place" else f'{seal(m)}<b class="s">{m}</b>&nbsp;&nbsp;{dim(place.split(":")[1])}'
    out = line(f"<b>{esc(title)}</b>", mark=STATE[st](), end=ran) + line(where, "text-soft", end=dim(cost), cls="w2")
    out += "".join(line(esc(t), "text-soft", mark=icon("fork", "text-dim"), cls="w3") for t in more)
    return f'<div class="pa">{out}</div>'


FIND = lambda words="": '<div class="fd">' + line(
    esc(words) + '<i class="cu"></i>' if words else f'<i class="cu q"></i>&nbsp;{dim("search every session")}', "text", mark=icon("find", "text"), end=icon("close", "text-soft") if words else ""
) + "</div>"  # fmt: skip
SIFT = f'<div class="fd">{line("all sessions", "text-soft", mark=icon("prompt", "text-dim"), end=icon("down", "text-dim", cls="in"))}</div>'


def by_day(w=W, first=section):
    out = ""
    for day, rows in PAST:
        out += f'<div class="dy">{line(day, "text-dim", end=dim(f"${sum(float(r[5][1:]) for r in rows):.2f}"))}</div>' + "".join(past(*r) for r in rows)
    return out + act("older", "", "down", "text-soft")


def by_place():
    places = {}
    for day, rows in PAST:
        for r in rows:
            places.setdefault(r[3].split(":")[0], []).append((day, r))
    out = ""
    for name, rows in places.items():
        n = len(rows)
        out += f'<details class="tn pl"{" open" if name in ("parcel", "tally") else ""}><summary>{line(f"<b>{name}</b>", mark=icon("next", "text-dim", cls="ch"), end=dim(f"{n} session" + ("s" if n > 1 else "") + f", {rows[0][0]}"))}</summary>'
        out += "".join(past(*r, by="branch") for _, r in rows) + "</details>"
    return out


def hits():
    found = (
        ("Fix the word count test", "laptop", "tally:main, today", 'Keep the <u>apostrophe</u>: "don\'t" counts once, as it is written.'),
        ("Split the settings page", "laptop", "aviary:settings, yesterday", "…a name with an <u>apostrophe</u> broke the search, so it is escaped now."),
        ("Import the old ledger", "kestrel", "ledger:main, 3 December", "…the CSV quotes with an <u>apostrophe</u> and not with a double quote."),
    )
    out = f'<div class="dy">{line("3 sessions say it", "text-dim")}</div>'
    for t, m, p, s in found:
        out += f'<div class="pa">{line(f"<b>{esc(t)}</b>")}{line(s, "text-soft")}{line(seal(m) + f"<b class=s>{m}</b>&nbsp;&nbsp;{dim(p)}", cls="w2")}</div>'
    return out


def talked():
    say = lambda t: f'<div class="say_">{line(t)}</div>'
    ask = lambda t: f'<div class="say_">{line(t, mark=icon("prompt", "text-soft"))}</div>'
    return (
        ask("Send failed uploads again by themselves, after a minute at first.")
        + line("18 steps, 5 edits, " + '<b class="b">1 failed</b>', "text-dim", mark=icon("next", "text-dim"))
        + say("Uploads that fail are tried again after 1, 4 and 16 minutes. After the third time they stay in the list, marked.")
        + ask("Push it.")
        + say("Pushed to retry-queue.")
    )


# ---- notebooks
BOOKS = (
    ("laptop", (("field-notes", "lab", "~/notes/field-notes"), ("quill", "project", "~/quill/notes"))),
    ("kestrel", (("ledger", "project", "~/ledger/notes"),)),
    ("wren", "off, last seen 3 days ago"),
)


def books(on=None, w=W):
    out = section("notebooks", "3", w, first=True)
    for m, rows in BOOKS:
        off = isinstance(rows, str)
        out += f'<div class="mh">{line(f"<b class=s>{m}</b>", mark=seals.seal(m, 24, DUSK, off=off), end="")}</div>'
        if off:
            out += line(rows, "text-dim")
            continue
        for name, shape, path in rows:
            here = name == on
            out += f'<div class="bk">{line(f"<b>{name}</b>", mark=sign("here") if here else "", end=dim("many projects" if shape == "lab" else "one project"))}{line(path, "text-dim")}</div>'
    return out


def project_line(s):
    """The way to begin a project, as a session is begun: the closed edge of a sheet over the tabs."""
    w = s.w
    y = s.end - 56
    s.rect(0, y, w, 56, "surface", k="bar")
    s.rect(0, y, w, 1, "text-soft", k="lip")
    s.text(G["T"], y + 33, ("new project", "text", "b"))
    s.text(w - G["R"], y + 33, ("an interview", "text-dim"), to="r")
    s.end = y
    return f'<span style="position:absolute;left:32px;top:{y + 20}px">{icon("down", "text", cls="upw")}</span>'


def site(w):
    """A notebook's own page, which yajna draws and the app only frames."""
    return f"""<div class="site" style="width:{w - 2 * G["M"]}px"><p class="si">yajna's own page is here, as it sends it</p>
<h4>field-notes</h4><p>4 projects, 3 experiments running</p><h5>Projects</h5><p><a>Wing beats of the grey heron</a><br>phase 2 of 4, 7 of 12 items</p><p><a>A quieter recorder</a><br>phase 1 of 3, 2 of 9 items</p>
<h5>Log, today</h5><p>09:12 the second recorder ran all night, 6.1 h of 8 are usable</p><p>10:40 the first model hears a heron in 71 of 80 clips</p></div>"""


# ---- statistics
USED = (
    ("parcel", 14, 212, "31 h 40 min", "4.8M", 0.41),
    ("quill", 9, 141, "18 h 05 min", "2.9M", 0.25),
    ("aviary", 11, 98, "11 h 20 min", "1.9M", 0.16),
    ("ledger", 6, 71, "7 h 50 min", "1.2M", 0.10),
    ("without a project", 13, 44, "4 h 10 min", "0.9M", 0.08),
)


def pickers():
    w = lambda words, on: "".join(f'<a class="{"on" if x == on else ""}">{x}</a>' for x in words)
    return f'<div class="fi">{w(("7 days", "30", "90", "all"), "30")}</div>'


def usage(on=None, w=W, opened="parcel"):
    out = pickers()
    out += change("by", "project")
    out += '<div class="big">' + line("<b>53</b> sessions, <b>566</b> turns", "text-soft") + line("<b>73 h</b> of work, <b>11.7M</b> tokens written", "text-soft") + "</div>"
    for name, n, turns, time, tok, share in USED:
        bar = f'<div class="br"><i style="width:{share * 100:.0f}%"></i></div>'
        more = detail() if name == opened else ""
        out += f'<details class="us"{" open" if name == opened else ""}><summary>{line(f"<b>{name}</b>", mark=sign("here") if name == on else "", end=f"<b>{tok}</b>")}{line(f"{time}, {turns} turns", "text-dim", end=dim(f"{share * 100:.0f}%"))}{bar}</summary>{more}</details>'
    return out + f'<div class="say_">{line("A session gets its project on its own page, or by a rule of the hub.", "text-dim")}</div>'


def detail():
    rows = (
        ("accounts", "work 88%, personal 12%"),
        ("models", "opus-5.6 91%, haiku 9%"),
        ("effort", "xhigh 74%, high 26%"),
        ("a turn", "3 min in the middle, nine in ten under 24 min, the longest 1 h 52 min"),
        ("on its own", "nine turns in ten stay under 61 calls and 38k tokens"),
        ("agents", "0.6M of what was written"),
        ("tokens", "4.8M written, 21M read, 1.6G from the cache"),
    )
    return '<div class="dt">' + "".join(f'<div class="dr"><b class="d">{a}</b><span>{b}</span></div>' for a, b in rows) + "</div>"


# ---- settings
def hubs():
    return (
        line("<b>home</b>", mark=sign("here"), end=icon("next", "text-dim", cls="in"))
        + line("hub.example:7700", "text-dim", end='<b class="g">connected</b>')
        + '<div style="height:12px"></div>'
        + line("workshop", "text-soft", end=icon("next", "text-dim", cls="in"))
        + line("10.0.0.4:7700", "text-dim")
        + act("add a hub", "or paste a link", "plus")
    )


LOOK = change("theme", "dusk") + change("Hindi beside the English", "on") + change("wrap long lines", "off") + change("show every step", "off")
NOTICE = change("hold a link to the hub", "on", "Straight from the hub, without a push server.") + act(
    "let it run in the background", "", None, "attention"
)
SHELL = change("keys over the keyboard", "10")
AGENTS = act("Claude", "work, personal", "account", leads=True) + act("usage", "30 days", "model", leads=True)
ABOUT = line("app", "text-dim", end="<b class=s>0.29.0</b>") + line("core", "text-dim", end="<b class=s>0.29.0</b>") + line("phone", "text-dim", end="<b class=s>Android 16</b>")


def settings_whole(w=W):
    s = lambda k, n="", first=False: section(k, n, w, first)
    return s("hubs", "2", True) + hubs() + s("accounts") + AGENTS + s("look") + LOOK + s("notices") + NOTICE + s("shells") + SHELL + s("about") + f"<div>{ABOUT}</div>" + '<div style="height:20px"></div>'


def settings_index(on=None):
    rows = (
        ("hubs", "home, connected"),
        ("accounts", "work, personal"),
        ("usage", "30 days"),
        ("look", "dusk, Hindi on"),
        ("notifications", "from the hub"),
        ("shells", "10 keys"),
        ("about", "0.29.0"),
    )
    warn = {"notifications": line("may be cut off in the background", "attention")}
    out = "".join(
        f'<div class="ac">{line(f"<b>{n}</b>" if n == on else n, mark=sign("here") if n == on else "", end=dim(v) + " " + icon("next", "text-dim", cls="in"))}{warn.get(n, "")}</div>'
        for n, v in rows
    )
    return f'<div style="height:4px"></div>{out}'


# ---- a shell
SCREEN = """~/parcel $ cargo test restart
   Compiling parcel v0.4.1
    Finished `test` profile in 6.21s
     Running tests/restart.rs

running 3 tests
test queue_is_there_again ... <g>ok</g>
test half_sent_goes_on ... <g>ok</g>
test old_queue_moves ... <g>ok</g>

test result: <g>ok</g>. 3 passed; 0 failed

~/parcel $ git status --short
 <b>M</b> src/queue.rs
 <b>M</b> src/upload.rs
<b>??</b> src/job.rs
~/parcel $ ls queue
0c1f.json  2ab9.json  77de.json
~/parcel $ """
KEYS = ("esc", "tab", "ctrl", "←", "↑", "↓", "→", "^C")
LH = 17


def screen_text():
    t = esc(SCREEN)
    for a, c in (("g", "run-bright"), ("b", "bad")):
        t = t.replace(f"&lt;{a}&gt;", f'<span style="color:{DUSK[c]}">').replace(f"&lt;/{a}&gt;", "</span>")
    return t + f'<span style="background:{DUSK["place"]}">&nbsp;</span>'


def keys(y, w, extra="", h=48):
    cells = "".join(f'<a style="{"color:" + DUSK["text"] + ";font-weight:600" if k == "ctrl" else ""}">{k}</a>' for k in KEYS)
    return f'<div class="ky" style="top:{y}px;width:{w}px;height:{h}px">{extra}{cells}</div>'


def keyboard(w, h=264):
    rows = ("qwertyuiop", "asdfghjkl", "zxcvbnm")
    k = "".join(f'<div>{"".join(f"<i>{c}</i>" for c in r)}</div>' for r in rows) + '<div><i style="flex:4">&nbsp;</i></div>'
    return f'<div class="kb" style="height:{h}px;width:{w}px"><p>the phone\'s own keyboard</p>{k}</div>'


def rows_of(px):
    return int(px // LH)


def shell_framed(w=W, h=H, kb=True):
    """Between the page's borders, on its ground: a head, the terminal, the keys on a ledge."""
    s = shell(G, w, h)
    s.icon("back", G["C"], 80, "text")
    s.text(G["T"], 80, ("cargo test restart", "text", "b"))
    s.text(G["T"], 100, ("a shell on heron, open here", "text-dim"))
    s.seal("heron", 24, w - G["R"], 85, to="r", free=True)
    low = h - 264 - 48 if kb else s.at - 48
    s.rect(0, low, w, (h if kb else s.at) - low, "surface", True, k="bar")
    s.rect(0, low, w, 1, "text-soft", k="lip")
    n = rows_of(low - 116 - 4)
    s.add(f'<pre class="tm" style="left:9px;top:116px;width:{w - 18}px;height:{n * LH}px">{screen_text()}</pre>' + keys(low, w) + (keyboard(w) if kb else ""))
    return s.html(), n, int((w - 18) // 7.2)


def shell_whole(w=W, h=H, kb=True):
    """The whole screen is the terminal: its one line at the foot has the way back and the keys."""
    s = S(DUSK, h, w, dict(M=0, C=20, T=40, X=w / 2, R=w))
    s.rect(0, 0, w, h, "ground", True, k="bar")
    s.text(20, 28, ("4:09", "text-soft"))
    s.text(w - 20, 28, ("84%", "text-soft"), to="r")
    low = h - (264 if kb else 24) - 48
    n = rows_of(low - 40 - 4)
    s.rect(0, low, w, 48, "surface", k="bar")
    s.rect(0, low, w, 1, "text-soft", k="lip")
    who = f'<a>{icon("back", "text")}</a><a class="sl">{seals.seal("heron", 18, DUSK)}</a>'
    s.add(f'<pre class="tm" style="left:4px;top:40px;width:{w - 8}px;height:{n * LH}px">{screen_text()}</pre>' + keys(low, w, who) + (keyboard(w) if kb else ""))
    return s.html(), n, int((w - 8) // 7.2)


MORE = f"""
.scr b.s{{font-weight:400;color:{DUSK["text-soft"]}}}.sl{{display:inline-block;vertical-align:-4px;margin-right:8px;height:18px}}.scr svg.in{{vertical-align:-3px;margin-left:4px}}
.fd{{padding:6px 0 10px}}.pa{{padding:8px 0 8px}}.w2{{margin-top:4px}}.w2 .wh{{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}.w3{{margin-top:8px}}.dy{{padding:16px 0 4px}}.mh{{padding:16px 0 4px}}.bk{{padding:8px 0}}
.ac{{padding:14px 0}}.ch_{{padding:10px 0}}.pl>summary .ln{{padding:10px var(--r) 10px calc(var(--t) - 1px)}}
.fi{{padding-bottom:0}}.big{{padding:8px 0 12px}}.us{{padding:8px 0}}.us summary .ln{{padding-top:0;padding-bottom:0}}.br{{margin:6px var(--r) 2px var(--f);height:3px;background:{DUSK["rule"]}}}.scr .br i{{position:static;height:3px;background:{DUSK["run"]}}}
.dt{{padding:8px 0 4px}}.dr{{display:flex;padding:4px var(--r) 4px calc(var(--f) - 1px);line-height:20px;color:{DUSK["text-soft"]}}}.dr .d{{flex:0 0 96px}}.dr span{{flex:1}}
i.cu{{position:static!important;display:inline-block!important;width:8px;height:16px;background:{DUSK["place"]};vertical-align:-3px;margin-left:1px}}.scr u{{text-decoration:none;background:{DUSK["attention-wash"]};color:{DUSK["text"]}}}
figcaption{{min-height:88px}}.wd figcaption{{min-height:20px}}.site{{margin:4px 20px;background:{DUSK["surface"]};font:14px/21px 'Plex Sans';color:{DUSK["text-soft"]};padding:14px 16px 20px;box-sizing:border-box}}.site p{{margin:0 0 10px}}.site h4{{font:600 18px/26px 'Plex Sans';margin:8px 0 2px;color:{DUSK["text"]}}}.site h5{{font:600 14px/20px 'Plex Sans';margin:16px 0 6px;color:{DUSK["text"]}}}.site a{{color:{DUSK["text"]};text-decoration:underline;text-underline-offset:3px}}.site .si{{color:{DUSK["text-dim"]};border-bottom:1px solid {DUSK["rule"]};padding-bottom:8px}}
.scr pre.tm{{font:12px/{LH}px 'Plex Mono';color:{DUSK["text"]};overflow:hidden;white-space:pre-wrap;word-break:break-all}}
.ky{{position:absolute;left:0;display:flex;align-items:center}}.ky a{{flex:1;font-size:13px;text-align:center;color:{DUSK["text-soft"]}}}.ky svg{{vertical-align:-3px}}.ky .sl{{margin:0}}
.kb{{position:absolute;left:0;bottom:0;background:#2a2a2c;padding:6px 4px;box-sizing:border-box;font:16px/40px 'Plex Sans';color:#ddd}}.kb p{{font-size:11px;line-height:20px;margin:0 0 4px 8px;color:#999;max-width:none}}.kb div{{display:flex;gap:5px;justify-content:center;margin-bottom:8px}}.scr .kb i{{position:static;flex:0 1 30px;background:#444447;border-radius:5px;text-align:center;font-style:normal}}
"""


def sections(p):
    now = OUT / "today"
    here = lambda n, c="<b>Today.</b>", w=344: fig(c, picture(now / f"{n}.png", w, 88, c)) if (now / f"{n}.png").exists() else ""
    pick = '<span class="pick">Our pick.</span>'
    wide = lambda c, body: fig(c, f'<div class="wide">{body}</div>', "wd")
    yield f"""<header>{art.svg(56, 56, f'<g fill="{p["text"]}">{art.wheel_body(192)}</g>', vb="-50 -50 100 100")}<h1>History, notebooks, statistics, settings, a shell</h1>
<p>The screens that still look as they did before. They stand on the lines of the list in your build; whatever you choose for a session’s left side does not touch them. All names and numbers are invented. The screens scroll, and lines with an arrow open.</p>
<h3>To answer by looking</h3><ol><li><a href="#history">History: by day, or by project?</a> We would keep the days.</li><li><a href="#settings">Settings: one page, or a list that leads to seven?</a> We would take the one page.</li><li><a href="#shell">A shell: between the borders, or the whole screen?</a> We would give it the whole screen, and we are not sure: the corners go.</li><li><a href="#wide">Unfolded: may a page take both panes, the list at the left and what you chose at the right?</a> Today each pane is a place of its own.</li></ol></header>"""
    days = page(FIND() + SIFT + by_day(), title="history")
    yield (
        '<section id="history"><h2>1. History</h2><p>Two uses: to find where something was said, and to go back to last week’s work. A row keeps what tells sessions apart: title, how long, machine, place, cost. Who launched it, the tokens and the number of messages go to the session’s own page.</p>'
        + row(
            here("hist"),
            fig(f"<b>A. By day.</b> {pick} What ran is bright by its sign, an ended one has none. A copy that went on elsewhere is a line under its first.", days),
            fig("<b>B. By project.</b> Folders with their sessions. Better for “what did we do on parcel”; but the app loads history a page at a time, so it is complete only when all is loaded.", page(FIND() + SIFT + by_place(), title="history")),
            fig("<b>Searching.</b> The same in both: what was said stands before where.", page(FIND("apostrophe") + SIFT + hits(), title="history")),
        )
        + "</section>"
    )
    yield (
        '<section id="notebooks"><h2>2. Notebooks</h2><p>One answer. Machines with their seals, notebooks under them. A notebook’s pages are drawn by yajna; the app gives them a head and stays out of the way. There is no picture of today’s list with notebooks in it, as the test hub had none.</p>'
        + row(
            fig("<b>The list.</b> A project is begun like a session: a line that opens a sheet.", page(books(), 1, brand=True, over=project_line)),
            fig("<b>A notebook.</b> Files and reload are words in its head’s second line.", page(site(W), 1, title="field-notes", under="lab on laptop", mach="laptop", over=f'<div style="position:absolute;top:112px;width:100%;{VARS}">{line("files", "text-soft", end="<b class=s>reload</b>")}</div>', at=144)),
        )
        + "</section>"
    )
    yield (
        '<section id="stats"><h2>3. Statistics</h2><p>One answer. The sum first, then each project with its share as a line, and on a tap what the hub knows of it. A chart over the days would be good here and is not drawn: the hub counts by period and not by day.</p>'
        + row(here("stat"), fig("<b>By project.</b> The word <i>by</i> opens the choice: project, account, model, machine, folder.", page(usage(), title="usage")), fig("<b>All folded.</b>", page(usage(opened=None), title="usage")))
        + "</section>"
    )
    yield (
        '<section id="settings"><h2>4. Settings</h2><p>Today they are in four tabs, one of them empty, and each setting has up to five lines of explanation. Here a setting is one line: a word and its value. A tap switches <i>on</i> and <i>off</i>; a value with an arrow opens a sheet. The explanations would move to the guide, which has only some of them today.</p>'
        + row(
            here("set"),
            fig(f"<b>A. One page.</b> {pick} Everything under headlines, about two screens. What needs you is in apricot.", page(settings_whole(), title="settings")),
            fig("<b>B. A list that leads.</b> One look says how everything is set; each change is one tap further.", page(settings_index(), title="settings")),
        )
        + "</section>"
    )
    (a, na, ca), (b, nb, cb) = shell_framed(), shell_whole()
    (c, nc, cc), (d, nd, cd) = shell_framed(kb=False), shell_whole(kb=False)
    yield (
        f'<section id="shell"><h2>5. A shell</h2><p>The one screen where rows are worth more than ornament. While you type, the first leaves {na} rows of {ca} letters and the second {nb} of {cb}; without the keyboard {nc} and {nd}. (The keyboard is taken as 264 high.) The terminal lies on dusk’s ground and not on black.</p>'
        + row(
            here("shell"),
            fig("<b>A. Between the borders.</b> A page like any other: title, machine, way back.", a),
            fig(f"<b>B. The whole screen.</b> {pick} The way back and the machine’s seal stand before the keys. Its title, <i>end this shell</i> and the keys’ own editor are behind the seal.", b),
        )
        + row(fig("<b>A, without the keyboard.</b>", c), fig("<b>B, without the keyboard.</b>", d))
        + "</section>"
    )
    w = WIDE // 2
    dhead = line("<b>Retry failed uploads</b>", end=seal("heron", 24)) + line("parcel:retry-queue, ended yesterday", "text-dim")
    left = lambda b: f'<div style="width:{w}px">{b}</div>'
    (e, ne, ce), _ = shell_whole(WIDE, TALL), 0
    yield (
        '<section id="wide"><h2>6. Unfolded</h2><p>A list at the left, what was chosen from it at the right, one place in both panes. That is how the steps beside the talk would stand too, if you choose them.</p>'
        + wide("<b>History.</b>", two(left(FIND() + SIFT + by_day(w)), talked(), title="history", rhead=dhead))
        + wide("<b>Notebooks.</b>", two(left(books("field-notes", w)), site(w), 1, brand=True, rhead=line("<b>field-notes</b>", end="<b class=s>files&nbsp; reload</b>") + line("lab on laptop", "text-dim")))
        + wide("<b>Statistics.</b>", two(left(usage("parcel", w, None)), detail(), title="usage", rhead=line("<b>parcel</b>", end="<b>4.8M</b>") + line("31 h 40 min in 14 sessions", "text-dim")))
        + wide("<b>Settings</b>, the list that leads at the left: unfolded, B costs no tap more than A.", two(left(settings_index("look")), LOOK, title="settings", rhead=line("<b>look</b>")))
        + wide(f"<b>A shell</b> takes the whole width: {ne} rows of {ce} letters while you type.", e)
        + "</section>"
    )
    words = (("पुस्तिका", "pustikā", "notebooks"), ("केंद्र", "kendra", "hubs: a centre"), ("रूप", "rūp", "look: a form"), ("सूचना", "sūcnā", "notifications: a notice"))
    yield (
        '<section id="words"><h2>New words</h2><p>Plain ones, as you like them. The page’s own word stands in its first line, where the page has a way back. इतिहास, कोष, उपयोग, टर्मिनल and परिचय were there already.</p><table class="words">'
        + "".join(f'<tr><td class="dv">{a}</td><td>{b}</td><td>{c}</td></tr>' for a, b, c in words)
        + "</table></section>"
    )


def run():
    p, out = DUSK, OUT / "rest.html"
    out.write_text(
        '<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>saarthi: the screens not drawn yet</title>'
        f"<style>{faces()}{CSS}{css(p)}{STYLE}{MORE}</style><body>{''.join(sections(p))}</body></html>"
    )
    print(out, f"{out.stat().st_size / 1e6:.1f} MB")
    return 0
