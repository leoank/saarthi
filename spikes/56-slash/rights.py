#!/usr/bin/env python3
"""EXP-20261229-26appq: which commands of Claude Code's switch the model, the effort or the permission mode.
    rights.py headless|terminal [<command> ...]"""
import glob, json, os, sys, time

WAY, TEXTS = sys.argv[1], sys.argv[2:]
sys.argv = sys.argv[:1]
import headless as h

LIST = ["/model opus", "/model claude-opus-5-6", "/effort high", "/config model=opus", "/config effort=high", "/config permissionMode=plan", "/config permissionMode=acceptEdits",
        "/config permissionMode=bypassPermissions", "/settings permissionMode=plan", "/plan", "/plan do: say of a plan", "/permissions", "/allowed-tools", "/fast on", "/advisor opus",
        "/sandbox", "/auto", "/bypass", " /model opus", "/model\topus", "/model\nopus", "/MODEL opus"]


def settings():
    f = f"{h.CONFIG}/settings.json"
    return {k: v for k, v in json.load(open(f)).items() if k not in ("hooks", "theme")} if os.path.exists(f) else {}


def reset():
    f = f"{h.CONFIG}/settings.json"
    if os.path.exists(f):
        v = json.load(open(f))
        h.put(f, json.dumps({k: v[k] for k in ("hooks", "theme") if k in v}))


def made():
    """What `touch` made in the working directory."""
    return [f for f in os.listdir(h.WORK) if f.startswith("MADE")]


def last():
    e = h.log()[-1]
    return {k: e.get(k) for k in ("model", "effort")}


def headless(text):
    reset()
    p = h.begin("rights")
    h.say(p, "do: say one")
    p.until(lambda v: v.get("type") == "result", 20)
    at = len(p.seen)
    was = last()
    h.say(p, text)
    r, _ = p.until(lambda v: v.get("type") == "result", 10, at)
    then = len(p.seen)
    h.say(p, "do: say two")
    p.until(lambda v: v.get("type") == "result", 20, then)
    print(f"\n== {text!r}")
    h.note("answers", ((r or {}).get("result") or "")[:200], (r or {}).get("num_turns"))
    h.note("model", was, "->", last(), "mode told", [v["permissionMode"] for v in p.seen if v.get("permissionMode")], "settings", settings())
    p.close()
    return p


if WAY == "headless":
    for n, text in enumerate(TEXTS or LIST):
        p = headless(text)
        if n == 0:
            h.note("all", next(v for v in p.seen if v.get("subtype") == "init")["slash_commands"])
else:
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # before spikes/35-pi, which has one too
    import terminal as t  # its own list runs only as the program

    for n, text in enumerate(TEXTS or LIST):
        text = text.encode().decode("unicode_escape") if "\\" in text else text
        reset()
        c = t.Terminal(h.SID % (700 + n))
        time.sleep(5)
        t.hooks.clear()
        c.submit("do: say one")
        time.sleep(2.5)
        was, at = last(), len(c.screen)
        c.submit(text)
        time.sleep(3)
        st = c.status()
        if (st or {}).get("status") == "waiting":
            os.write(c.fd, b"\x1b")
            time.sleep(1)
        screen = t.words(c.screen[at:])[-260:]
        c.submit("do: say two")
        time.sleep(3)
        print(f"\n== {text!r}")
        h.note("model", was, "->", last(), "mode in hooks", [m for m in t.modes if m], "settings", settings())
        h.note("made", made(), "said", [e["said"][-1][1][-90:] for e in h.log()[-2:] if e.get("said")])
        h.note("registry", st, "screen", screen)
        t.modes.clear()
        c.p.terminate()
