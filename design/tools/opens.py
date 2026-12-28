"""What a row of the hub's tables moves when it opens, asks and closes: measured on the page itself, with real scrollbars.

Nothing moves sideways, at three widths, on a page that ends just before it would scroll and on one that scrolls. The row and
what is above it stay where they are; what is below goes one way, a step at a time, and there is no jump at the end. An
opened row begins on the edge of its name, on a phone on the page's, its acts on one line, and numbers that come later find their place kept. What it cannot see: whether it feels right. How evenly the
steps come depends on how busy the machine is, so that is said and fails nothing."""

import admin
from browser import Browser
from chrome import OUT

TABLES = ("people", "clients", "nodes", "claude", "settings")
WIDTHS = (1440, 1024, 412)
NEAR = 0.75  # half a pixel, and what a fraction of one is rounded by

HELP = """
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const rows = () => [...document.querySelectorAll('main section:not([hidden]) table.opens tr:not(.rest)')].filter((r) => r.checkVisibility());
const cells = () => rows().map((r) => [...r.cells].filter((c) => c.checkVisibility()).flatMap((c) => { const q = c.getBoundingClientRect(); return [q.left, q.right]; }));
const tops = () => rows().map((r) => r.getBoundingClientRect().top);
const apart = (a, b) => Math.max(0, ...a.flatMap((r, i) => (Array.isArray(r) ? r.map((x, j) => Math.abs(x - b[i][j])) : [Math.abs(r - b[i])])));
const more = () => rows().map((r) => r.querySelector('.more')).filter(Boolean);
// Every frame while `f` has its effect: the tops of the rows, and when it was.
const trace = async (f, ms = 420) => {
  const seen = [];
  let on = true;
  f();
  const look = () => { if (!on) return; seen.push([performance.now(), tops(), rows().length ? cells() : []]); requestAnimationFrame(look); };
  requestAnimationFrame(look);
  await wait(ms);
  on = false;
  return seen;
};
"""

ONE = """
const said = [], x0 = cells(), y0 = tops(), width = document.documentElement.clientWidth;
const at = Math.min(1, more().length - 1), row = at + 1;   // the head is a row too
const watch = (seen, what, still, dir) => {
  const side = Math.max(...seen.map((s) => apart(s[2], x0)));
  if (side > NEAR) said.push(`${what}: ${side.toFixed(1)} px sideways`);
  const above = Math.max(...seen.map((s) => apart(s[1].slice(0, row + 1), still.slice(0, row + 1))));
  if (above > NEAR) said.push(`${what}: the row or one above it moves by ${above.toFixed(1)} px`);
  const below = seen.map((s) => s[1][row + 1]).filter((y) => y !== undefined);
  const gap = seen.slice(1).map((s, i) => s[0] - seen[i][0]);
  for (let i = 1; i < below.length; i++) if ((below[i] - below[i - 1]) * dir < -NEAR) { said.push(`${what}: what is below turns back`); break; }
  const steps = below.slice(1).map((y, i) => Math.abs(y - below[i])), end = steps.findLastIndex((s) => s > 0.05);
  const all = Math.abs(below.at(-1) - below[0]);
  if (below.length && all > 20 && steps[end] > all / 4 && gap[end] < 25)   // after a late frame a step is larger, and no jump
     said.push(`${what}: the last step is ${steps[end].toFixed(1)} px of ${all.toFixed(0)}`);
  gaps.push(...gap);
};
const gaps = [];
watch(await trace(() => more()[at].click()), 'opening', y0, 1);
const under = more()[at].closest('tr').nextElementSibling, name = more()[at].closest('tr').querySelector('.name') || more()[at].closest('tr').cells[0];
const range = document.createRange(); range.selectNodeContents(name);
// On a phone it begins on the page's edge, under the badge.
const edge = matchMedia('(max-width: 759px)').matches ? more()[at].closest('tr').getBoundingClientRect().left : range.getBoundingClientRect().left;
const acts = [...under.querySelectorAll('.actions > *')].filter((e) => e.checkVisibility()).map((e) => e.getBoundingClientRect());
const facts = under.querySelector('dl');
if (acts.length && Math.abs(acts[0].left - edge) > NEAR) said.push(`what can be done begins ${(acts[0].left - edge).toFixed(1)} px off its edge`);
if (facts && Math.abs(facts.getBoundingClientRect().left - edge) > NEAR) said.push("the facts begin off its edge");
for (let i = 1; i < acts.length; i++) {
  const line = acts[i].top + acts[i].height / 2 - acts[i - 1].top - acts[i - 1].height / 2;
  if (Math.abs(line) > 1) said.push('what can be done is not on one line');
  else if (acts[i].left - acts[i - 1].right > 40) said.push(`${(acts[i].left - acts[i - 1].right).toFixed(0)} px between two acts`);
}
const end = under.querySelector('.actions > .end:enabled');
if (end) {
  watch(await trace(() => end.click()), 'asking', tops(), 1);
  const answers = [...under.querySelectorAll('.asks > *')].map((e) => e.getBoundingClientRect());
  if (Math.abs(answers[0].left - edge) > NEAR || Math.abs(answers[1].left - edge) > NEAR) said.push("the question or its answers begin off its edge");
  if (Math.abs(answers[2].top - answers[1].top) > 1) said.push('the answers are not on one line');
  watch(await trace(() => under.querySelector('.asks .btn').click()), 'not after all', tops(), -1);
}
watch(await trace(() => more()[at].click()), 'closing', tops(), -1);
if (apart(tops(), y0) > NEAR) said.push('closed, it is not as it was');
if (document.documentElement.clientWidth !== width) said.push('the scrollbar takes room when it comes');
return [said, gaps];
"""

# A row is pressed while one above it closes; it is turned round halfway; the last one closes at the end of the page.
TOGETHER = """
const said = [], m = more();
m[0].click(); await wait(300);
scrollTo(0, 520); await wait(50); // as far as what closes is high: at the very top there is nothing to scroll
m[0].click(); await wait(60);
let row = m[1].closest('tr'), top = row.getBoundingClientRect().top, seen = [];
let s = await trace(() => m[1].click()); seen = s.map((f) => f[1][2]);
const off = Math.max(...seen.map((y) => Math.abs(y - top)));
if (off > 1) said.push(`pressed while another closes above it, it moves by ${off.toFixed(1)} px`);
m[1].click(); await wait(300);
m[1].click(); await wait(90);
const fold = row.nextElementSibling.querySelector('.fold'), half = fold.getBoundingClientRect().height;
m[1].click();
await new Promise(requestAnimationFrame);
const next = fold.getBoundingClientRect().height;
if (next > half + 1 || half - next > half * 0.6) said.push(`turned round at ${half.toFixed(0)} px it goes on from ${next.toFixed(0)}`);
await wait(300);
if (!row.nextElementSibling.hidden) said.push('turned round, it did not close');
const last = m.at(-1); last.click(); await wait(300); scrollTo(0, 1e6); await wait(50);
row = last.closest('tr'); top = row.getBoundingClientRect().top;
s = await trace(() => last.click());
const by = Math.max(...s.map((f) => Math.abs(f[1].at(-1) - top)));
if (by > 1) said.push(`closed at the end of the page, it moves by ${by.toFixed(1)} px`);
scrollTo(0, 0); await wait(100);
if (document.querySelector('main').style.minHeight) said.push('the room it kept stays when one scrolls up');
return said;
"""
# What the hub is slow to count comes into the place that was kept for it, a row being open.
LATE = """
more()[0].click(); await wait(350);
const y = tops(), x = cells(), what = () => document.querySelector('main section:not([hidden]) tr.rest:not([hidden])').innerText;
const before = what(), seen = await trace(() => {}, 1100), said = [];
if (what() === before) said.push('nothing came');
const by = Math.max(...seen.map((s) => apart(s[1], y))), side = Math.max(...seen.map((s) => apart(s[2], x)));
if (by > NEAR || side > NEAR) said.push(`numbers that come later move the page by ${Math.max(by, side).toFixed(1)} px`);
return said;
"""
CALM = """
const y = tops(), at = more()[0];
at.click();
const under = at.closest('tr').nextElementSibling, open = under.getBoundingClientRect().height, moves = document.getAnimations().filter((a) => a.effect.target.matches('.fold')).length;
at.click();
return moves || !open || !under.hidden || apart(tops(), y) > NEAR ? ['it moves for somebody who asked for less motion'] : [];
"""


def run(page=None):
    if page is None:
        admin.run()
    url = f"file://{page or OUT / 'admin.html'}#/"
    wrong, gaps = 0, []
    script = f"const NEAR = {NEAR};{HELP}"
    with Browser(bars=True) as b:

        def ask(view, width, height, js, how=""):
            b.view(width, height, 1)
            b.open(url.replace("#", how + "#") + view)
            b.ask("await new Promise((r) => setTimeout(r, 60))")
            return b.ask(script + js)

        def say(what, said):
            nonlocal wrong
            wrong += bool(said)
            print(f"{'FAIL' if said else 'ok  '} opens {what}", *said[:5], sep="; " if said else "")

        for view in TABLES:
            for width in WIDTHS:
                b.view(width, 3000, 1)
                b.open(url + view)
                tall = b.ask("const s = document.querySelector('main section:not([hidden])'); return Math.ceil(s.getBoundingClientRect().bottom + parseFloat(getComputedStyle(s.parentElement).paddingBottom))")
                for height, what in ((tall + 2, "just fits"), (500, "scrolls")):
                    said, more = ask(view, width, height, ONE)
                    gaps += more
                    say(f"{view} {width}, {what}", said)
        for view in TABLES[:4]:
            for width in WIDTHS:
                say(f"{view} {width}, numbers that come later", ask(view, width, 900, LATE, "?late"))
        say("clients 1440, two at once and turned round", ask("clients", 1440, 560, TOGETHER))
        b.call("Emulation.setEmulatedMedia", features=[{"name": "prefers-reduced-motion", "value": "reduce"}])
        b.open(url + "clients")
        say("clients, less motion", b.ask(script + CALM))
    gaps.sort()
    late = sum(g > 25 for g in gaps)
    print(f"     {len(gaps)} frames, the middle one after {gaps[len(gaps) // 2]:.1f} ms, one in a hundred after {gaps[-len(gaps) // 100]:.1f}, {late} late")
    return wrong
