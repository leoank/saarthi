"""The round's page, everything in one file: `python3 -I page.py <today's pictures> <A's> <B's> <16 colours> <none> <out.html>`."""

import base64
import sys
from pathlib import Path

TODAY, A, B, FEW, NONE = (Path(p) for p in sys.argv[1:6])
SCREENS = [
    ("list", "The list", "What needs you, what works, what is ready, and beside it the one under the cursor."),
    ("session", "A session with its steps and agents", "The talk, its steps, the agents beside it, your prompt."),
    ("request", "A request in it", "The same session, asking whether it may run a command."),
    ("history", "History", ""),
    ("stats", "Statistics", ""),
    ("project", "The box for a project", "P on a session that has none."),
]
QUESTIONS = [
    ("Whose ground is under it?", "list-ground",
     "<b>My pick: the terminal's own.</b> It is a choice you made for all your programs, and painting over it makes a window in the window. <code>theme = \"dusk\"</code> in ctl.toml paints it.",
     "You chose dusk for the phone and the hub, and only a painted ground has the strips at the head and the foot. On a lighter ground of yours the quiet words have less contrast than the design asks for."),
    ("Two lines a session, or one?", "list",
     "<b>My pick: A, two lines with rest.</b> What a request wants is read without opening it.",
     "With more than ten sessions in a window of 24 lines, B shows all of them and A shows five."),
    ("What a step came to: at once, or when it is opened?", "session",
     "<b>My pick: A, its first lines and an edit's changes at once</b>, as it was.",
     "B is calmer, and a long turn is far shorter. What failed would have to show itself there too. This one I could be wrong about."),
    ("What is chosen: an edge, or the whole line?", "history",
     "<b>My pick: A, the crimson edge on a ground a little lighter.</b> The same in every list, picker and form; it stays readable with 16 colours and with none.",
     "On a wide window B is found faster by an eye that was somewhere else."),
]


def picture(path, alt):
    data = base64.b64encode(path.read_bytes()).decode()
    return f'<img loading="lazy" alt="{alt}" src="data:image/png;base64,{data}">'


def shown(name):
    out = []
    for look in ("dusk", "day"):
        for w in (80, 120, 200):
            cells = "".join(
                f"<figure><figcaption>{label}</figcaption>{picture(where / f'{name}-{look}-{w}.png', f'{name}, {label}')}</figure>"
                for where, label in ((A, "<b>A, the open page</b> &middot; built"), (B, "<b>B, the ledger</b> &middot; drawn only"), (TODAY, "as it was"))
            )
            out.append(f'<div class="set {look} w{w}">{cells}</div>')
    return "".join(out)


def also(items):
    return '<div class="also">' + "".join(f"<figure><figcaption>{t}</figcaption>{picture(p, t)}</figure>" for t, p in items) + "</div>"


questions = "".join(
    f'<li><h3>{q}</h3><p>{pick}</p><p class="doubt">My doubt: {doubt}</p><p><a href="#{at}">Look</a></p></li>' for q, at, pick, doubt in QUESTIONS
)
screens = "".join(f'<section id="{n}"><h2>{t}</h2><p>{d}</p>{shown(n)}</section>' for n, t, d in SCREENS)
grounds = also([
    ("on a dark ground of your own (the default)", A / "list-terminal_1e1e2e-120.png"),
    ("on a white one (the default)", A / "list-terminal_ffffff-120.png"),
    ("<code>theme = \"dusk\"</code>", A / "list-dusk-120.png"),
    ("<code>theme = \"soot\"</code>", A / "list-soot-120.png"),
    ("<code>theme = \"lac\"</code>", A / "list-lac-120.png"),
    ("<code>theme = \"day\"</code>", A / "list-day-120.png"),
    ("16 colours", FEW / "session-terminal_101010-120.png"),
    ("NO_COLOR", NONE / "request-terminal_101010-120.png"),
])
rest = also([
    ("machines", A / "machines-dusk-120.png"), ("accounts", A / "accounts-dusk-120.png"),
    ("a new session", A / "form-dusk-120.png"), ("a question, from the list", A / "question-dusk-120.png"),
    ("background shells", A / "shells-dusk-120.png"), ("model and effort", A / "model-dusk-120.png"),
    ("the agents in a narrow window", A / "agents-dusk-80.png"), ("no link to the hub, 80 columns", A / "lost-dusk-80.png"),
])
html = f"""<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>The terminal, round 8</title><style>
:root{{--g:#121010;--s:#171413;--t:#e9e2d2;--q:#a69d8c;--r:#3a3532;--p:#c2454b}}
body{{margin:0;background:var(--g);color:var(--t);font:15px/24px "IBM Plex Mono",ui-monospace,Menlo,monospace}}
main{{max-width:1900px;margin:auto;padding:24px 24px 96px}}
h1{{font-size:20px}}h2{{font-size:17px;border-top:1px solid var(--r);padding-top:16px;margin:56px 0 4px}}h3{{font-size:15px;margin:0}}
p{{max-width:90ch;margin:4px 0 12px;color:var(--q)}}p b,li b{{color:var(--t)}}a{{color:var(--t)}}code{{background:var(--s);color:var(--t);padding:0 4px}}
ol{{display:grid;grid-template-columns:repeat(auto-fit,minmax(380px,1fr));gap:24px;padding-left:20px}}
nav{{position:sticky;top:0;background:var(--g);border-bottom:1px solid var(--r);padding:10px 24px;z-index:1;display:flex;gap:24px;flex-wrap:wrap}}
label{{cursor:pointer;color:var(--q);margin-right:12px}}input{{accent-color:var(--p)}}
figure{{margin:0 0 24px}}figcaption{{color:var(--q);padding:4px 0}}img{{display:block;max-width:100%;height:auto;border:1px solid var(--r)}}
.set{{display:none;gap:24px}}.w80{{grid-template-columns:repeat(auto-fit,minmax(480px,1fr))}}.w120{{grid-template-columns:repeat(auto-fit,minmax(760px,1fr))}}
.also{{display:grid;gap:24px;grid-template-columns:repeat(auto-fit,minmax(620px,1fr))}}
{"".join(f'body:has(#{l}:checked):has(#w{w}:checked) .{l}.w{w}{{display:grid}}' for l in ("dusk", "day") for w in (80, 120, 200))}
@media(max-width:800px){{.set,.also,ol{{grid-template-columns:1fr!important}}}}
</style><nav><span><label><input type="radio" name="l" id="dusk" checked> dusk</label><label><input type="radio" name="l" id="day"> day</label></span>
<span><label><input type="radio" name="w" id="w80"> 80 columns</label><label><input type="radio" name="w" id="w120" checked> 120</label><label><input type="radio" name="w" id="w200"> 200</label></span></nav>
<main><h1>The terminal in the design: two answers</h1>
<p>The TUI's own cells, drawn by kitty's rasteriser, with invented names. The first is built and can be run; the second is a drawing. Keys are the same in all three.</p>
<h2>Four questions</h2><ol>{questions}</ol>{screens}
<section id="list-ground"><h2>Grounds, themes, fewer colours</h2><p>A alone. The Hindi is there where the terminal says that it can draw it, which today is kitty outside tmux.</p>{grounds}</section>
<section><h2>The other screens of A</h2>{rest}</section></main></html>"""
Path(sys.argv[6]).write_text(html)
print(len(html) // 1000, "kB")
