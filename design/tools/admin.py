"""The hub's admin page itself, not a drawing of it: its HTML, scripts and styles in one file that opens from a disk, with
invented answers where the hub would give its own. To look at it, and for `page` to measure it, without a hub.

`#/people` and the others open a page of it, `?out` the page of somebody signed out. What it cannot show: what the hub's
content policy lets through, and passkeys. crates/hub/tests/admin.rs and a hub of your own do."""

import json
import re
import time
from pathlib import Path

import theme
import web
from charts import series
from chrome import OUT

ADMIN = web.ROOT / "crates/hub/src/admin"
HOUR = 3_600_000
# What the clients are said to be; of ines-tui nobody has said it.
DEVICES = {"phone": "phone", "desk": "terminal", "tomas-phone": "phone", "review-bot": "app"}


def answers():
    now = int(time.time() * 1000)
    ago = lambda **k: now - int(1000 * (k.get("m", 0) * 60 + k.get("h", 0) * 3600 + k.get("d", 0) * 86400))
    calls = {n: (who, c) for n, who, c in json.loads((Path(__file__).parent / "admin.json").read_text())["clients"]}
    quiet = [int(v > 60) for v in series("node", "calls", 40, 168)]

    def client(name, last, call, address, open_, launched):
        who, c = calls[name]
        return dict(name=name, person=who, last_ms=last, last_call=call, address=address, open=open_, launched=launched, calls=c)

    def node(name, last, up, version, address, load, app="", person="maya"):
        parts = {k: series(name, k, v, 120, r) for (k, r), v in zip((("cpu", 8), ("mem", 2.2), ("disk", 0.25)), load)}
        return dict(
            name=name, person=person, last_ms=last, last_call="Link", address=address, open=int(up), launched=len(name) * 7,
            calls=quiet, connected=up, version=version, app=app, load=parts,
        )  # fmt: skip

    token = lambda i, kind, name, person, made, app="", revoked=None, file=False: dict(
        id=str(i), kind=kind, name=name, person=person, app=app, device=DEVICES.get(name, ""), created_ms=made, created_by='Saarthi::Person::"maya"',
        revoked_ms=revoked, revoked_by='Saarthi::Person::"maya"' if revoked else None, bootstrap=file,
    )  # fmt: skip
    refusal = lambda i, at, who, action, on, why: dict(id=i, time_ms=at, principal=who, action=action, resource=on, reason=why)
    nobody = "no policy permits it"
    nodes = [
        node("heron", ago(m=2), True, "0.29.0", "heron, on the tailnet", (41, 33, 92)),
        node("kestrel", ago(d=2), True, "0.29.0", "kestrel, on the tailnet", (78, 54, 38)),
        node("laptop", ago(h=5), True, "0.29.0", "100.64.0.7", (23, 61, 74)),
        node("reports", ago(h=1), True, "0.28.10", "ci-3, on the tailnet", (6, 21, 12), app="review-bot", person="ines"),
        node("wren", ago(d=3), False, "0.28.9", "wren, on the tailnet", (0, 0, 0)),
    ]
    for n in nodes:
        if not n["connected"]:
            n["load"] = dict(cpu=[], mem=[], disk=[])
    clients = [
        client("phone", ago(m=1), "Watch", "pixel, on the tailnet", 3, 41),
        client("desk", ago(m=0), "StreamSession", "100.64.0.2", 2, 112),
        client("tomas-phone", ago(m=9), "Watch", "tomas-phone, on the tailnet", 1, 9),
        client("review-bot", ago(h=1), "AwaitTurn", "ci-3, on the tailnet", 1, 230),
        client("ines-tui", ago(d=1), "ListSessions", "100.64.0.31", 0, 4),
    ]
    policy = """// Nobody but maya starts a session on the machine that builds releases.
@id("no-spawn-on-kestrel")
forbid (principal, action == Saarthi::Action::"Spawn", resource == Saarthi::Node::"kestrel")
unless { principal in Saarthi::Person::"maya" };"""
    may = dict(audit=True, people=True, tokens=True, policies=True, own_clients=True)
    onboarded = ((n, r, ago(d=d)) for n, r, d in (("tomas", "member", 64), ("ines", "monitor", 21)))
    return {
        "/api/me": dict(
            person="maya", may=may,
            passkeys=[dict(id="a", created_ms=ago(d=90), last_used_ms=ago(h=3)), dict(id="b", created_ms=ago(d=12), last_used_ms=None)],
        ),
        "/api/people": dict(
            people=[dict(name="maya", role="admin", owner=True, created_ms=0, created_by="", offboarded_ms=None)]
            + [dict(name=n, role=r, owner=False, created_ms=at, created_by="", offboarded_ms=None) for n, r, at in onboarded]
            + [dict(name="ravi", role="member", owner=False, created_ms=ago(d=80), created_by="", offboarded_ms=ago(d=30), offboarded_by="")],
            tokens=[token(i, "client", c["name"], c["person"], ago(d=40 + i), file=i == 1) for i, c in enumerate(clients)]
            + [token(10 + i, "node", n["name"], n["person"], ago(d=50 + i), n["app"], file=i < 1) for i, n in enumerate(nodes)]
            + [token(20, "client", "old-phone", "maya", ago(d=200), revoked=ago(d=40)), token(21, "node", "magpie", "maya", ago(d=300), revoked=ago(d=9))],
            claude=[
                dict(name="work", person="maya", created_ms=ago(d=33), revoked_ms=None, bootstrap=False),
                dict(name="personal", person="maya", created_ms=0, revoked_ms=None, bootstrap=True),
                dict(name="trial", person="tomas", created_ms=ago(d=70), revoked_ms=ago(d=31), revoked_by="", bootstrap=False),
            ],
            secrets_key=True, may=may,
        ),
        "/api/activity": dict(
            now_ms=now, first_hour_ms=now - now % HOUR - 167 * HOUR, clients=clients, nodes=nodes, known=[n["name"] for n in nodes],
            people=[
                dict(person="ines", passkeys=1, last_signin_ms=ago(d=4), clients=2, nodes=1),
                dict(person="maya", passkeys=2, last_signin_ms=ago(h=3), clients=2, nodes=4),
                dict(person="tomas", passkeys=1, last_signin_ms=ago(h=20), clients=1, nodes=0),
            ],
        ),
        "/api/refusals": dict(
            refusals=[
                refusal(5, ago(m=38), 'Saarthi::Client::"review-bot"', "Kill", 'Saarthi::Session::"heron/5f0c"', nobody),
                refusal(4, ago(h=7), 'Saarthi::Client::"tomas-phone"', "Spawn", 'Saarthi::Node::"kestrel"', "no-spawn-on-kestrel"),
                refusal(3, ago(d=2), 'Saarthi::Client::"ines-tui"', "Prompt", 'Saarthi::Session::"laptop/91be"', nobody),
                refusal(2, ago(d=6), 'Saarthi::Client::"ines-tui"', "SetModel", 'Saarthi::Session::"laptop/91be"', nobody),
            ]
        ),
        "/api/policies": dict(
            bootstrap=(web.ROOT / "crates/hub/src/authz/default.cedar").read_text(),
            bootstrap_source="the hub's own", may_edit=True, person="maya",
            stored=[
                dict(id="no-spawn-on-kestrel", text=policy, updated_ms=ago(d=8), updated_by='Saarthi::Person::"maya"'),
                dict(id="review-bot-reads", text="permit (principal, action, resource);", updated_ms=ago(d=19), updated_by='Saarthi::Client::"desk"'),
            ],
            actions=["Interrupt", "Kill", "Prompt", "Spawn", "ViewSession"],
            entities=dict(Client=list(calls), Node=[n["name"] for n in nodes], Person=["ines", "maya", "tomas"]),
        ),
        "/api/policies/check": dict(fits=True),
        "/api/policies/try": dict(
            now=dict(allowed=True, reasons=[dict(part="bootstrap", policy="admin")], errors=[]),
            draft=dict(allowed=False, reasons=[dict(part="no-spawn-on-kestrel", policy="no-spawn-on-kestrel")], errors=[]),
        ),
        "/api/tokens": dict(id="99", token="sc_" + "invented-" * 4 + "token"),
    }  # fmt: skip


FETCH = """
const ANSWERS = %s;
window.fetch = async (path) => {
  const out = location.search.includes("out");
  const found = path === "/api/me" && out ? null : ANSWERS[path];
  return new Response(JSON.stringify(found || { error: out ? "not signed in" : "This is a copy without a hub: nothing changes here." }), { status: found ? 200 : out ? 401 : 409 });
};
"""


def html():
    page = (ADMIN / "page.html").read_text()
    css = "".join((web.ROOT / f).read_text() for f in ("design/tokens.css", "design/web/drawn.css", "design/web/page.css"))
    css += (ADMIN / "app.css").read_text()
    data = lambda name: web.url_of(name, (web.WEB / name).read_bytes())
    css = re.sub(r"url\('/([\w.-]+)'\)", lambda m: data(m[1]), css)
    page = re.sub(r'src="/(look-\w+\.svg)"', lambda m: f'src="{data(m[1])[5:-2]}"', page)
    script = lambda text: f"<script>{text.replace('</script', '<\\/script')}</script>"
    page = page.replace('<link rel="stylesheet" href="/app.css">', f"<style>{css}</style>")
    page = page.replace('<link rel="icon" href="/icon.svg">', f'<link rel="icon" href="{data("icon.svg")[5:-2]}">')
    page = page.replace('<script src="/look.js"></script>', script((ADMIN / "look.js").read_text()))
    page = page.replace('<script src="/app.js" defer></script>', "")
    return page + (web.WEB / "sprite.svg").read_text() + script(FETCH % json.dumps(answers())) + script((ADMIN / "app.js").read_text())


def run():
    out = OUT / "admin.html"
    out.write_text(html())
    print(out, f"{out.stat().st_size // 1024} KB")
    return 0
