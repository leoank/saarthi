"""The four states as they are, in grey, and as a person without green or without red sees them. A picture to look at, not
a check that fails: a state has to be told by its form alone. What it cannot see: a real person's eyes; the two colour views
are Machado's matrices for a full loss."""

from chrome import OUT, page, shot
from content import SESS
from grid import S
from parts import row

FAILED = ("fail", "Rename the config key", "run", "quill", "config", "kestrel", "31 min", "personal", "")
WITHOUT = {
    "green": ".367 .861 -.228 0 0 .280 .673 .047 0 0 -.012 .043 .969 0 0 0 0 0 1 0",
    "red": ".152 1.053 -.205 0 0 .115 .786 .099 0 0 -.004 -.048 1.052 0 0 0 0 0 1 0",
}
FILTERS = (
    '<svg width="0" height="0" style="position:absolute">'
    + "".join(
        f'<filter id="without-{n}"><feColorMatrix color-interpolation-filters="linearRGB" values="{v}"/></filter>'
        for n, v in WITHOUT.items()
    )
    + "</svg>"
)
VIEWS = (
    ("As they are", "none"),
    ("In grey", "grayscale(1)"),
    ("Without green", "url(#without-green)"),
    ("Without red", "url(#without-red)"),
)


def states(p, view="none"):
    s, b = S(p, 324, name="states"), 36
    for x in (SESS[0], SESS[2], SESS[4], FAILED):
        b = row(s, b, x) + 28
    return f'<div style="filter:{view}">{s.html()}</div>'


def run(p):
    body = FILTERS + '<div style="display:flex">' + "".join(states(p, v) for _, v in VIEWS) + "</div>"
    print(shot(page(body), OUT / "states.png", 412 * len(VIEWS), 324))
    return 0
