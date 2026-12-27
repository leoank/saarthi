"""One surface, one set of guides. Everything is placed by a guide and a baseline and never by a loose number.
Text is IBM Plex Mono 14 in cells of 8.4; a baseline lies on the 4 px base. What stands in a line of text (a sign, a seal, an icon) has its centre
on the middle of that line's capitals, 5 px over the baseline. Ink meets a guide: text is set 1 px outside it, for the space a letter carries."""

import html

import art
import seals
import shapes

CW = 8.4
esc = html.escape
W = 412
# the phone: its margin, the signs' centre line, the text's edge, the middle, the right edge
FRAMED = dict(M=20, C=40, T=72, X=206, R=392)
SCALE = (4, 8, 12, 16, 20, 24, 28, 32, 40, 44, 48, 56, 60, 64, 72, 80)
MID = 5  # from a baseline up to the middle of its capitals


class S:
    def __init__(s, p, h, w=W, guides=None, hi=True, name="", cols=()):
        s.cols = cols
        s.p, s.h, s.w, s.hi, s.name = p, h, w, hi, name
        s.g = guides or FRAMED
        s.o = []
        s.u = []
        s.y = 0

    def c(s, k):
        return s.p.get(k, k)

    def text(s, x, b, *sp, to="l", size=14, lh=None, fam="mono", cls="", k="text"):
        """`x` a guide, `b` the baseline. to: l, r or c, which edge or middle lies on the guide."""
        n = 0
        o = ""
        for z in sp:
            if z is None:
                continue
            tx, c, *r = (z, "text") if isinstance(z, str) else z
            n += len(tx)
            o += f'<span style="color:{s.c(c)}' + (";font-weight:600" if "b" in r else "") + f'">{esc(tx)}</span>'
        L = lh or 20
        a, e = round(1.025 * size), round(0.275 * size)
        L += (L - a - e) % 2
        top = b - ((L - a - e) / 2 + a)
        off = round(size / 14, 2)
        pos = (
            f"left:{x - off:g}px"
            if to == "l"
            else f"right:{s.w - x - off:g}px"
            if to == "r"
            else f"left:{x:g}px;transform:translateX(-50%)"
        )
        fs = "" if size == 14 else f"font-size:{size}px;"
        ff = "" if fam == "mono" else "font-family:'Plex Sans';"
        s.o.append(
            f'<pre class="{cls}" data-k="{k}" data-to="{to}" data-b="{b:g}" style="{pos};top:{top:.2f}px;{fs}{ff}line-height:{L}px">{o}</pre>'
        )

    def add(s, x, under=False):
        (s.u if under else s.o).append(x)

    def rect(s, x, y, w, h, c, under=False, k="rule"):
        s.add(f'<i data-k="{k}" style="left:{x:g}px;top:{y:g}px;width:{w:g}px;height:{h:g}px;background:{s.c(c)}"></i>', under)

    def box(s, x, y, w, h, c, fill=None, under=False, k="box"):
        s.add(
            art.svg(
                w,
                h,
                f'<rect x=".5" y=".5" width="{w - 1:g}" height="{h - 1:g}" fill="{s.c(fill) if fill else "none"}" stroke="{s.c(c)}"/>',
                x,
                y,
                k=k,
            ),
            under,
        )

    def deva(s, word, x, b, size, c, wdth=92, wght=600, to="l", label=None):
        """A Hindi word: its feet on the baseline, its ink on the guide. Returns (its headline's top, thickness, left and right ink)."""
        g, a, top, th, l, r = art.deva(word, wght, wdth)
        w = (r - l) * size
        x0 = x if to == "l" else x - w
        y = b + top * size
        d = shapes.geom_d(g.simplify(0.0008), size, -l * size, -top * size)
        s.add(
            art.svg(w, -top * size, f'<path fill-rule="evenodd" d="{d}" fill="{s.c(c)}"/>', x0, y, label=label or word, k="deva").replace(
                "<svg", '<svg data-b="%g"' % b, 1
            )
        )
        return y, th * size, x0, x0 + w

    def sign(s, kind, b, x=None, size=16):
        x = s.g["C"] if x is None else x
        s.add(art.svg(24, 24, art.mark(kind, 12, 12, s.p, s=size), x - 12, b - MID - 12, k="sign"))

    def seal(s, name, size, x, cy, to="l", off=False, free=False):
        s.add(
            seals.seal(name, size, s.p, x - (size if to == "r" else size / 2 if to == "c" else 0), cy - size / 2, off=off).replace(
                "<svg ", '<svg data-k="seal" ' + ('data-free="1" ' if free else ""), 1
            )
        )

    def icon(s, name, x, b, c="text-dim", to="c", size=16, free=False):
        """Drawn in a box of 16 whose middle is the sign's middle."""
        d, l, r = ICON[name]
        x0 = x - (size / 2 if to == "c" else r * size / 16 if to == "r" else l * size / 16)
        s.add(
            art.svg(
                size,
                size,
                f'<path d="{d}" fill="none" stroke="{s.c(c)}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>',
                x0,
                b - MID - size / 2,
                vb="0 0 16 16",
                k="icon",
            ).replace("<svg", '<svg data-free="1"' if free else "<svg", 1)
        )

    def effort(s, level, x, b, to="r", on="text-soft", off="rule-strong"):
        """Five steps, 22 wide; so many are lit."""
        o = "".join(
            f'<path d="M{1 + i * 4.8:.1f} 14V{12 - i * 2.2:.1f}" stroke="{s.c(on if i <= level else off)}" stroke-width="2.4"/>'
            for i in range(5)
        )
        s.add(art.svg(22, 16, o, x - (22 if to == "r" else 11 if to == "c" else 0), b - MID - 8, k="steps"))

    def html(s):
        return f'<div class="scr" data-name="{s.name}" data-cols="{",".join(map(str, s.cols))}" data-guides="{",".join(f"{k}:{v}" for k, v in s.g.items())}" style="width:{s.w}px;height:{s.h}px;background:{s.p["ground"]};color:{s.p["text"]}">{"".join(s.u)}{"".join(s.o)}</div>'


CH = lambda x, w=4.5, h=4.5: f"M{x} {8 - h}L{x + w} 8L{x} {8 + h}"
# one weight (1.6), one box (16), and the prompt's own chevron for how freely an agent goes: name -> (path, left ink, right ink)
ICON = dict(
    machine=("M2 3.5H14V12.5H2ZM4.8 6.2L6.8 8L4.8 9.8", 1.2, 14.8),
    prompt=(CH(5.5, 5, 5), 4.9, 11.3),
    down=("M3 6L8 11L13 6", 2.4, 13.6),
    up=("M3 10L8 5L13 10", 2.4, 13.6),
    back=("M7 3L2 8L7 13M2 8H14", 1, 14.8),
    to=("M9 3L14 8L9 13M2 8H14", 1.2, 15),
    plus=("M8 2V14M2 8H14", 1.2, 14.8),
    close=("M3 3L13 13M13 3L3 13", 2.4, 13.6),
    next=(CH(6), 5.4, 11.3),
    enter=("M13 3V9H3M6.5 5.5L3 9L6.5 12.5", 2.2, 13.8),
    find=("M7 2.5A4.5 4.5 0 1 0 7 11.5A4.5 4.5 0 1 0 7 2.5M10.4 10.4L14 14", 1.7, 14.6),
    mic=("M8 2A2.2 2.2 0 0 1 10.2 4.2V7.4A2.2 2.2 0 0 1 5.8 7.4V4.2A2.2 2.2 0 0 1 8 2M3.4 7.4A4.6 4.6 0 0 0 12.6 7.4M8 12V14.4", 2.6, 13.4),
    photo=("M2.5 3.5H13.5V12.5H2.5ZM2.5 11L6 7.4L8.6 10L10.4 8.4L13.5 11.4", 1.7, 14.3),
    stop=("M4 4H12V12H4Z", 3.2, 12.8),
    queue=("M3 4H13M3 8H13M3 12H9", 2.2, 13.8),
    plan=(CH(2.5) + "M10.2 8H10.3M13.4 8H13.5", 1.9, 14.3),
    ask=(CH(3) + "M11.5 3V13", 2.4, 12.3),
    edits=(CH(2.8) + CH(8.3), 2.2, 13.4),
    auto=(CH(1.8) + "M11.3 4.8L14.5 8L11.3 11.2L8.1 8Z", 1.2, 15.3),
    bypass=(CH(1.2, 4, 4) + CH(5.9, 4, 4) + CH(10.6, 4, 4), 0.6, 15.2),
    # the mode is the machine's to say, or not said yet
    unsaid=(CH(2.2) + "M12 6A2 2 0 1 0 12 10A2 2 0 1 0 12 6", 1.6, 14.8),
    sift=("M2.4 4H13.6M4.8 8H11.2M7 12H9", 1.6, 14.4),
    model=("M8 1.9L14.1 8L8 14.1L1.9 8ZM8 5.6L10.4 8L8 10.4L5.6 8Z", 0.9, 15.1),
    account=("M8 2.2A5.8 5.8 0 1 0 8 13.8A5.8 5.8 0 1 0 8 2.2M6.2 6.2H9.8V9.8H6.2Z", 1.4, 14.6),
    # a part cut out of the coin
    quota=("M7 4A5 5 0 1 0 12 9H7ZM9.4 1.6A5 5 0 0 1 14.4 6.6H9.4Z", 1.2, 15.2),
    # which doors are open to a session: what it runs as
    key=("M5 8.1A2.9 2.9 0 1 0 5 13.9A2.9 2.9 0 1 0 5 8.1M7.1 8.9L13.6 2.4M11.6 4.4L13.6 6.4M9.2 6.8L10.8 8.4", 1.3, 14.4),
    fork=("M4.5 14V2M4.5 10.5C4.5 6.5 11.5 8.5 11.5 2.4M8.9 4.6L11.5 2L14.1 4.6", 3.7, 14.7),
    copy=("M5.5 5.5H13.5V13.5H5.5ZM10.5 5.5V2.5H2.5V10.5H5.5", 1.7, 14.3),
    awake=("M8 5A3 3 0 1 0 8 11A3 3 0 1 0 8 5M8 1V2.6M8 13.4V15M1 8H2.6M13.4 8H15", 0.2, 15.8),
    project=("M4 14.2V2.4H13L10.4 5.6L13 8.8H4", 3.2, 13.8),
    folder=("M2 4H6.6L8.2 5.8H14V12.6H2Z", 1.2, 14.8),
    end=("M3 3.6L8 8.6L13 3.6M3 12.8H13", 2.2, 13.8),
    # what a step did, by the core's kinds of tools; `find` is the search's too
    shell=("M2.4 3.8L6.4 7.8L2.4 11.8M8.4 12.4H13.6", 1.6, 14.4),
    read=("M8 4.4C6.4 3.2 4.2 2.9 1.9 3.2V12.2C4.2 11.9 6.4 12.2 8 13.4C9.6 12.2 11.8 11.9 14.1 12.2V3.2C11.8 2.9 9.6 3.2 8 4.4V13.2", 1.1, 14.9),
    edit=("M2.6 13.4L3.5 9.7L10.8 2.4L13.6 5.2L6.3 12.5ZM8.8 4.4L11.6 7.2", 1.8, 14.4),
    write=("M3.2 2H10L12.8 4.8V14H3.2ZM8 6V11M5.5 8.5H10.5", 2.4, 13.6),
    web=("M8 2A6 6 0 1 0 8 14A6 6 0 1 0 8 2M2 8H14M8 2C4.9 5 4.9 11 8 14C11.1 11 11.1 5 8 2", 1.2, 14.8),
    agent=("M8 2.2A2.7 2.7 0 1 0 8 7.6A2.7 2.7 0 1 0 8 2.2M2.6 13.8C2.9 11.2 5 9.9 8 9.9C11 9.9 13.1 11.2 13.4 13.8", 1.8, 14.2),
    todo=("M2 4.4L3.5 5.9L6 3M8.8 4.5H14M2 11L3.5 12.5L6 9.6M8.8 11.1H14", 1.2, 14.8),
    question=("M4.9 5.3C4.9 3.3 6.2 2.3 8 2.3C9.9 2.3 11.2 3.4 11.2 5.1C11.2 7.4 8 7.4 8 9.9M8 13.4V13.5", 4.1, 12),
    tool=("M8 1.9L13.4 5V11L8 14.1L2.6 11V5ZM2.6 5L8 8.1L13.4 5M8 8.1V14.1", 1.8, 14.2),
)
MODES = (
    ("plan", "plan", "reads and plans, changes nothing"),
    ("ask", "ask", "asks before each change"),
    ("edits", "accept edits", "edits go ahead, the rest asks"),
    ("auto", "auto", "Claude decides what is safe"),
    ("bypass", "bypass", "every tool runs without asking"),
)
LEVELS = ("low", "medium", "high", "xhigh", "max")
CSS = """.scr{position:relative;overflow:hidden;font:14px/20px 'Plex Mono',monospace;flex-shrink:0;-webkit-font-smoothing:antialiased}
.scr pre{position:absolute;margin:0;font-family:inherit;white-space:pre}.scr i{position:absolute;display:block}
@keyframes turn{to{transform:rotate(360deg)}}.spin{animation:turn 8s linear infinite;transform-origin:0 0}
@media (prefers-reduced-motion:reduce){.spin{animation:none}}"""
