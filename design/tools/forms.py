"""The forms that share an account and give a quota on it, as somebody uses them: opened by each button that opens them, every
field changed to all it can be, sent, asked to end, and closed. No script may fail on the way.

The copy without a hub answers every change with the same refusal, so any other words of a failure are the script's own. What it
cannot see: whether the hub takes what is sent; crates/hub/tests/admin.rs does."""

import admin
from browser import Browser
from chrome import OUT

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
    return wrong
