"""Every screen that the checks look at, and the gallery shows."""

import re

import hub
import phone
import theme
from phone import STATES

PHONE = (
    phone.inbox,
    phone.rest,
    phone.session,
    phone.five,
    phone.empty,
    phone.machines,
    phone.machine,
    phone.about,
    phone.new_sheet,
    phone.model,
    phone.modes,
)
HUB = (hub.overview, hub.machines_page)


def flat(screen):
    """A sheet is a pair: the page it lies on, and itself."""
    return screen[1] if isinstance(screen, tuple) else screen


def size(source):
    return tuple(int(float(re.search(rf"{k}:([\d.]+)px", source)[1])) for k in ("width", "height"))


def every(themes=("dusk", "day")):
    """(name, HTML). Every page in the themes asked for, and what is drawn in dusk alone; the inbox and the hub in all four."""
    for name in themes:
        p = theme.load(name)
        for make in (*PHONE, *HUB):
            s = flat(make(p))
            yield f"{s.name}, {name}", s.html()
    for name in set(theme.THEMES) - set(themes):
        p = theme.load(name)
        for make in (phone.inbox, hub.overview):
            s = make(p)
            yield f"{s.name}, {name}", s.html()
    p = theme.DUSK
    yield "about a session, asking", phone.about(p, asking=True).html()
    for state in STATES:
        s = phone.foot(p, state)
        yield s.name, s.html()
    yield "inbox in Latin only", phone.inbox(p, hi=False, name="inbox in Latin only").html()
    yield "icons", phone.icon_sheet(p).html()
