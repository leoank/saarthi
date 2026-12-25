"""The page that shows the hub's second round: one file, every screen in it the real page with invented answers, live."""

import base64
import json

import web

CSS = """
:root{--g:#070606;--t:#e9e2d2;--s:#b3aea3;--d:#8d9693;--r:#363331;--p:#8bbeae}
*{box-sizing:border-box}html{background:var(--g);color:var(--s);-webkit-text-size-adjust:none}
body{margin:0;padding:40px 28px 120px;font:400 15px/24px 'Saarthi Sans','Anek Devanagari',sans-serif}
main{max-width:1312px;margin:0 auto}
h1,h2,h3,b,strong,figcaption,.switch{font-family:'Saarthi Mono',monospace}
h1{color:var(--t);font-size:22px;line-height:32px;margin:0 0 12px}
h2{color:var(--t);font-size:20px;line-height:28px;margin:104px 0 12px;border-top:1px solid #575352;padding-top:20px}
h3{color:var(--t);font-size:15px;line-height:24px;margin:56px 0 8px}
h3 em{color:var(--p);font-style:normal;font-weight:400}
p,li{max-width:76ch;margin:0 0 12px}ol,ul{padding-left:24px;margin:0 0 12px}ol b,p b{color:var(--t);font-size:14px}
q{quotes:none;color:var(--t)}
figure{margin:0;flex:none}figcaption{font-size:13px;line-height:20px;margin:0 0 12px;min-height:20px;color:var(--d)}
figcaption b{color:var(--t)}
.row{display:flex;flex-wrap:wrap;gap:32px 28px;margin:24px 0 0;align-items:flex-start}
.four figcaption{min-height:80px}
.wide{max-width:100%;overflow-x:auto}
.f{position:relative;overflow:hidden;background:#121010}
.f iframe{position:absolute;border:0}
.switch{display:flex;flex-wrap:wrap;gap:8px 32px;margin:20px 0;font-size:13px}
.switch span{display:flex;gap:4px;align-items:center;color:var(--d)}
.switch button{font:inherit;color:var(--s);background:none;border:1px solid transparent;padding:4px 8px;cursor:pointer}
.switch button:hover{color:var(--t)}.switch button[aria-pressed=true]{color:var(--t);border-color:#575352}
.switch button:focus-visible{outline:2px solid var(--t);outline-offset:2px}
"""

JS = """
const text = (id) => document.getElementById(id).textContent.replaceAll('<\\\\/script', '<' + '/script');
const BASE = { new: text('base-new'), old: text('base-old') };
const fill = (f) => {
  const how = Object.assign({ view: 'overview', theme: 'dusk', side: 'line', btn: 'ground' }, JSON.parse(f.dataset.how));
  const i = document.createElement('iframe');
  const [w, h, x, y] = f.dataset.box.split(',').map(Number);
  i.style.cssText = `width:${w}px;height:${h}px;left:${-x}px;top:${-y}px`;
  i.title = f.dataset.title || how.view;
  i.srcdoc = (how.old ? BASE.old : BASE.new).replace('__ATTRS__', `data-side="${how.side}" data-btn="${how.btn}"`).replace('__HUB2__', JSON.stringify(how));
  f.replaceChildren(i);
};
const near = new IntersectionObserver((all) => all.forEach((e) => { if (e.isIntersecting) { near.unobserve(e.target); fill(e.target); } }), { rootMargin: '1200px' });
document.querySelectorAll('.f').forEach((f) => near.observe(f));
const live = document.getElementById('live');
for (const b of document.querySelectorAll('.switch button')) b.onclick = () => {
  const [k, v] = b.dataset.set.split('=');
  for (const o of document.querySelectorAll(`.switch [data-set^="${k}="]`)) o.setAttribute('aria-pressed', o === b);
  if (k === 'width') { live.dataset.box = v + ',728,0,0'; live.style.width = v + 'px'; }
  else { const how = JSON.parse(live.dataset.how); if (k === 'open') how.open = how.asks = v ? v.split('+') : []; else how[k] = v; live.dataset.how = JSON.stringify(how); }
  fill(live);
};
"""


def frame(w, h, how, box=None, title=""):
    """A window of w by h on a page of `box`: its width and height, and where the window stands on it."""
    data = json.dumps(how).replace("'", "&#39;")
    return f"<div class=\"f\" style=\"width:{w}px;height:{h}px\" data-box=\"{','.join(map(str, box or (w, h, 0, 0)))}\" data-title=\"{title}\" data-how='{data}'></div>"


def fig(caption, w, *a, **k):
    return f'<figure style="width:{w}px;max-width:100%"><figcaption>{caption}</figcaption><div class="wide">{frame(w, *a, **k)}</div></figure>'


def row(*figures, cls=""):
    return f'<div class="row {cls}">{"".join(figures)}</div>'


def switch():
    group = lambda name, key, *options: f"<span>{name} " + "".join(f'<button type="button" data-set="{key}={v}" aria-pressed="{str(i == 0).lower()}">{t}</button>' for i, (t, v) in enumerate(options)) + "</span>"
    return (
        '<div class="switch">'
        + group("list", "side", ("A one line", "line"), ("B Latin", "latin"), ("C where you are", "here"))
        + group("buttons", "btn", ("A ground", "ground"), ("B prompt", "prompt"), ("C fold", "fold"))
        + group("theme", "theme", ("dusk", "dusk"), ("day", "day"), ("soot", "soot"), ("lac", "lac"))
        + group("width", "width", ("1280", "1280"), ("phone", "412"))
        + "</div>"
    )


def body():
    full = lambda how, h=728: (1280, h, how)
    side = lambda caption, how: fig(caption, 300, 728, how, (1280, 728, 0, 0))
    main = lambda caption, how, h: fig(caption, 976, h, how, (1280, h, 304, 0))
    both = ["client phone", "client desk"]

    def buttons(letter, name, btn, pick, says, phone):
        asks = dict(view="clients", btn=btn, open=both, asks=["client desk"])
        return (
            f"<h3>{letter}. {name} {pick}</h3><p>{says}</p>"
            + row(
                main("<b>People.</b> The act of the page, and an act in a row.", dict(view="people", btn=btn), 600),
            )
            + row(main("<b>Clients, two rows open.</b> <i>phone</i> has its token to rotate or revoke; <i>desk</i> asks, in its own place.", asks, 940))
            + row(fig("<b>Every state.</b> Move over them, tab through them: they answer.", 1304, 590, dict(sheet="states", btn=btn)))
            + row(
                fig(f"<b>On a phone, the hub.</b> {phone}", 412, 780, dict(view="people", btn=btn, open=["person tomas"])),
                fig("<b>In the app:</b> a session's sheet, its question, and a list one can add to.", 412, 780, dict(sheet="app", btn=btn)),
            )
        )

    return f"""
<h1>The hub's page, second round</h1>
<p>Nothing here is built into the hub. Every picture is the page itself with invented answers, so it can be clicked: open a row, press <i>revoke</i>, go to another page. <i>Today</i> is the first version, as built.</p>
<h3>To answer by looking</h3>
<ol>
<li><b>The list: A, B or C?</b> We would take A. Our doubt: the English words no longer begin on one edge.</li>
<li><b>Buttons: A, B or C?</b> We would take A. Our doubt: its one bright block is the brightest thing on a calm page.</li>
<li><b>May the head go?</b> The mark then stands over the list, you stand at its foot, and passkeys move into settings. We would do it. Our doubt: on a phone, sign out is then two taps away.</li>
<li><b>The badges: are these the figures you had in mind for people?</b> We would take them, on round tiles. Our doubt: they are brighter than the animals, and a person may read something into a pose.</li>
</ol>

<h3>The page with our picks</h3>
<p>Change the answers here to see them together. Each button starts the page again.</p>
{switch()}
<div class="wide"><div class="f" id="live" style="width:1280px;height:728px" data-box="1280,728,0,0" data-title="the page with our picks" data-how='{{"view":"overview"}}'></div></div>
{row(fig("<b>Today.</b>", *full(dict(old=True))))}

<h2>1. The list at the side</h2>
<p>The Hindi began at 44 and the English at 140, with up to 78 px of nothing between them. The eye went down each column and never across. In a heading the two stand 12 px apart under one line, and are read as one.</p>
{row(
    side("<b>Today.</b> Two lists.", dict(old=True, view="people")),
    side("<b>A. One line.</b> Our pick. The Hindi word's own headline goes on over the English, in its weight.", dict(view="people", side="line")),
    side("<b>B. Latin alone.</b> The Hindi is on the page's heading only. The quietest.", dict(view="people", side="latin")),
    side("<b>C. Where you are.</b> Latin, and the open page alone has the whole mark.", dict(view="people", side="here")),
    cls="four",
)}
<p style="margin-top:32px">Two scripts one under the other, as on a railway station's board, were tried and thrown out: seven pages became fourteen lines.</p>

<h2>2. Buttons</h2>
<p><i>+ onboard a person</i> was a word at the end of a line. It stood where the overview has <i>all</i> and <i>7 days</i>, in the same type, so nothing said that it does something and they lead somewhere. In all three answers:</p>
<ul>
<li>A page has at most one main act. It belongs to the page's headline.</li>
<li>A link has a line under it. Your place has the leaf. A filter is a field or a tick. None of them looks like a button.</li>
<li>What cannot be undone never stands in a list. It is in the opened row, alone at the right, in pink, and it asks in its own place and not in a window over the page.</li>
<li>While it works, the wheel turns in the button. What is not allowed is dashed, as a machine that is off, and says why beside it.</li>
</ul>
{row(main("<b>Today, people.</b>", dict(old=True, view="people"), 520))}
{row(main("<b>Today, clients.</b> The row's acts are words too. Open one.", dict(old=True, view="clients"), 520))}
{buttons("A", "On a ground of its own", "ground", "<em>Our pick.</em>",
    "What can be pressed lies on a ground; nothing else in a row does. The main act is lit, as a terminal marks a word by turning ink and ground round, and hangs from the headline. Other acts are dim.", "The same place; it fits beside the title.")}
{buttons("B", "Behind the prompt", "prompt", "",
    "What does something starts with the prompt's chevron. The main act is a line to write on, like the app's new session, over the list that it adds to. The chevron turns into the wheel. The quietest; but beside a chevron that opens a row, a word has to be read to be a button.", "The line is as wide as the screen.")}
{buttons("C", "Under a folded line", "fold", "",
    "The headline goes on over the word and folds round its corners, as you asked for the edge over <i>working</i> in the app. No ground at all. It is the most of this design; a word under a bracket may also look like a tab.", "The headline folds at its end.")}

<h2>3. Who is here, and settings</h2>
<p>Your badge, name and role stand at the foot of the list, with <i>settings</i> and <i>sign out</i> under them. The head had nothing else left to say, so it is gone: the page begins at the height of the mark, and one sees 78 px more of it. Settings has the theme, the Hindi and your passkeys; <i>passkeys</i> leaves the list, since they are yours and not the hub's.</p>
{row(fig("<b>Settings.</b> Each theme is shown and not named only. Choose one, or switch the Hindi off.", *full(dict(view="account"), 900)))}
{row(fig("<b>By day.</b>", *full(dict(view="account", theme="day"), 900)))}
<h3>On a phone</h3>
<p>The list is not there, so a line over the lower border says where one is and opens it, as the guide's line does with its chapters. You stand at its foot there too.</p>
{row(
    fig("<b>Overview.</b>", 412, 860, dict(view="overview")),
    fig("<b>The list, opened.</b>", 412, 860, dict(view="people", pages=True)),
    fig("<b>Settings.</b>", 412, 860, dict(view="account")),
)}

<h2>4. A badge for each kind</h2>
<p>The outline says what kind of thing it is, before the figure says which one: a square seal, a round medallion, a device, a rough coin, a bundle of leaves. Colour helps to tell one from another and never says the kind.</p>
<ul>
<li><b>Machines</b> are animals only. A rhinoceros takes the pot's place in the rule and a hare the boat's, both from the seals and tablets of the Indus. A machine that had a pot or a boat gets that animal and keeps its stone and its three strokes. No other machine changes.</li>
<li><b>People</b> are one body in eight poses, two triangles that meet at the waist, as painted on the pots of Navdatoli and the rock of Bhimbetka. No hair, dress, tool or trade, and it is in the page's ink, dark by day and light by night, so that it is nobody's skin. The name's hash gives pose and colour.</li>
<li><b>Clients</b> are what they are: phone, terminal, web page or app. The name gives the colour and the pattern, from painted pots. The hub does not know today what a client is: it would ask when one is added.</li>
<li><b>Accounts</b> are coins cut from a strip and punched, the oldest of the country. They have no colour, as settled.</li>
<li><b>A notebook</b> is palm leaves on a cord, one for all: it always stands under its machine's seal.</li>
</ul>
{row(fig("<b>The kinds at 20 px,</b> mixed. As they are; without colour; without colour and blurred.", 560, 156, dict(sheet="kinds")))}
{row(fig("<b>The sets in dusk,</b> at 80, 40 and 20 px.", 816, 1260, dict(sheet="badges")))}
{row(fig("<b>By day.</b>", 816, 1260, dict(sheet="badges", theme="day")))}
<h3>In their places</h3>
{row(fig("<b>Machines, today.</b> <i>kestrel</i> has a pot and <i>laptop</i> a boat.", *full(dict(old=True, view="nodes"))))}
{row(fig("<b>Machines.</b> <i>kestrel</i> and <i>laptop</i> have their stone and strokes still.", *full(dict(view="nodes"))))}
{row(fig("<b>People, by day,</b> with one who has left.", *full(dict(view="people", theme="day", gone=True))))}
{row(fig("<b>Accounts.</b>", *full(dict(view="claude"))))}

<h2>Thrown out</h2>
<p>Some were drawn, some only thought through.</p>
<ul>
<li>One Hindi letter as a sign before each English word: को and नी alone are other words, and a letter in front of a line numbers it.</li>
<li>Hindi over English in the list: fourteen lines.</li>
<li>People as heads in profile: hair and a nose say who somebody is.</li>
<li>People who drum, fish, throw pots or carry water, though the old pictures have them: in India a trade can say a caste. Also an archer and a flute player, whom a reader of Hindi takes for gods.</li>
<li>A coin with three hills, which looked like the sign for users; one with a tree, which had a trident in it.</li>
<li>Figures in the stones' browns: that was skin.</li>
<li>A notebook as a board with two holes: a music cassette.</li>
</ul>
"""


def html(new, old):
    faces = ""
    made = body()
    for name, (family, weight, style, data) in web.fonts(made, sans=True).items():
        faces += f"@font-face{{font-family:'{family}';font-weight:{weight};font-style:{style};src:url(data:font/woff2;base64,{base64.b64encode(data).decode()}) format('woff2')}}"
    keep = lambda text: text.replace("</script", "<\\/script")
    return (
        f'<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Hub, round 2</title><style>{faces}{CSS}</style>'
        f'<main>{made}</main><script type="text/plain" id="base-new">{keep(new)}</script><script type="text/plain" id="base-old">{keep(old)}</script><script>{JS}</script>'
    )
