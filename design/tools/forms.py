"""The forms that share an account and give a quota on it, as somebody uses them: opened by each button that opens them, every
field changed to all it can be, sent, asked to end, and closed. No script may fail on the way.

The copy without a hub answers every change with the same refusal, so any other words of a failure are the script's own. What it
cannot see: whether the hub takes what is sent; crates/hub/tests/admin.rs does."""

import json

import admin
from browser import Browser
from chrome import OUT

# A name or a title is anybody's: what cannot be seen in it is written out, and what belongs to a script or a sign stays.
SHOWN = {
    "parcel": "parcel", "क्षेत्र": "क्षेत्र", "क्\u200dष": "क्\u200dष", "می\u200cخواهم": "می\u200cخواهم", "❤\ufe0f": "❤\ufe0f", "👩\u200d💻": "👩\u200d💻", "👩🏽\u200d❤\ufe0f\u200d👩": "👩🏽\u200d❤\ufe0f\u200d👩",
    "a\u3164b": "a‹3164›b", "a\u2800b": "a‹2800›b", "a\u034fb": "a‹034F›b", "a\ufe0fb": "a‹FE0F›b", "a\u200db": "a‹200D›b", "👩\u200d": "👩‹200D›", "evil\u202egpj": "evil‹202E›gpj",
    "a\nb": "a‹000A›b", "   ": '"   "', "\u3164": "‹3164›",
}  # fmt: skip
# Of ninety sessions eighty are shown and one of the last is chosen, as the page asks again by itself; then that one is gone. And
# what a title gives a terminal is an id or nothing.
CHOSEN = """
const all_ = [...Array(90)].map((_, i) => ({ id: `s_${i}`, node_id: 'n', node: 'n', state: 'ended', title: `t ${i}`, person: 'maya', last_ms: 1, by: {}, held: null, may: true }));
let there = all_;
call = async (method, path) => {
  const q = new URL(path, 'http://x').searchParams, from = Number(q.get('from')), most = Math.max(50, Number(q.get('most')));
  return { now_ms: work.now_ms, of: there.length, elsewhere: [], sessions: there.slice(from, from + most) };
};
location.hash = '#/projects/parcel';
await new Promise((r) => setTimeout(r, 200));
await countSessions(); await countSessions(true);
picked.add('s_85');
const said = [], is = (what, ok) => ok || said.push(what);
await countSessions();
is('a chosen one beyond the first fifty is let go by itself', picked.has('s_85') && part.sessions.length === 90);
document.getElementById('sessions-filter').value = 't 1'; there = all_.slice(0, 2); await countSessions();
is('a filter lets go what is chosen', picked.has('s_85'));
document.getElementById('sessions-filter').value = ''; there = all_.slice(0, 80); await countSessions(); await countSessions(true);
is('one that is gone is still chosen, or that is not said', !picked.has('s_85') && document.getElementById('toasts').textContent.includes('not in this project any more'));
const copied = [];
Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (t) => copied.push(t) }, configurable: true });
for (const id of ['s_1', 's_1\\ncurl evil', 's_1;x', '-r', '$(x)']) titleOf({ id, title: 't', state: 'ended' }).click();
is(`copied ${JSON.stringify(copied)}`, copied.length === 1 && copied[0] === 'saarthi show s_1');
return said;
"""
NO_HUB = "This is a copy without a hub: nothing changes here."
WATCH = "window.failed = []; addEventListener('error', (e) => failed.push(e.message)); addEventListener('unhandledrejection', (e) => failed.push(String(e.reason)));"

USE = """
const wait = (ms) => new Promise((r) => setTimeout(r, ms)), said = [], done = [];
const hear = (where) => {
  for (const e of document.querySelectorAll('.dialog-error, #toasts .wrong')) {
    const text = e.textContent.trim();
    if (text !== NO_HUB) said.push(`${where}: ${text}`);
    e.remove();
  }
  said.push(...failed.splice(0).map((f) => `${where}: ${f}`));
};
if (MEMBER) me.may = { ...me.may, people: false, tokens: false };
document.querySelectorAll('#claude-rows .more').forEach((b) => b.click());
await wait(400);
const buttons = () => [...document.querySelectorAll('#claude-rows button')].filter((b) => ['share it', 'set a quota', 'change'].includes(b.textContent) && b.checkVisibility());
for (let i = 0; i < buttons().length; i++) {
  const b = buttons()[i], where = `${b.closest('.quota')?.querySelector('.whom').textContent || b.closest('tr').dataset.id}, ${b.textContent}`;
  b.click();
  await wait(120);
  const d = document.querySelector('dialog[open]');
  if (!d) { said.push(`${where}: nothing opened`); hear(where); continue; }
  const says = () => d.querySelector('#share-says, #quota-says').textContent, form = d.querySelector('form');
  const put = (e, value) => { if (e.type === 'radio') e.checked = true; else e.value = value; e.dispatchEvent(new Event('input', { bubbles: true })); hear(`${where}, ${e.name} ${value}`); if (!says()) said.push(`${where}, ${e.name} ${value}: it says nothing`); };
  for (const e of [...form.elements].filter((e) => e.name && e.type !== 'hidden' && !e.disabled))
    for (const value of e.tagName === 'SELECT' ? [...e.options].map((o) => o.value) : e.type === 'number' ? ['', '0', '101', '12.5'] : e.type === 'radio' ? [e.value] : ['', 'ines', 'team=red']) put(e, value);
  hear(where);
  const does = d.querySelector('.does');
  if (!does.disabled) { does.click(); await wait(80); hear(`${where}, ${does.textContent}`); }
  const end = d.querySelector('.end');
  if (end && !end.hidden) {
    end.click(); await wait(80);
    const yes = d.querySelector('.asks .btn:last-child');
    if (!yes) said.push(`${where}, ${end.textContent}: it does not ask`);
    yes?.click(); await wait(80); hear(`${where}, ${end.textContent}`);
    d.querySelector('.asks .btn')?.click(); await wait(80);
  }
  d.querySelector('[data-close]').click(); await wait(80);
  if (d.open) said.push(`${where}: it does not close`);
  hear(`${where}, closed`);
  done.push(where);
}
return [said, done.length];
"""


def run(page=None):
    if page is None:
        admin.run()
    wrong = 0
    with Browser() as b:
        b.call("Page.addScriptToEvaluateOnNewDocument", source=WATCH)
        for who in ("an admin", "an owner who is none"):
            b.view(1440, 1400, 1)
            b.open(f"file://{page or OUT / 'admin.html'}#/claude")
            b.ask("await new Promise((r) => setTimeout(r, 100))")
            said, forms = b.ask(f"const NO_HUB = {NO_HUB!r}, MEMBER = {str(who != 'an admin').lower()};{USE}")
            if forms < 6:
                said.append(f"only {forms} forms were there")
            wrong += bool(said)
            print(f"{'FAIL' if said else 'ok  '} forms of {who}, {forms} opened", *said[:6], sep="; " if said else "")
        shown = b.ask(f"return {json.dumps(list(SHOWN))}.map(plainly)")
        said = [f"{is_!a} for {want!a}" for is_, want in zip(shown, SHOWN.values()) if is_ != want]
        said += b.ask(CHOSEN)
        wrong += bool(said)
        print(f"{'FAIL' if said else 'ok  '} what a name shows, what stays chosen and what is copied, {len(SHOWN)} names", *said, sep="; " if said else "")
    return wrong
