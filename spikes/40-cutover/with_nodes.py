#!/usr/bin/env python3
"""with_nodes.py <v0.29.4's saarthi-node> <its saarthi-hub> <today's saarthi-node> <its saarthi-hub>

There, back and there again with the real hubs and nodes of both sides, over made sessions that run on, end,
and begin and end at the worst moments, each with turns that hooks tell of. After each move the two files are compared by
compare.py, before a node is there. As spikes/29-moved-again/with_nodes.py, and that. Loopback and a directory of its own; nothing of the machine's is read.
"""
import json, os, shutil, urllib.request, signal, socket, sqlite3, subprocess, sys, tempfile, time

OLD_NODE, OLD_HUB, NEW_NODE, NEW_HUB = sys.argv[1:]
HERE = os.path.dirname(os.path.abspath(__file__))
D = tempfile.mkdtemp(prefix="mv", dir="/tmp")
os.chdir(D)
env = {"PATH": os.environ["PATH"], "HOME": D, "XDG_RUNTIME_DIR": D, "RUST_LOG": "info"}
for d in ["claude/projects/-w", "claude/sessions", "state"]:
    os.makedirs(d)
open("nodes", "w").write("mac t-node\n"); open("clients", "w").write("c t-client\n"); open("token", "w").write("t-node")


def port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


HUB, HOOK = f"127.0.0.1:{port()}", f"127.0.0.1:{port()}"
lines, alive = {}, {}


def start(name, *cmd):
    log = open(f"{name}.log", "a")
    log.write(f"--- {cmd[0]}\n"); log.flush()
    p = subprocess.Popen(cmd, env=env, stdout=log, stderr=log)
    p.at = log.tell()
    return p


def hub(bin):
    p = start("hub", bin, "--listen", HUB, "--db", "hub.db", "--node-tokens", "nodes", "--client-tokens", "clients")
    for _ in range(100):
        try:
            socket.create_connection(HUB.split(":")).close(); return p
        except OSError:
            time.sleep(.1)
    sys.exit(open("hub.log").read())


def node(bin):
    return start("node", bin, "serve", "--hook-addr", HOOK, "--claude-dir", f"{D}/claude", "--claude-json", f"{D}/claude.json",
                 "--hub", f"http://{HUB}", "--token-file", "token", "--name", "mac", "--state-dir", f"{D}/state",
                 "--wrapper-socket", f"{D}/w.sock", "--shells-socket", f"{D}/s.sock", "--registry-secs", "1", "--transcript-poll-ms", "100")


def stop(*ps):
    for p in ps:
        p.send_signal(signal.SIGTERM)
    for p in ps:
        p.wait(20)


def say(id, n):
    with open(f"claude/projects/-w/{id}.jsonl", "a") as f:
        for _ in range(n):
            uuid = f"{id}-{len(lines.setdefault(id, []))}"
            lines[id].append(uuid)
            f.write(json.dumps({"type": "user", "uuid": uuid, "sessionId": id, "cwd": "/w", "message": {"content": uuid}}) + "\n")


def hook(name, id, **more):
    """As Claude Code posts it; there may be no node to take it."""
    body = json.dumps({"hook_event_name": name, "session_id": id, "cwd": "/w", **more}).encode()
    try:
        urllib.request.urlopen(urllib.request.Request(f"http://{HOOK}/hook", body, {"Content-Type": "application/json"}), timeout=5).read()
        return True
    except OSError:
        return False


stops = {}


def turn(id):
    """A turn, whole: a prompt, an answer that costs something, and the hooks of both."""
    k = len(lines.setdefault(id, []))
    hook("UserPromptSubmit", id, prompt_id=f"{id}-p{k}")
    say(id, 1)
    uuid, reply = f"{id}-{k + 1}", f"reply {k}"
    lines[id].append(uuid)
    with open(f"claude/projects/-w/{id}.jsonl", "a") as f:
        f.write(json.dumps({"type": "assistant", "uuid": uuid, "sessionId": id, "cwd": "/w", "requestId": f"r-{uuid}", "message": {
            "id": f"m-{uuid}", "model": "claude-opus-5-5", "stop_reason": "end_turn", "content": [{"type": "text", "text": reply}],
            "usage": {"input_tokens": 3, "output_tokens": 5, "cache_read_input_tokens": 7}}}) + "\n")
    if hook("Stop", id, prompt_id=f"{id}-p{k}", last_assistant_message=reply):
        stops.setdefault(id, []).append(reply)


def spent():
    """That each answer is counted once, for the session it is of."""
    db = sqlite3.connect("file:hub.db?mode=ro", uri=True)
    rows = db.execute("SELECT count(*), count(DISTINCT message_id), sum(output) FROM usage_messages").fetchone()
    db.close()
    print(f"    answers counted: {rows[0]}, each once: {rows[0] == rows[1]}, output {rows[2]}")


def compared(old):
    out = subprocess.run([sys.executable, "-I", f"{HERE}/compare.py", old, "hub.db", "2"], capture_output=True, text=True)
    print("    " + (out.stdout.strip().splitlines() or [out.stderr[-300:]])[-1])
    for l in out.stdout.splitlines():
        if "NOT EXPLAINED" in l:
            print("    " + l.strip())


def begin(id, n):
    p = alive[id] = subprocess.Popen(["sleep", "600"])
    say(id, n)
    entry = {"pid": p.pid, "sessionId": id, "cwd": "/w", "startedAt": int(time.time() * 1000), "status": "busy"}
    json.dump(entry, open(f"claude/sessions/{p.pid}.json", "w"))


def end(id):
    p = alive.pop(id)
    p.kill(); p.wait(); os.remove(f"claude/sessions/{p.pid}.json")


def has(old):
    sql = ("SELECT session_id, line_id FROM events WHERE source = 'EVENT_SOURCE_TRANSCRIPT' ORDER BY seq" if old else
           "SELECT s.harness_session, r.name FROM records r JOIN sessions s ON s.n = r.id >> 32 WHERE r.kind = 1 ORDER BY r.id")
    db = sqlite3.connect("file:hub.db?mode=ro", uri=True)
    out = {}
    for s, l in db.execute(sql):
        out.setdefault(s, []).append(l)
    db.close()
    return out


def shows(what, old, lacks=()):
    """Waits until the hub has every session whole but those it is expected to lack."""
    want = {s: l for s, l in lines.items() if s not in lacks}
    for _ in range(100):
        got = has(old)
        if got == want:
            break
        time.sleep(.2)
    print(f"{what}: " + ("as expected, " if got == want else "NOT as expected, ") + ", ".join(
        f"{s} {len(got.get(s, []))} of {len(l)}" + ("" if got.get(s, []) == l or s not in got else f" {got[s]}") for s, l in lines.items()))


def sh(cmd):
    subprocess.run(["sh", "-ec", cmd], check=True, env=env, stdout=subprocess.DEVNULL)


def warned(log, since, n=3):
    text = open(f"{log}.log").read()[since:]
    seen = [l.split("Z", 1)[-1].strip() for l in text.splitlines() if " WARN" in l or " ERROR" in l]
    for l in list(dict.fromkeys(seen))[:n]:
        print(f"    {log}: {l}")


try:
    h, n = hub(OLD_HUB), node(OLD_NODE)
    time.sleep(1)
    begin("early", 5); begin("live", 5); turn("early"); turn("live"); time.sleep(3); end("early")
    shows("0.29.4", True)
    stop(h)
    say("live", 2); turn("live"); begin("cut", 4); turn("cut"); time.sleep(3); end("cut"); time.sleep(2)
    stop(n)
    begin("alone", 3); turn("alone"); end("alone")

    sh(f"mkdir v1 && mv hub.db* v1/ && {NEW_HUB} migrate-v1 v1/hub.db hub.db")
    compared("v1/hub.db")
    h, n = hub(NEW_HUB), node(NEW_NODE)
    shows("moved", False)
    spent()
    say("live", 2); turn("live"); begin("between", 4); turn("between"); time.sleep(3); end("between")
    shows("moved, and gone on", False); spent()
    stop(n, h)

    print("a node of 0.29.4 at a new hub:")
    at = os.path.getsize("node.log"), os.path.getsize("hub.log")
    h, n = hub(NEW_HUB), node(OLD_NODE); say("live", 1); time.sleep(5); warned("node", at[0]); warned("hub", at[1]); stop(n, h)

    sh("mkdir v2 && mv hub.db* v2/ && cp v1/hub.db* .")
    h = hub(OLD_HUB)
    print("a new node at a hub of 0.29.4:")
    at = os.path.getsize("node.log"), os.path.getsize("hub.log")
    n = node(NEW_NODE); say("live", 1); time.sleep(5); warned("node", at[0]); warned("hub", at[1]); stop(n)

    n = node(OLD_NODE)
    shows("back on 0.29.4", True, lacks=("cut", "alone", "between"))
    say("live", 1); turn("live"); begin("back", 4); turn("back"); time.sleep(3); end("back")
    shows("back on 0.29.4, and gone on", True, lacks=("cut", "alone", "between"))
    stop(h, n)
    sh(f"mkdir v3 && mv hub.db* v3/ && {NEW_HUB} migrate-v1 v3/hub.db hub.db && {NEW_HUB} delete-again v2/hub.db hub.db")
    compared("v3/hub.db")
    h, n = hub(NEW_HUB), node(NEW_NODE)
    shows("moved again", False); spent()
    say("live", 2); turn("live")
    shows("moved again, and gone on", False); spent()
    stop(n, h)
finally:
    for p in alive.values():
        p.kill()
    for p in [h, n]:
        if p.poll() is None:
            p.kill()
    if os.environ.get("KEEP"):
        print(D)
    else:
        shutil.rmtree(D)
