"""Asks Chrome where everything was drawn, and fails when it is not where the guides say. Each rule to half a pixel:

1. a text's cell, a word's ink, a seal, a sign, a rule or a box has its left edge, its middle or its right edge on a guide;
2. a baseline lies on the 4 px base, or the text is in the middle of its box;
3. a sign, a seal or an icon has its middle on the middle of a line's capitals, or half way between two lines of a row;
4. from one line or rule to the next the distance is a step of the scale;
5. what follows on the same line shares its baseline and stands a step of the scale away;
6. nothing crosses the outer guides or another text, a band is a whole number of leaves that meets its corners, an arch
   points at its sign, and a headline goes on where its word ends.

What it cannot see: whether the guides themselves are well chosen, and anything drawn without a `data-k`."""

from chrome import ask, page
from grid import MID, SCALE
from screens import every

E = 0.5
FIND = """
const all = [];
document.querySelectorAll('.scr').forEach(s => {
  const o = s.getBoundingClientRect(), things = [];
  s.querySelectorAll('[data-k]').forEach(e => {
    const k = e.dataset.k; let q;
    if (e.tagName == 'PRE') { const r = document.createRange(); r.selectNodeContents(e); q = r.getBoundingClientRect(); }
    else if (['deva', 'mark', 'icon'].includes(k)) q = e.querySelector('path').getBoundingClientRect();
    else q = e.getBoundingClientRect();
    const u = {...e.dataset, t: e.textContent.slice(0, 26), x0: q.left - o.left, x1: q.right - o.left, y0: q.top - o.top, y1: q.bottom - o.top};
    if (e.tagName == 'PRE') {
      const m = document.createElement('span'); m.style.cssText = 'display:inline-block;width:0;height:0'; e.appendChild(m);
      u.b = m.getBoundingClientRect().bottom - o.top; m.remove();
    } else delete u.b;
    if (k == 'sign') {
      const w = (e.querySelector('.spin') ? e : e.querySelector('g') || e.querySelector('path')).getBoundingClientRect();
      u.ix = (w.left + w.right) / 2 - o.left; u.iy = (w.top + w.bottom) / 2 - o.top;
    }
    things.push(u);
  });
  all.push({name: s.dataset.name, guides: s.dataset.guides, cols: s.dataset.cols, w: o.width, h: o.height, things});
});
return all;"""

ON_A_GUIDE = {"deva", "mark", "seal", "rule", "box", "wheel", "chart", "arch", "icon", "steps"}
IN_A_LINE = {"text", "tab", "inline", "in", "inr", "big"}
MAY_CROSS = {"bar", "arch", "lip", "sign", "band", "vband", "tile", "side", "edge", "lit", "turn"}


def near(a, b, e=E):
    return abs(a - b) <= e


def step(d, e=E):
    return any(near(d, z, e) for z in SCALE)


def on_base(b):
    return near(b / 4, round(b / 4), 0.075)


def middle(q):
    return (q["y0"] + q["y1"]) / 2


def centre(q):
    return (q["x0"] + q["x1"]) / 2


class Sheet:
    """One screen's things, and what is wrong with them."""

    def __init__(self, s):
        self.w, self.h, self.all = s["w"], s["h"], s["things"]
        self.guides = [float(v.split(":")[1]) for v in s["guides"].split(",")]
        self.cols = [float(c) for c in s["cols"].split(",") if c]
        self.boxes = self.of("box")
        self.tiles = self.of("tile")
        self.bad = []

    def of(self, *kinds):
        return [q for q in self.all if q["k"] in kinds]

    def on(self, x, e=E):
        return any(near(x, g, e) for g in self.guides)

    def say(self, rule, q, what):
        self.bad.append(f"  {rule}  {q['k']} {q['t']!r} {what}")

    def edges(self, q):
        k, x0, x1, cx, cy = q["k"], q["x0"], q["x1"], centre(q), middle(q)
        if k in ("text", "big"):  # a letter's cell carries a pixel of space, a big one two
            ok = {"l": self.on(x0 + (1 if k == "text" else 2.1), 0.6), "r": self.on(x1 - 1, 0.6), "c": self.on(cx)}
            ok[q["to"]] or self.say(1, q, f"at {x0 + 1:.1f}..{x1 - 1:.1f}")
        if k in ON_A_GUIDE:
            e = 1 if k == "icon" else E
            line = [z for z in self.all if z is not q and z["y0"] < cy < z["y1"]]
            beside = k in ("icon", "steps", "seal") and any(
                step(z["x0"] - x1, 1.6) or step(x0 - z["x1"], 1.6) for z in line if z["k"] in ("icon", "text", "inr", "steps", "seal")
            )
            boxed = k == "icon" and any(z in self.boxes and z["x0"] <= x0 and z["x1"] >= x1 for z in line)
            beside or boxed or any(self.on(x, e) for x in (x0, x1, cx)) or self.say(1, q, f"at {x0:.1f} {cx:.1f} {x1:.1f}")
        if k == "sign" and not self.on(q["ix"]) and not self.on(q["ix"] + 8, 0.6):
            self.say(1, q, f"middle at {q['ix']:.1f}")
        if k not in MAY_CROSS and (x0 < min(self.guides) - 1.6 or x1 > max(self.guides) + 1.6):
            self.say(6, q, f"crosses the margin: {x0:.1f}..{x1:.1f}")

    def baselines(self, q):
        k, x0, x1 = q["k"], q["x0"], q["x1"]
        if k in ("text", "tab"):
            boxed = any(z["x0"] <= x0 and z["x1"] >= x1 and near(middle(z), q["b"] - MID) for z in self.boxes)
            on_base(q["b"]) or boxed or self.say(2, q, f"baseline {q['b']:.2f}")
        if k in ("sign", "seal", "icon", "steps") and not q.get("free"):
            y = q.get("iy", middle(q))
            lines = sorted({round(z["b"] - MID, 1) for z in self.all if z["k"] in IN_A_LINE})
            half = any(near(y, (a + b) / 2) for a in lines for b in lines if 0 < b - a <= 24.5)
            half or any(near(y, v) for v in lines) or self.say(3, q, f"middle at {y:.1f}")
        if k in ("inline", "in"):
            y, x = q["b"] - MID, x0 + 1
            line = [z for z in self.all if z is not q and z["y0"] < y < z["y1"]]
            beside = any(step(x - z["x1"], 1.6) for z in line if z["k"] != "box" and (z["k"] != "bar" or z["x1"] - z["x0"] <= 12))
            inside = any(
                z["x0"] <= x0 and z["x1"] >= x1 and (step(x - z["x0"]) or near(centre(q), centre(z), 1)) for z in line if z in self.boxes
            )
            under = any(near(centre(q), centre(z), 1) for z in self.of("bar") if z["x1"] - z["x0"] < 120)
            beside or inside or under or self.on(x, 0.6) or self.on(centre(q)) or self.say(5, q, f"at {x:.1f} stands by nothing")
            on_base(q["b"]) or any(near(y, middle(z)) for z in self.boxes) or self.say(2, q, f"baseline {q['b']:.2f}")

    def ornament(self, q):
        k, x0, x1, y0, y1 = q["k"], q["x0"], q["x1"], q["y0"], q["y1"]
        if k in ("band", "vband"):
            up = k == "vband"
            a, b, lo, hi = (y0, y1, "y0", "y1") if up else (x0, x1, "x0", "x1")
            leaf = (b - a) / int(q["n"])
            9.4 <= leaf <= 11.6 or self.say(6, q, f"a leaf takes {leaf:.2f} px")
            ends = [z for z in self.tiles if (near(centre(z), centre(q)) if up else near(middle(z), middle(q)))]
            meets = any(near(abs(z[hi] - a), 2) for z in ends) and any(near(abs(z[lo] - b), 2) for z in ends)
            meets or (not ends and near(x0, self.w - x1)) or self.say(6, q, f"{a:.1f}..{b:.1f} does not meet its corners")
        if k == "rest":
            after = any(near(z["x1"], x0) and z["y0"] <= y0 + E for z in self.of("deva"))
            (after and self.on(x1)) or self.say(6, q, "does not go on from its word")
        if k == "turn":
            any(near(centre(q), centre(z)) and min(abs(y0 - z["y1"]), abs(z["y0"] - y1)) <= 1.2 for z in self.tiles) or self.say(
                6, q, "turns from no tile"
            )
        if k == "arch":
            any(near(z["iy"], middle(q)) for z in self.of("sign")) or self.say(6, q, "points at no sign")

    def lines(self, q):
        """Where a line, a rule or a box stands in the rhythm of its column."""
        k, long = q["k"], q["x1"] - q["x0"]
        if k in ("text", "inline", "tab", "in", "big") and on_base(q["b"]):
            return [q["b"]]
        if k in ("rule", "rest") and long > 40 and q["y1"] - q["y0"] <= 1.5:
            return [q["y0"]]
        if k == "band":
            return [middle(q)]
        if k == "box":
            return [q["y0"], q["y1"]]
        if k == "bar" and long >= self.w - 1:
            return [y for y in (q["y0"], q["y1"]) if 0 < y < self.h]
        return []

    def rhythm(self):
        ends = [0, *self.cols, 1e9]
        for left, right in zip(ends, ends[1:]):
            mine = [q for q in self.all if left <= q["x0"] < right or q["x1"] - q["x0"] >= 0.9 * self.w]
            ys = sorted({round(y) for q in mine for y in self.lines(q)})
            for a, b in zip(ys, ys[1:]):
                if 1 < b - a <= 80 and not step(b - a):
                    self.bad.append(f"  4  from {a} to {b} is {b - a}")

    def apart(self):
        texts = self.of("text", "tab", "inline")
        for i, a in enumerate(texts):
            for b in texts[i + 1 :]:
                if abs(a["b"] - b["b"]) < 10 and min(a["x1"], b["x1"]) - max(a["x0"], b["x0"]) > -6:
                    self.bad.append(f"  6  {a['t']!r} touches {b['t']!r}")

    def check(self):
        for q in self.all:
            self.edges(q)
            self.baselines(q)
            self.ornament(q)
        self.rhythm()
        self.apart()
        return self.bad


def check(sources):
    wrong = 0
    for s in ask(page("".join(sources)), FIND):
        bad = Sheet(s).check()
        wrong += len(bad)
        print(
            "FAIL" if bad else "ok  ",
            f"{s['name']}: {len(s['things'])} things on {s['guides'].count(',') + 1} guides",
            *bad[:14],
            sep="\n" if bad else " ",
        )
    return wrong


def run():
    return check(source for _, source in every())
