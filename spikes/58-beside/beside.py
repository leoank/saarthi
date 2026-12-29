#!/usr/bin/env python3
"""EXP-20261229-7p3mmd (a), (b), (d), (e): a second Claude Code that is asked for its commands, with one set of flags after another."""
from world import *

OFF = json.dumps({"disableAllHooks": True})
QUIET = ["--no-session-persistence", "--strict-mcp-config", "--settings", OFF]
NO_TRAFFIC = {"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}

print("=== with one flag after another, each left alone for 3 s more")
w = World("flags")
plain = second(w, lingers=3)
shown("nothing, the first time", plain)
note("the names", sorted(plain["commands"]))
plain = second(w, lingers=3)
shown("nothing", plain)
shown("nothing, its input closed", second(w, lingers=3, ends="close"), plain)
for what, flags, env in [
    ("--no-session-persistence", ["--no-session-persistence"], {}),
    ("--settings hooks off", ["--settings", OFF], {}),
    ("--strict-mcp-config", ["--strict-mcp-config"], {}),
    ("--bare", ["--bare"], {}),
    ("--restricted", ["--restricted"], {}),
    ("--safe-mode", ["--safe-mode"], {}),
    ("no traffic", [], NO_TRAFFIC),
    ("all three", QUIET, {}),
    ("all three, no traffic", QUIET, NO_TRAFFIC),
    ("all three, no traffic, no token of its own", QUIET, {**NO_TRAFFIC, "CLAUDE_CODE_OAUTH_TOKEN": None}),
]:
    shown(what, second(w, *flags, env=env, lingers=3), plain)
for ends in ("kill", "term", "close"):
    shown(f"all three, no traffic, ended at once by {ends}", second(w, *QUIET, env=NO_TRAFFIC, ends=ends), plain)

print("\n=== a login that has run out")
w = World("login", help=False)
login = {"claudeAiOauth": {"accessToken": "sk-ant-oat01-none", "refreshToken": "sk-ant-ort01-none", "expiresAt": 1000, "scopes": ["user:inference", "user:profile"], "subscriptionType": "max"}}
for what, env in [("its own login", {"CLAUDE_CODE_OAUTH_TOKEN": None}), ("its own login, no traffic", {"CLAUDE_CODE_OAUTH_TOKEN": None, **NO_TRAFFIC}), ("a token that is none", NO_TRAFFIC)]:
    put(f"{w.config}/.credentials.json", login)
    r = second(w, *QUIET, env=env, lingers=3)
    shown(what, r, plain)
    note("the account it said", r["account"], "the login as it was" if json.load(open(f"{w.config}/.credentials.json")) == login else "THE LOGIN IS CHANGED")

print("\n=== a folder that nobody trusts")
w = World("untrusted", trusted=False)
shown("nothing", second(w, lingers=3), plain)
shown("all three, no traffic", second(w, *QUIET, env=NO_TRAFFIC, lingers=3), plain)

print("\n=== arguments of the first")
w = World("args")
plain = second(w, *QUIET, env=NO_TRAFFIC)
for what, flags in [("--add-dir", ["--add-dir", w.side]), ("--plugin-dir", ["--plugin-dir", w.plug]),
                    ("two --settings, ours last", ["--settings", json.dumps({"skillOverrides": {"mine0": "off"}, "hooks": hooks("given")})]),
                    ("--disable-slash-commands", ["--disable-slash-commands"]), ("--setting-sources user", ["--setting-sources", "user"])]:
    shown(what, second(w, *flags, *QUIET, env=NO_TRAFFIC, lingers=2), plain)
shown("two --settings, ours first", second(w, *QUIET, "--settings", json.dumps({"skillOverrides": {"mine0": "off"}, "hooks": hooks("given")}), env=NO_TRAFFIC, lingers=2), plain)

print("\n=== how long")
for skills in (2, 100):
    w = World(f"time{skills}", skills=skills)
    took = [second(w, *QUIET, env=NO_TRAFFIC) for _ in range(12)]
    note(f"{skills} skills", "first", took[0]["took"], "then", sorted(r["took"] for r in took[1:]), "MB", sorted({r["MB"] for r in took}), "load", sorted({r["load"] for r in took}), f"{len(took[0]['commands'])} commands")


def folders(w):
    """The other way: the front matter of every file is read by us."""
    t, out = time.time(), []
    for top in (w.config, f"{w.work}/.claude"):
        for d, _, fs in os.walk(top):
            for f in fs:
                if f.endswith(".md") and ("/commands" in d or "/skills" in d):
                    head = open(os.path.join(d, f)).read(4096).split("---")
                    out.append((f if "/commands" in d else os.path.basename(d), head[1] if len(head) > 2 else ""))
    return round((time.time() - t) * 1000, 1), sorted(n for n, _ in out)


ms, found = folders(w)
note("read from the folders by us", f"{ms} ms", f"{len(found)} files", found[:4], found[-4:])
