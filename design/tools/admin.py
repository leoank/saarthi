"""The hub's admin page itself, not a drawing of it: its HTML, scripts and styles in one file that opens from a disk, with
invented answers where the hub would give its own. To look at it, and for `page` to measure it, without a hub.

`#/people` and the others open a page of it, `?out` the page of somebody signed out, `?late` one whose dear numbers take
their time. What it cannot show: what the hub's
content policy lets through, and passkeys. crates/hub/tests/admin.rs and a hub of your own do."""

import json
import math
import random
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


def answers(now):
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
    invite = lambda id, kind, name, state, made, until, by='Saarthi::Person::"maya"', at="": dict(
        id=id, kind=kind, person="maya", name=name if state != "taken" else "", replaces=False, by=by, by_credential="", created_ms=made,
        expires_ms=until or made + 600_000, state=state, taken_ms=made + 60_000 if at else None, taken_as=name if at else "", taken_from=at, credentials=[],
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
    pages = {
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
            accounts=[
                dict(name="work", person="maya", created_ms=ago(d=33), revoked_ms=None, bootstrap=False, shared_with=["ines", "tomas"]),
                dict(name="personal", person="maya", created_ms=0, revoked_ms=None, bootstrap=True),
                dict(name="trial", person="tomas", created_ms=ago(d=70), revoked_ms=ago(d=31), revoked_by="", bootstrap=False),
            ],
            secrets_key=True, servers=["workshop"], may=may,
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
        "/api/invites": dict(
            now_ms=now, address="http://saarthi-hub:7700", tailnet=True,
            invites=[
                invite("i_1", "client", "", "open", ago(m=3), now + 444_000),
                invite("i_2", "client", "phone", "taken", ago(h=3), 0, by='Saarthi::Client::"desk"', at="192.0.2.7"),
                invite("i_3", "machine", "heron", "taken", ago(d=2), 0, by="hub:socket", at="192.0.2.9"),
                invite("i_4", "client", "ines-tui", "withdrawn", ago(d=6), 0),
                invite("i_5", "client", "", "over", ago(d=9), 0),
            ],
        ),
        "/api/policies": dict(
            bootstrap=(web.ROOT / "crates/hub/src/authz/default.cedar").read_text(), always=(web.ROOT / "crates/hub/src/authz/always.cedar").read_text(),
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
    return pages | numbers(now, ago, [n["name"] for n in nodes if n["connected"]]) | work(now, ago)


def work(now, ago):
    """What the work was for: projects, what is of none, rules, and the sessions of two of them."""
    project = lambda name, sessions, last, works=0, needs=0: dict(name=name, sessions=sessions, works=works, needs=needs, last_ms=last)
    place = lambda name, on, sessions, last: dict(name=name, remote=name.startswith("github"), on=on, sessions=sessions, last_ms=last)
    rule = lambda id, at, name, sessions, person="", node="", **others: dict(
        id=id, person=person, cwd="" if at.startswith("github") else at, remote=at if at.startswith("github") else "", node=node, project=name, others=others, sessions=sessions, may=True, set_by="",
    )  # fmt: skip
    ids = iter(range(100, 200))
    session = lambda title, state, person, node, by, last=now, held=None, unanswered=None: dict(
        id=f"s_{next(ids)}", node_id=node, node=node, state=state, title=title, person=person, last_ms=last, by=by, held=held, unanswered=unanswered, may=True,
    )  # fmt: skip
    by_rule, by = dict(rule="parcel"), lambda who: dict(person=who)
    parcel = [
        session("Split the address form in two", "needs", "tomas", "heron", by_rule),
        session("A refund is sent twice when the bank asks again", "works", "maya", "heron", by_rule, unanswered=dict(since_ms=ago(m=3), why="429: rate limit")),
        session("Postcodes with a space in them", "ready", "maya", "kestrel", by_rule),
        session("Courier prices from the new sheet", "ready", "maya", "laptop", by("maya")),
        session("Print twelve labels on a page", "ended", "tomas", "heron", by("tomas"), ago(h=26)),
        session("Why the tests of the tracker are slow", "ended", "maya", "heron", by_rule, ago(h=31)),
        session("Say on which day it will come", "ended", "maya", "kestrel", dict(app="release-notes.3f9c21ab"), ago(d=2)),
        session("The customs form for the islands", "ended", "maya", "laptop", {}, ago(d=3)),
    ]
    quill = [
        session("Footnotes that run over a page", "works", "maya", "kestrel", dict(rule="quill")),
        session("What the parcel's letters should say", "ready", "ines", "reports", by("ines"), held=dict(project="parcel")),
        session("Hyphens in Portuguese", "ended", "ines", "reports", dict(rule="quill"), ago(h=27)),
        session("Proofs as a PDF", "ended", "maya", "kestrel", dict(rule="quill"), ago(d=3)),
    ]
    listed = lambda sessions, of, *elsewhere: dict(now_ms=now, of=of, sessions=sessions, elsewhere=list(elsewhere))
    one = lambda name: f"/api/work/sessions?words=&ended=true&from=0&most=0{name and '&project=' + name}"
    return {
        "/api/work": dict(
            now_ms=now, none=14, nodes=["heron", "kestrel", "laptop", "reports", "wren"], may=dict(own=True, everyone=True),
            projects=[
                project("parcel", 41, now, 1, 1), project("quill", 27, now, 1), project("aviary", 17, ago(h=6)), project("ledger", 12, ago(d=2)),
                project("darkroom", 5, ago(d=8)), project("weather-station", 9, ago(d=70)), project("old-site", 22, ago(d=210)),
            ],
            places=[
                place("github.com/larkfield/kiosk", ["heron", "kestrel"], 6, ago(h=1)), place("~/notes", ["laptop"], 5, ago(h=9)),
                place("/srv/reports", ["reports"], 2, ago(h=30)), place("~/try/clock", ["kestrel"], 1, ago(d=5)),
            ],
            rules=[
                rule("parcel", "github.com/larkfield/parcel", "parcel", 38), rule("quill", "github.com/larkfield/quill", "quill", 22),
                rule("aviary", "~/work/aviary", "aviary", 17, "maya"), rule("ledger", "github.com/larkfield/books", "ledger", 9, team="money"),
                rule("ledger", "~/work/tax", "ledger", 3, "maya", "laptop"), rule("quill", "~/parcel-notes", "quill", 4, "ines"),
            ],
        ),
        one("parcel"): listed(parcel, 41, dict(person="ines", project="quill", sessions=1)),
        one("quill"): listed(quill, 27),
        one(""): listed([session("Sort the photographs", "ended", "maya", "laptop", None, ago(h=9)), session("The kiosk's clock is an hour late", "ended", "tomas", "heron", None, ago(h=1))], 14),
        "/api/rules": dict(gain=6, lose=0),
        "/api/rules/remove": dict(gain=0, lose=17),
    }  # fmt: skip


def numbers(now, ago, up):
    """What the hub counts: windows, what runs, thirty days of use, and each machine's day."""
    rnd = random.Random(7)
    s = lambda ms: ms // 1000
    window = lambda heard, five, five_in, seven, seven_in: dict(
        time_ms=heard, five_hour_pct=five, five_hour_resets_s=s(now + five_in * 60_000), seven_day_pct=seven, seven_day_resets_s=s(now + seven_in * 3_600_000)
    )  # fmt: skip
    accounts = {
        "work": dict(expires_ms=now + 212 * 86_400_000, expiry_set=False, model="opus", usual_on=["heron", "kestrel"], windows=window(ago(m=4), 71, 124, 38, 98)),
        "personal": dict(expires_ms=now + 21 * 86_400_000, expiry_set=True, model="", usual_on=["laptop"], windows=window(ago(m=31), 12, 65, 57, 41)),
    }
    running = dict(node=dict(heron=3, kestrel=1), person=dict(maya=3, ines=1), account=dict(work=3, personal=1), client=dict(phone=1, desk=1))
    running["client"]["review-bot"] = 1

    def use(size, by, seed):
        """A plausible month of `size` dollars, five days of seven."""
        r = random.Random(seed)
        days = [size / 22 * (r.uniform(0.4, 1.7) if (d + 2) % 7 > 1 else r.uniform(0, 0.25)) for d in range(30)]
        month, week = sum(days), sum(days[-7:])
        add = lambda cost: dict(
            sessions=max(1, round(cost / 14)), turns=round(cost / 1.9), active_ms=round(cost / 5.6 * 3_600_000), input=round(cost * 5200),
            output=round(cost * 5100), cache_read=round(cost * 262_000), cache_write=round(cost * 9100), cost=cost,
        )  # fmt: skip
        split = lambda parts: {k: [week * p, month * p] for k, p in parts.items()}
        return dict(week=add(week), month=add(month), days=days, by={k: split(p) for k, p in by.items()})

    models = {"claude-opus-5-6": 0.83, "claude-sonnet-5": 0.12, "claude-haiku-5-5": 0.05}
    projects = {"parcel": 0.41, "quill": 0.25, "aviary": 0.16, "ledger": 0.10, "darkroom": 0.05, "": 0.03}
    one = lambda **k: k
    used = dict(
        all={"": use(1140, dict(model=models), 1)},
        account=dict(
            work=use(812, dict(model=models, person=one(maya=0.72, tomas=0.19, ines=0.09), node=one(heron=0.55, kestrel=0.36, reports=0.09), project=projects), 2),
            personal=use(328, dict(model={"claude-opus-5-6": 0.6, "claude-sonnet-5": 0.4}, person=one(maya=1), node=one(laptop=0.9, heron=0.1), project=projects), 3),
        ),
        person=dict(
            maya=use(905, dict(project=projects, node=one(heron=0.5, kestrel=0.29, laptop=0.21), account=one(work=0.65, personal=0.35), model=models), 4),
            tomas=use(154, dict(project=one(parcel=0.8, ledger=0.2), node=one(heron=1), account=one(work=1), model=models), 5),
            ines=use(81, dict(project=one(quill=1), node=one(reports=1), account=one(work=1), model=models), 6),
        ),
        node=dict(
            heron=use(479, dict(account=one(work=0.93, personal=0.07), project=projects, person=one(maya=0.68, tomas=0.32), model=models), 7),
            kestrel=use(292, dict(account=one(work=1), project=one(quill=0.7, aviary=0.3), person=one(maya=1), model=models), 8),
            laptop=use(295, dict(account=one(personal=1), project=projects, person=one(maya=1), model=models), 9),
            reports=use(74, dict(account=one(work=1), project=one(quill=1), person=one(ines=1), model=models), 10),
        ),
        client=dict(
            phone=use(388, dict(project=projects, node=one(heron=0.7, kestrel=0.3), account=one(work=0.8, personal=0.2), model=models), 11),
            desk=use(410, dict(project=projects, node=one(heron=0.4, laptop=0.6), account=one(work=0.5, personal=0.5), model=models), 12),
        ),
    )  # fmt: skip
    whose = one(maya=0.66, tomas=0.31, ines=0.03)
    used["project"] = {
        name: use(1140 * part, dict(person=whose, account=one(work=0.72, personal=0.28), node=one(heron=0.6, kestrel=0.25, laptop=0.15), model=models), 20 + i)
        for i, (name, part) in enumerate(projects.items())
    }
    used["client"]["review-bot"] = use(81, dict(project=one(quill=1), node=one(reports=1), account=one(work=1), model=models), 13)
    used["client"]["tomas-phone"] = use(154, dict(project=one(parcel=0.8, ledger=0.2), node=one(heron=1), account=one(work=1), model=models), 14)
    refused = {f'Saarthi::Client::"{n}"': dict(count=c, last_ms=at) for n, c, at in (("review-bot", 1, ago(m=38)), ("tomas-phone", 1, ago(h=7)), ("ines-tui", 2, ago(d=2)))}
    for account, under in (("work", dict(maya=1, ines=2)), ("personal", dict(maya=1))):
        accounts[account] |= dict(may_set_quotas=True, may_share=True, shared=False, under=under)
    anew, month = now + 98 * 3_600_000, now + 131 * 3_600_000
    quota = lambda id, most, used, warns=False, period="seven_day", **whom: dict(
        id=id, account="work", **(dict(label="", value=None, client="", person="") | whom), period=period, most=most, zone="UTC", warns=warns, used=used,
        until_ms=anew if period == "seven_day" else month,
    )  # fmt: skip
    of = lambda name: dict(label="project", value=name)
    quotas = [
        quota("q_1", 20, 16.4, **of("parcel")), quota("q_2", 30, 9.1, **of("quill")), quota("q_3", 6, 6.2, **of("aviary")),
        quota("q_6", 20, 9.1, person="ines"), quota("q_4", 2, 2.6, True, **of(None)), quota("q_5", 2e6, 8.1e5, period="month", client="review-bot"),
    ]  # fmt: skip
    share = lambda name, used: dict(name=name, used=used)
    week = dict(account="work", week=True, used=38, elsewhere=2.7, unknown=1, others=0)
    week["projects"] = [share("parcel", 16.4), share("quill", 9.1), share("aviary", 6.2), share(None, 2.6)]
    week["people"] = [share("maya", 20.9), share("ines", 9.1), share("tomas", 4.3)]
    made = {
        "/api/now": dict(now_ms=now, accounts=accounts, running=running, quotas=quotas, windows=[week], unread=dict(work=3)),
        "/api/projects": dict(projects=[p for p in projects if p]),
        "/api/used": dict(now_ms=now, used=used, answered=dict(phone=143, desk=61, **{"tomas-phone": 12}), refused=refused),
    }
    for name in up:
        busy, full, stored = {"heron": (41, 33, 92), "kestrel": (78, 54, 38), "laptop": (23, 61, 74), "reports": (6, 21, 12)}[name]  # as its row ends
        cpu = [round(min(99, max(2, busy * (0.3 + 0.7 * (i > 30)) + (i < 95) * rnd.gauss(0, 9))), 1) for i in range(96)]
        mem = [round(full + 6 * math.sin((95 - i) / 14) + (i < 95) * rnd.gauss(0, 0.8), 1) for i in range(96)]
        own = name == "laptop"  # it has a battery, and slept for a while
        asleep = lambda v: [None if own and 8 < i < 30 else x for i, x in enumerate(v)]
        battery = [round(max(20, 100 - 1.4 * (i - 40)) if i > 40 else 100.0, 1) for i in range(96)] if own else [None] * 96
        last = {
            "cpu.util_pct": cpu[-1], "cpu.load_1m": busy / 9, "mem.used_bytes": mem[-1] / 100 * 2**36, "mem.total_bytes": 2.0**36, "swap.used_bytes": 1.4 * 2**30,
            "disk.used_bytes": stored * 9.6 * 2**30, "disk.total_bytes": 960.0 * 2**30, "claude.processes": float(running["node"].get(name, 0)), "node.keep_awake": 1.0,
        } | ({"battery.charge_pct": battery[-1], "battery.on_power": 0.0, "battery.charging": 0.0} if own else {})  # fmt: skip
        account = {"heron": "work", "kestrel": "work", "laptop": "personal"}.get(name, "")
        made[f"/api/nodes/{name}/day"] = dict(
            since_ms=now - 86_400_000, step_ms=900_000, first_seen_ms=ago(d=50), account=account, cpu=asleep(cpu), mem=asleep(mem), battery=asleep(battery), last=last,
            disk=[round(stored - (95 - i) / 60, 1) for i in range(96)], claudes=[round(max(0, running["node"].get(name, 0) + 2 * math.sin(i / 9)) * (30 < i), 1) for i in range(96)],
        )  # fmt: skip
    return made


FETCH = """
const ANSWERS = %s;
window.fetch = async (path, { body = "" } = {}) => {
  const out = location.search.includes("out");
  if (location.search.includes("late") && path !== "/api/me" && /used|day/.test(path)) await new Promise((r) => setTimeout(r, 700));
  // What a rule would do is said; that it was done is not.
  const found = (path === "/api/me" && out) || (path.startsWith("/api/rules") && !body.includes('"only_say":true')) ? null : ANSWERS[path];
  return new Response(JSON.stringify(found || { error: out ? "not signed in" : "This is a copy without a hub: nothing changes here." }), { status: found ? 200 : out ? 401 : 409 });
};
"""


# Its clock stands at that moment too.
STANDS = "{ const was = Date; Date = class extends was { constructor(...a) { a.length ? super(...a) : super(%d); } static now() { return %d; } }; }"


def html(at=None):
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
    return page + (web.WEB / "sprite.svg").read_text() + (script(STANDS % (at, at)) if at else "") + script(FETCH % json.dumps(answers(at or int(time.time() * 1000)))) + script((ADMIN / "app.js").read_text())


def run(at=None):
    """`at` is a moment at which its clock stands, for a check that has to find the same page each time."""
    out = OUT / "admin.html"
    out.write_text(html(at))
    print(out, f"{out.stat().st_size // 1024} KB")
    return 0
