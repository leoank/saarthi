"""The gallery of round 7, one file with everything in it. The next round's page starts from a copy of this one."""

import base64
import io
import json

import art
import hub
import phone
import shapes
import theme
from chrome import HERE, OUT, faces
from grid import CSS
from phone import STATES
from PIL import Image
from views import FILTERS, VIEWS, states

EARLIER = HERE.parents[1] / "docs/design/img"
NIGHTS = (
    ("dusk", "साँझ", "Dusk", "Both of them. Teal in the shade and in six leaves, lac in the seventh and in the corners. <b>Chosen.</b>"),
    ("soot", "काजल", "Soot", "Round 5’s hub, taken to the phone."),
    ("lac", "लाख", "Lac", "Round 5’s lac. The red is only in the strips and in the leaves."),
)
WORDS = (
    ("निर्देश", "nirdeśa", "your prompt", "the owner’s"),
    ("प्रयास", "prayāsa", "effort", "suggested, for तप"),
    ("अस्वीकृत", "asvīkṛta", "refusals", "suggested, for निषेध"),
    ("विन्यास", "vinyāsa, arrangement", "runs with", "new, on About and Machine"),
    ("उपयोग", "upayoga, use", "usage", "new, on About"),
)
CAPTIONS = dict(
    inbox="Agents",
    rest="A session at rest",
    session="A session with a question",
    five="Five wait",
    empty="Nobody waits",
    machines="Machines",
    machine="One machine",
    about="About a session",
    new_sheet="New session",
    model="Model and effort",
    modes="Permission mode",
)


def picture(path, width, quality=90, alt=""):
    data = io.BytesIO()
    Image.open(path).convert("RGB").save(data, "WEBP", lossless=quality is None, quality=quality or 80, method=4)
    return f'<img alt="{alt}" style="width:{width}px" src="data:image/webp;base64,{base64.b64encode(data.getvalue()).decode()}">'


def word(p, text, size=17):
    g, *_, left, right = art.deva(text, 600, 92)
    z, (_, top, _, foot) = size / 0.638, g.bounds
    d = shapes.geom_d(g.simplify(0.0008), z, -left * z, -top * z)
    return f'<span class="dvs">{art.svg((right - left) * z, (foot - top) * z, f"""<path fill-rule="evenodd" fill="{p["text"]}" d="{d}"/>""", label=text)}</span>'


def fig(caption, body, cls=""):
    return f'<figure class="{cls}"><figcaption>{caption}</figcaption>{body}</figure>'


def row(*figures, cls=""):
    return f'<div class="row {cls}">{"".join(figures)}</div>'


def wide(body):
    return f'<div class="wide">{body}</div>'


def screen(make, p):
    """A page, or a sheet lying on the page it was opened from."""
    s = make(p)
    return s[0] if isinstance(s, tuple) else s.html()


def shown(makes, p):
    return row(*[fig(CAPTIONS[make.__name__], screen(make, p)) for make in makes])


def kept(name):
    path = OUT / name
    return json.loads(path.read_text()) if path.exists() else {}


def calm_table(where):
    rows = "".join(
        f"<tr><td>{k.split(', ')[1]}</td><td>{m['mean']:.4f}</td><td>{m['ground']}</td><td>{m['ground_chroma']:.4f}</td><td>{m['tinted']:.1%}</td><td>{m['coloured']:.2%}</td></tr>"
        for k, m in kept("calm.json").items()
        if k.startswith(where)
    )
    return f"<table><tr><th>{where}</th><th>chroma, mean</th><th>ground</th><th>its chroma</th><th>pixels over .02</th><th>over .05</th></tr>{rows}</table>"


def new_session(p, take):
    return f'<div style="height:200px;width:412px;overflow:hidden"><div style="margin-top:-716px">{phone.inbox(p, take=take).html()}</div></div>'


def sections(p, day):
    yield f"""<header>{art.svg(72, 72, f'<g fill="{p["text"]}">{art.wheel_body(192)}</g>', vb="-50 -50 100 100")}<h1>Calm ground, corners without sides, a prompt with its icons</h1><p>Round 7.</p>
<h3>To answer by looking</h3><ol><li><a href="#nights">Which night: dusk, soot or lac?</a></li><li><a href="#new">The new session’s line: on a surface, in full light, or under a headline?</a></li><li><a href="#prompt">Do the five signs for permission read without their words?</a></li></ol></header>"""
    nights = [
        fig(f'<b class="dv">{hi}</b> {en}', phone.inbox(theme.load(n)).html() + f'<p class="say">{say}</p>') for n, hi, en, say in NIGHTS
    ]
    hubs = [fig(f'<b class="dv">{hi}</b> {en}, the hub', wide(hub.overview(theme.load(n)).html()), "hubf") for n, hi, en, _ in NIGHTS]
    yield (
        '<section id="nights"><h2>1. Three nights, beside round 5</h2><p>The ground is nearly without colour, and colours stand on it small. Each is a step quieter than in round 6, and the mark of your place is crimson again.</p>'
        + row(*nights, fig("Round 5, lac", picture(EARLIER / "round-5-phone.webp", 412, alt="round 5, the phone in lac")))
        + "".join(hubs)
        + fig("Round 5, the hub", wide(picture(EARLIER / "round-5-hub.webp", 1280, alt="round 5, the hub")), "hubf")
        + f"<h3>Measured on the pictures, in OKLCH</h3>{row(calm_table('hub'), calm_table('phone'))}</section>"
    )
    yield (
        '<section id="screens"><h2>2. The phone: two lines and four corners</h2><p>Nothing joins the corners down the sides. Each turns inward for two leaves and stops.</p>'
        + shown((phone.inbox, phone.rest, phone.session), p)
        + f'<h3>A corner, enlarged</h3><div class="zoom">{phone.inbox(p).html()}</div></section>'
    )
    yield (
        '<section id="new"><h2>3. A new session</h2><p>It is no tab. It is the line where the list ends, and it stays there while the list goes on under it. It says where it will start; the arrow changes that.</p>'
        + row(
            fig("On a surface, under a line of cream. <b>Chosen</b>", new_session(p, "surface")),
            fig("In full light", new_session(p, "light")),
            fig("Under a headline of its own", new_session(p, "headline")),
        )
        + f"<h3>What it opens</h3>{row(fig('A sheet: one sentence is enough', screen(phone.new_sheet, p)), fig('By day', screen(phone.new_sheet, day)))}</section>"
    )
    yield (
        '<section id="prompt"><h2>4. The prompt, with its icons</h2><p>The chevron is the prompt’s own sign. Before a bar, the agent asks. Two go ahead with edits. Three ask nothing. With dots it only looks ahead, and with the model’s diamond Claude decides.</p>'
        + wide(phone.icon_sheet(p).html())
        + "<h3>In its states</h3><p>Loudest is the line you write on. What it may do and what thinks stand under it, at the two ends; each half is a target 48 px high.</p>"
        + row(*[fig(q[0].upper() + q[1:], phone.foot(p, q).html()) for q in STATES])
        + f"<h3>What the two open</h3>{shown((phone.modes, phone.model), p)}</section>"
    )
    yield (
        '<section id="about"><h2>5. About a session, and a machine</h2><p>It opens with the session itself. Then what can be changed, in the prompt’s own icons. Then what it has used, drawn. Ending it stands apart, and asks. All of it is what the app knows today, but for the times of the turns on one line, which the transcript has.</p>'
        + row(
            fig("About a session", phone.about(p).html()),
            fig("After “end the session”", phone.about(p, asking=True).html()),
            fig("A machine, in the same order", phone.machine(p).html()),
        )
        + "</section>"
    )
    by_day = (
        phone.inbox,
        phone.rest,
        phone.session,
        phone.five,
        phone.empty,
        phone.machines,
        phone.machine,
        phone.about,
        phone.model,
        phone.modes,
    )
    yield f'<section id="all"><h2>6. The rest, and the day</h2><h3>Night</h3>{shown((phone.five, phone.empty, phone.machines), p)}<h3>Day</h3>{shown(by_day, day)}</section>'
    pages = (
        ("Overview", hub.overview, p),
        ("Machines", hub.machines_page, p),
        ("Overview by day", hub.overview, day),
        ("Machines by day", hub.machines_page, day),
    )
    yield '<section id="hub"><h2>7. The hub</h2>' + "".join(fig(c, wide(make(q).html()), "hubf") for c, make, q in pages) + "</section>"
    terminals = (
        ("Agents", "tui-agents.png"),
        ("A session with a question", "tui-session.png"),
        ("Plain, for any 24-bit terminal", "tui-agents-plain.png"),
    )
    if all((OUT / file).exists() for _, file in terminals):
        yield (
            '<section id="tui"><h2>8. The terminal</h2><p>Drawn by kitty’s own rasteriser from the files, without a window. <code>cat design/out/tui-agents.ansi</code> in 100 columns by 41 rows; <code>tui-session.ansi</code> is beside it, and a <code>-plain</code> one of each.</p>'
            + row(*[fig(c, picture(OUT / file, 867, None, c)) for c, file in terminals])
            + "</section>"
        )
    contrasts = "".join(f"<li>{k} <b>{v:.2f}</b></li>" for k, v in kept("contrast.json").items())
    yield (
        '<section id="checks"><h2>Words, checks, and what does not hold yet</h2><h3>Words that are new since round 6</h3><table class="words">'
        + "".join(f"<tr><td>{word(p, hi)}</td><td>{sound}</td><td>{en}</td><td>{who}</td></tr>" for hi, sound, en, who in WORDS)
        + f"</table><h3>The four states</h3>{FILTERS}{row(*[fig(c, states(p, v)) for c, v in VIEWS])}"
        + """<div class="row cols"><div><h3>What does not hold yet</h3><ul><li>Not seen on a phone, in Compose, in a kitty window or under tmux. On a dim or a very bright screen the ornament may vanish.</li><li>The three nights are close. On a poor panel they may look the same but for their ends.</li><li>The new session’s line takes 56 px from the list on every screen that has it.</li><li>Code wraps at 38 letters; a wide diff wants a page of its own.</li></ul></div>"""
        + f'<div><h3>Lowest contrast of any word or icon</h3><ul class="nums">{contrasts}</ul></div></div></section>'
    )


def css(p):
    return f"""*{{box-sizing:border-box}}html{{color-scheme:dark}}body{{margin:0;background:#050505;color:{p["text-soft"]};font:15px/24px 'Plex Sans',sans-serif}}
a{{color:{p["text"]};text-underline-offset:4px}}header,section{{padding:48px 28px 64px}}header{{padding-bottom:0}}
h1{{font:600 28px/36px 'Plex Mono';color:{p["text"]};margin:28px 0 8px;max-width:900px}}p{{margin:0 0 20px;max-width:680px}}ol,ul{{padding-left:20px;margin:0}}li{{margin:4px 0}}
h2{{font:600 20px/28px 'Plex Mono';color:{p["text"]};border-top:1px solid {p["rule-strong"]};padding-top:16px;margin:0 0 20px}}h3{{font:600 15px/24px 'Plex Mono';color:{p["text"]};margin:32px 0 8px}}
.row{{display:flex;flex-wrap:wrap;gap:32px 28px;align-items:flex-start;margin-bottom:28px}}figure{{margin:0;max-width:100%}}
figcaption{{font:13px/20px 'Plex Mono';color:{p["text-dim"]};margin:0 0 12px;max-width:412px;min-height:20px}}figcaption b,.say b{{color:{p["text"]}}}
.hubf{{margin-bottom:40px}}.say{{margin:16px 0 0;max-width:412px}}img{{display:block;max-width:100%;height:auto}}.wide img{{max-width:none}}code{{font:14px 'Plex Mono';color:{p["text"]}}}
.wide{{overflow-x:auto;margin-bottom:12px}}.dv{{font-family:'Anek Devanagari';font-weight:600;font-size:17px}}.dvs{{display:inline-block}}
.cols>div{{flex:1 1 320px;max-width:480px}}.nums{{font:13px/20px 'Plex Mono';list-style:none;padding:0}}.nums b{{color:{p["text"]}}}
table{{border-collapse:collapse;font:13px/20px 'Plex Mono'}}td,th{{text-align:left;padding:8px 22px 8px 0;border-bottom:1px solid {p["rule"]};font-weight:400;vertical-align:middle}}th{{color:{p["text-dim"]}}}
.zoom{{width:824px;height:300px;overflow:hidden;max-width:100%}}.zoom>div{{transform:scale(4);transform-origin:0 0}}
@media (max-width:500px){{header,section{{padding-left:0;padding-right:0}}h1,h2,h3,p,figcaption,ul,ol{{margin-left:16px;margin-right:16px}}header>svg{{margin-left:16px}}.row,table{{overflow-x:auto}}table{{display:block;margin:0 16px}}.zoom{{max-width:412px}}}}"""


def run():
    p, out = theme.DUSK, OUT / "index.html"
    out.write_text(
        '<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>saarthi: a calm ground</title>'
        f"<style>{faces()}{CSS}{css(p)}</style><body>{''.join(sections(p, theme.DAY))}</body></html>"
    )
    print(out, f"{out.stat().st_size / 1e6:.1f} MB")
    return 0
