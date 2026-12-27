# What each part of the test does with; the parts themselves are beside it. `bad` has what is not as it should be: a step goes on
# after it, so that one run says all of it.
import json, re, shlex, time

STEP, bad, live, is_ = "", [], {}, {"hub": "old", "ghost001": "old", "oppy": "old"}
AT = {"ghost001": ghost001, "oppy": oppy}


def step(name):
    global STEP
    STEP = name; print(f"\n######## {name}")


def ok(what, good, more=""):
    print(f"  {'ok ' if good else 'BAD'} {what}{'' if good else ': ' + str(more)[:600]}")
    if not good:
        bad.append(f"{STEP}: {what}: {str(more)[:400]}")
    return good


def until(f, seconds=40):
    end = time.time() + seconds
    while time.time() < end:
        if got := f():
            return got
        time.sleep(.3)
    return f()


def ank(m, cmd, timeout=120):
    """As the user, in a login shell with what a login has."""
    code, out = m.execute(f"su -l ank -c {shlex.quote('export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; ' + cmd)} 2>&1", timeout=timeout)
    return code, out.strip()


def cli(*args, which="old", m=None):
    return ank(m or ghost001, " ".join([f"{PROGRAMS[which]}/saarthi", *map(shlex.quote, args)]))


def grpc(call, ask, token="t-ctl", version="v2"):
    files = ["accounts", "admin", "hub", "nodes", "requests", "sessions", "stats"] if version == "v2" else ["control"]
    protos = " ".join(f"-proto saarthi/control/{version}/{f}.proto" for f in files)
    code, out = ghost001.execute(f"grpcurl -plaintext -max-time 30 -import-path {PROTO} {protos} -H 'authorization: Bearer {token}' -d {shlex.quote(json.dumps(ask))} 127.0.0.1:7700 saarthi.control.{version}.{call} 2>/run/grpc-err")
    if code:
        return None
    return json.loads(out or "{}") or {"done": True}


def why():
    return " ".join(ghost001.execute("cat /run/grpc-err")[1].split())


def sessions():
    got = grpc("Sessions/List", {"filter": {"life": "LIFE_BOTH"}, "limit": 200}) or {}
    return {f["session"]["id"]: f["session"] for f in got.get("found", [])}


def of(sid):
    return sessions().get(sid) or {}


def nodes():
    return {n["name"]: n for n in (grpc("Nodes/List", {}) or {}).get("nodes", [])}


def linked(*names):
    return until(lambda: all((nodes().get(n) or {}).get("connected") for n in names), 60)


def as_hub(cmd):
    return ghost001.succeed(f"sudo -u saarthi-hub {cmd}")


# ---- what is lost, and what is there twice

def record(name):
    as_hub(f"look record /tmp/{name}")


def kept(name):
    lost = json.loads(as_hub(f"look lost /tmp/{name}"))
    ok("what was on the record is there as it was", not lost, lost)


def whole():
    """Each session's lines as its transcript has them, once and in their order."""
    def wrong():
        files = {}
        for m in AT.values():
            files.update(json.loads(m.succeed("look transcripts")))
        out = {}
        for sid, s in json.loads(as_hub("look lines")).items():
            want = files.get(s["harness"])
            if want is None:
                continue
            got = [g for g in s["lines"] if g in set(want)]
            if got != (want[-len(got):] if s["forked"] and got else want):
                out[sid] = f"{len(got)} of {len(want)}, {len(got) - len(set(got))} twice"
        return out
    until(lambda: not wrong())
    ok("every session's lines are at the hub, once and in order", not wrong(), wrong())


# ---- what a person does

def told(sid, text, which="old"):
    code, out = cli("ctl", "prompt", of(sid).get("node", ""), sid, text, which=which)
    if code:
        return f"prompt: {out}"
    until(lambda: of(sid).get("lastReply", "").startswith(("did: " + text, "API Error")))
    s = of(sid)
    return s.get("lastReply", "").startswith("did: " + text) or f"{s.get('state')} {s.get('lastReply')!r} {s.get('lastTurn')}"


def pending(sid):
    got = until(lambda: [r for r in (grpc("Requests/List", {}) or {}).get("requests", []) if r["session"] == sid], 20)
    return got[0]["id"] if got else None


def asks(sid, text):
    """A request that is held, by its id."""
    code, out = cli("ctl", "prompt", of(sid).get("node", ""), sid, text)
    rid = pending(sid)
    ok("a request is held", rid, out)
    return rid


def allow(rid, sid, text):
    """By the call that the app of 0.30 makes."""
    grpc("ControlService/Resolve", {"node_id": of(sid).get("node"), "resolution": {"pending_id": rid, "allow": {}}}, token="t-phone", version="v1")
    until(lambda: "(allow" in of(sid).get("lastReply", "") and text in of(sid)["lastReply"])
    s = of(sid)
    return ("(allow" in s.get("lastReply", "") and text in s["lastReply"]) or f"{s.get('lastReply')} {why()}"


def spawn(node, prompt, *more, cwd="app", which="old"):
    code, out = cli("ctl", "spawn", node, f"/home/ank/workspace/{cwd}", prompt, *(more or ("--own-login",)), which=which)
    sid = re.search(r"s_[0-9a-f]+", out)
    if code or not sid:
        return None, out
    until(lambda: of(sid[0]).get("lastReply"))
    return sid[0], of(sid[0]).get("lastReply")


def tmux(m, name, cmd):
    ank(m, f"tmux new-session -d -s {name} -x 120 -y 40 {shlex.quote(cmd)}")


def screen(m, name):
    return ank(m, f"tmux capture-pane -p -S -200 -t {name}")[1]


def types(m, name, text):
    ank(m, f"tmux send-keys -t {name} {shlex.quote(text)} Enter")


def seen(m, name, text, seconds=30):
    return until(lambda: text in screen(m, name), seconds)


def held_shell():
    """The one that somebody has open. Where the hub or the node went meanwhile, what they had it open with ended, that of 0.30.3
    at the next key, and they rejoin it."""
    for again in range(3):
        if ank(oppy, "tmux has-session -t shell")[0]:
            print("    whoever had the shell open was cut off, and rejoins it"); tmux(oppy, "shell", "saarthi connect oppy --attach 2>~/why"); time.sleep(3)
        n = str(time.time())[-5:]
        types(oppy, "shell", f"echo $HELD-{n}")
        if good := seen(oppy, "shell", f"yes-{n}", 10):
            break
    ok("the shell that is open goes on, with what was set in it", good, screen(oppy, "shell")[-300:] + ank(oppy, "cat ~/why")[1])


# ---- the machines

def unit(m, name, what, user=False):
    cmd = f"systemctl {'--user ' if user else ''}show {name} -p {what} --value"
    return (ank(m, cmd)[1] if user else m.succeed(cmd)).strip()


def away(by_hand):
    """`by_hand`: somebody stopped it before, for a line of the guide's."""
    out = ghost001.succeed("touch /run/away; cat /run/away; rm /run/away").split()
    print(f"  the hub did not answer for {out or 'no time'} s")
    most = 1.5 if is_["hub"] == "new" and not by_hand else 10
    ok(f"the hub is away for less than {most} s", all(float(s) < most for s in out), out)


def switch_ghost(to, spec, hub, node):
    """`switch-to-configuration`, as a deploy has it."""
    record("before"); ghost001.execute("rm -f /run/away")
    pid = unit(ghost001, "saarthi-hub", "MainPID")
    since = time.time()
    code, out = ghost001.execute(f"{GHOST}{'/specialisation/' + spec if spec else ''}/bin/switch-to-configuration test 2>&1", timeout=300)
    print(f"  {to}: {time.time() - since:.1f} s\n" + "\n".join("    " + l for l in out.splitlines() if "saarthi" in l or "home-manager" in l or "fail" in l.lower()))
    ok("the switch succeeds", code == 0, out[-600:])
    changed, (is_["hub"], is_["ghost001"]) = hub != is_["hub"], (hub, node)
    if changed:
        ok("the hub is another process", until(lambda: unit(ghost001, "saarthi-hub", "MainPID") not in ("0", pid), 20))
    linked("ghost001", "oppy"); away(pid == "0")


def switch_oppy(to):
    record("before")
    before = {u: unit(oppy, u, "MainPID", True) for u in ("saarthi-node", "saarthi-shells")}
    code, out = ank(oppy, f"{OPPY[to]}/activate", timeout=300)
    print("\n".join("    " + l for l in out.splitlines() if "saarthi" in l or "rror" in l))
    ok("home-manager's switch succeeds", code == 0, out[-600:])
    is_["oppy"] = to
    until(lambda: unit(oppy, "saarthi-node", "MainPID", True) not in ("0", before["saarthi-node"]), 30)
    ok("the node is restarted", unit(oppy, "saarthi-node", "MainPID", True) not in ("0", before["saarthi-node"]))
    ok("and the shell holder is not", unit(oppy, "saarthi-shells", "MainPID", True) == before["saarthi-shells"], before)
    linked("oppy")


def spawned(node):
    ids = nodes().get(node, {}).get("id")
    return [n for n, s in live.items() if of(s).get("node") == ids and of(s).get("origin") == "ORIGIN_SPAWNED"]


def resumes(node):
    """The headless sessions of a machine ended with its node, and are gone on with."""
    time.sleep(3)
    for name in spawned(node):
        sid = live[name]
        ok(f"{name}: it ended with its node", until(lambda: of(sid).get("state") == "STATE_ENDED", 20), of(sid).get("state"))
        code, out = cli("ctl", "resume", of(sid)["node"], sid, "back", *(["--account", "work"] if name.startswith("work") else ["--own-login"]))
        ok(f"{name}: it is gone on with", code == 0 and until(lambda: of(sid).get("lastReply") == "did: back"), f"{out} {of(sid).get('lastReply')}")


# ---- the same after every step

FORCED = []  # words of the ERROR lines that a step brings about by itself


def logs():
    for name, m in AT.items():
        for what, cmd in (("hub", "journalctl -u saarthi-hub -o cat"), ("node", "journalctl _SYSTEMD_USER_UNIT=saarthi-node.service -o cat"), ("shells", "journalctl _SYSTEMD_USER_UNIT=saarthi-shells.service -o cat")):
            lines = [re.sub(r"\x1b\[[0-9;]*m", "", l) for l in m.execute(cmd)[1].splitlines()]
            wrong = [l for l in lines if (" ERROR " in l or "panicked" in l) and not any(f in l for f in FORCED)]
            ok(f"{name}: no ERROR of the {what}'s", not wrong, wrong[:3])
            kinds = {re.sub(r"[0-9a-f]{8,}|\d+", "#", l.split(" WARN ", 1)[1])[:230] for l in lines if " WARN " in l}
            for k in sorted(kinds):
                print(f"    WARN {name} {what}: {k}")


def files():
    """Whose the files are, and who can open them."""
    out = ghost001.succeed("find /srv/saarthi -printf '%M %u:%g %P\\n' | sort -k3").strip()
    print("    " + out.replace("\n", "\n    "))
    wrong = [l for l in out.splitlines() if "saarthi-hub:saarthi-hub" not in l]
    ok("all of the hub's files are its user's", not wrong, wrong)
    ok("a stranger is not let in where they are", ghost001.execute("su stranger -s /bin/sh -c 'ls /srv/saarthi/ || cat /srv/saarthi/hub.db' 2>&1")[0] != 0)
    ok("nor is ank, who has the hub's machine", ank(ghost001, "cd /srv/saarthi")[0] != 0)
    if is_["hub"] == "new":
        ok("the hub's own socket is its user's alone", "srw------- saarthi-hub" in out, out)
        code, said = ghost001.execute("su -l ank -c 'saarthi-hub invite client --db /srv/saarthi/hub.db' 2>&1")
        ok("another user has no invite by it", code != 0, said)
        code, said = ghost001.execute("sudo -u saarthi-hub saarthi-hub invite client --db /srv/saarthi/hub.db --address http://ghost001:7700 2>&1")
        ok("the hub's user has one", code == 0 and "saarthi://join" in said, said)
    for name, m in AT.items():
        out = m.succeed("find /home/ank/.local/state/saarthi -maxdepth 2 -printf '%M %u %P\\n' | sort -k3").strip()
        print(f"  {name}\n    " + out.replace("\n", "\n    "))
        ok(f"{name}: the node's directory is nobody else's", m.execute("su stranger -s /bin/sh -c 'ls /home/ank/.local/state/saarthi' 2>&1")[0] != 0)
        if is_[name] == "new":
            ok(f"{name}: whoever may enter the home as well", out.startswith("drwx------ ank"), out[:40])
            ok(f"{name}: what is trusted is remembered by its user alone", "-rw------- ank trusted.json" in out, out)


def checks(what):
    print(f"  -- {what}: hub {is_['hub']}, ghost001 {is_['ghost001']}, oppy {is_['oppy']}")
    ok("both machines are linked", linked("ghost001", "oppy"), nodes())
    n = str(int(time.time()) % 100000)
    for name, sid in live.items():
        got = told(sid, f"{name} {n}")
        ok(f"{name} goes on", got is True, got)
    for name in ("own", "terminal"):
        rid = asks(live[name], f"ask {n}")
        got = rid and allow(rid, live[name], n)
        ok(f"{name}: it is allowed from the phone", got is True, got)
    for node, more in (("ghost001", ("--account", "work")), ("oppy", ("--own-login",))):
        sid, said = spawn(node, f"new {n}", *more)
        if ok(f"a new session on {node}", said == f"did: new {n}", said):
            ok("  and it ends", cli("ctl", "kill", of(sid)["node"], sid)[0] == 0)
    for which in ("old", "new") if is_["hub"] == "new" else ("old",):
        for args in (["nodes"], ["sessions", "--all"], ["history"], ["stats"], ["accounts"], ["policies"], ["label-rules"], ["pending"]):
            code, out = cli("ctl", *args, which=which)
            if code or not (out or args == ["pending"]):
                ok(f"ctl {' '.join(args)} by the {which} one", False, out)
    code, out = ghost001.execute("curl -sk -o /dev/null -w '%{http_code}' https://ghost001:7701/")
    ok("the page answers", out == "200", out)
    ok("whom the page let in is let in", grpc("Hub/Hello", {}, token="sc_pad"), why())
    held_shell()
    whole(); logs()


def trust():
    """What a person said yes to in Claude Code itself counts from the first session on."""
    for name, m in AT.items():
        if is_[name] != "new":
            continue
        for cwd, follows in (("app", True), ("unseen", False)):
            sid, said = spawn(name, "look", cwd=cwd)
            started = [json.loads(l) for l in m.succeed("cat /home/ank/.claude/started").splitlines() if of(sid).get("harnessSession", "none") in l]
            alone = bool(started) and "--setting-sources" in started[-1]["args"]
            told_ = of(sid).get("unfollowed")
            if is_["hub"] == "old":
                # Which has no word for it, and shows the notice.
                n = as_hub(f"sqlite3 /srv/saarthi/hub.db \"SELECT count(*) FROM events e JOIN sessions s ON s.n = e.id >> 32 WHERE s.id = '{sid}' AND instr(e.body, CAST('is not trusted, so' AS BLOB))\"").strip()
                told_ = n != "0"
            ok(f"{name}: a session in a folder that is {'' if follows else 'not '}trusted {'follows' if follows else 'goes without'} its settings",
               started and alone != follows and bool(told_) != follows, f"{said} {started and started[-1]['args'][-6:]} {told_}")
            cli("ctl", "kill", of(sid).get("node", ""), sid or "")


def seed():
    step("a record of 0.30.3's")
    start_all()
    ghost001.wait_for_unit("saarthi-hub"); ghost001.wait_for_open_port(7700); ghost001.wait_for_unit("ntfy-sh"); oppy.wait_for_unit("nix-daemon.socket")
    # As the page writes a token of its own.
    ghost001.succeed("systemctl stop saarthi-hub")
    import hashlib
    token = hashlib.sha256(b"sc_pad").hexdigest()
    as_hub("sqlite3 /srv/saarthi/hub.db " + shlex.quote(f"INSERT INTO tokens (id, kind, name, person, hash, bootstrap, created_ms, created_by) VALUES ('t1', 'client', 'pad', 'owner', '{token}', 0, 1, 'Saarthi::Person::\"owner\"')"))
    ghost001.succeed("systemctl start saarthi-hub"); ghost001.wait_for_open_port(7700)
    for m in AT.values():
        m.wait_for_unit("default.target", "ank")
        for d in ("app", "unseen"):
            at = f"/home/ank/workspace/{d}"
            settings = json.dumps({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "true"}]}]}})
            ank(m, f"mkdir -p {at}/.claude && cd {at} && git init -q . && echo {shlex.quote(settings)} > .claude/settings.json")
        # As Claude Code writes it.
        known = {"numStartups": 12, "projects": {"/home/ank/workspace/app": {"allowedTools": [], "mcpServers": {}, "hasTrustDialogAccepted": True, "projectOnboardingSeenCount": 1}, "/home/ank/workspace/unseen": {"allowedTools": [], "hasTrustDialogAccepted": False}}}
        ank(m, f"echo {shlex.quote(json.dumps(known))} > ~/.claude.json")
    switch = ank(oppy, f"{OPPY['old']}/activate", timeout=300)
    ok("oppy has its home", switch[0] == 0, switch[1][-600:])
    ok("both machines are linked", linked("ghost001", "oppy"), nodes())
    grpc("Admin/Onboard", {"name": "ana", "role": "member"}); ok("an account of the page's", grpc("Admin/AddAccount", {"name": "team", "secret": "sk-team", "person": "owner"}), why())
    grpc("Admin/SetPolicy", {"id": "ana-none", "text": 'forbid (principal == Saarthi::Person::"ana", action == Saarthi::Action::"DeleteSession", resource);'})
    grpc("Labels/SetRule", {"rule": {"id": "work", "cwd": "/home/ank/workspace", "labels": {"project": "app"}, "everyone": True}})
    live["own"], said = spawn("oppy", "first"); ok("a headless session on oppy", said == "did: first", said)
    live["work"], said = spawn("ghost001", "first", "--account", "work"); ok("one on ghost001, under an account", said == "did: first", said)
    done, _ = spawn("ghost001", "to be ended", "--account", "work"); cli("ctl", "kill", of(done)["node"], done)
    gone, _ = spawn("oppy", "to be deleted"); cli("ctl", "kill", of(gone)["node"], gone)
    until(lambda: of(gone).get("state") == "STATE_ENDED"); ok("one deleted", grpc("Sessions/Delete", {"session": gone}), why())
    cli("ctl", "label", of(live["work"])["node"], live["work"], "ticket=7")
    # The program of the home, as somebody types it.
    tmux(oppy, "run", "cd ~/workspace/app && saarthi run --own-login")
    got = until(lambda: [s["id"] for s in sessions().values() if s.get("origin") == "ORIGIN_WRAPPED"], 30)
    ok("one under `saarthi run`", got, screen(oppy, "run")[-400:])
    live["terminal"] = (got or [None])[0]
    tmux(oppy, "shell", "saarthi connect oppy"); time.sleep(4); types(oppy, "shell", "export HELD=yes; echo here-$HELD")
    ok("a shell in the holder", seen(oppy, "shell", "here-yes"), screen(oppy, "shell")[-300:])
    print(cli("ctl", "stats")[1])
    checks("0.30.3"); files()


def requests_outlive_the_hub(switch):
    """Two wait for a person and one is at the API as the hub is changed."""
    a, b = asks(live["own"], "ask over"), asks(live["terminal"], "ask over")
    cli("ctl", "prompt", of(live["work"])["node"], live["work"], "slow one")
    until(lambda: of(live["work"]).get("state") == "STATE_BUSY", 10)
    switch()
    for name, rid in (("own", a), ("terminal", b)):
        now = pending(live[name])
        ok(f"{name}: the request that was held is open, by the same id", now == rid, f"{rid} {now}")
        got = now and allow(now, live[name], "over")
        ok(f"{name}: and is allowed", got is True, got)
    if "work" in live and unit(ghost001, "saarthi-hub", "MainPID"):
        ok("the turn that was at work ends as it would have", until(lambda: of(live["work"]).get("lastReply") == "did: slow one", 50), of(live["work"]).get("lastReply"))


def rings():
    """Ten seconds after somebody was asked and did not answer."""
    asks(live["own"], "ask loudly")
    got = until(lambda: "make ask loudly" in ghost001.succeed("curl -s 'http://127.0.0.1:2586/saarthi/json?poll=1'"), 25)
    ok("ntfy has a push of it", got)
    allow(pending(live["own"]), live["own"], "loudly")


def hub_back(switch):
    """The guide's way, as the hub's user."""
    ghost001.succeed("systemctl stop saarthi-hub")
    as_hub(f"nix shell {SQLITE} -c sqlite3 /srv/saarthi/hub.db 'DELETE FROM _sqlx_migrations WHERE version > 1'")
    switch()


def hub_again(switch):
    ghost001.succeed("systemctl stop saarthi-hub")
    as_hub(f"nix shell {SQLITE} -c sqlite3 /srv/saarthi/hub.db 'DROP TABLE quotas; DROP TABLE spent; DROP TABLE spenders; DROP TABLE refused;'")
    switch()


def the_end():
    step("the end")
    print("  requests to the API, by token: " + ghost001.succeed("sort /run/asked | uniq -c"))
    for name, m in AT.items():
        failed = m.succeed("systemctl --failed --plain --no-legend; su -l ank -c 'XDG_RUNTIME_DIR=/run/user/1000 systemctl --user --failed --plain --no-legend'").strip()
        ok(f"{name}: no unit has failed", not failed, failed)
    print("\n" + ("all of it as it should be" if not bad else f"{len(bad)} not as it should be:\n" + "\n".join(bad)))
    assert not bad, "what is wrong is told above"
