"""EXP-20261224-g67txn: builds a fork's transcript as crates/node does (ADR-0087), and the
variants under test; runs one turn on rogue or on ghost001."""
import json, os, re, shlex, subprocess, time, uuid

HERE = os.path.dirname(os.path.abspath(__file__))
GHOST = "ghost001"
KEPT = {"user", "assistant", "system", "attachment"}  # transcript.rs KEPT_TYPES


class Place:
    """A machine's scratch root: `home` stands for the home, `cfg` for its ~/.claude."""

    def __init__(self, name, root, ssh=None):
        self.name, self.root, self.ssh = name, root, ssh
        self.home, self.cfg = f"{root}/home", f"{root}/home/.claude"

    def sh(self, script, **kw):
        cmd = ["ssh", self.ssh, "bash -c " + shlex.quote(script)] if self.ssh else ["bash", "-c", script]
        return subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, text=True, **kw)

    def put(self, path, text):
        cmd = f"mkdir -p {shlex.quote(os.path.dirname(path))} && cat > {shlex.quote(path)}"
        subprocess.run(["ssh", self.ssh, cmd] if self.ssh else ["bash", "-c", cmd], input=text.encode(), check=True)

    def get(self, path):
        cmd = f"cat {shlex.quote(path)}"
        return subprocess.run(["ssh", self.ssh, cmd] if self.ssh else ["bash", "-c", cmd], capture_output=True, check=True).stdout.decode()

    def transcript(self, cwd, sid):
        return f"{self.cfg}/projects/{enc(cwd)}/{sid}.jsonl"

    def turn(self, cwd, *args, model="haiku"):
        """One `-p` turn; claude's result object, or {'error': …}."""
        bindir = f"{self.root}/bin" if self.ssh else HERE
        a = ["-p", "--output-format", "json", "--model", model, *args]
        r = self.sh(" ".join(map(shlex.quote, [f"{bindir}/turn.sh", self.cfg, cwd, *a])))
        for line in reversed(r.stdout.replace("\r", "").splitlines()):
            if line.startswith("{"):
                return json.loads(line)
        return {"error": (r.stdout + r.stderr)[-800:]}


def enc(path):
    return re.sub(r"[^A-Za-z0-9]", "-", path)


def new_id():
    return str(uuid.uuid4())


def places(run):
    """A new root on each machine: $OUT/<run>-<time> here, ~/exp-a2-scratch/<run>-<time> there."""
    run = f"{run}-{int(time.time())}"
    root = os.environ.get("OUT", os.path.join(HERE, "live")) + "/" + run
    os.makedirs(root)
    rogue = Place("rogue", os.path.realpath(root))
    home = subprocess.run(["ssh", GHOST, "echo $HOME"], capture_output=True, text=True, check=True).stdout.strip()
    ghost = Place("ghost001", f"{home}/exp-a2-scratch/{run}", GHOST)
    for f in ("turn.sh", "shim.sh"):
        ghost.put(f"{ghost.root}/bin/{f}", open(f"{HERE}/{f}").read())
    ghost.sh(f"chmod +x {ghost.root}/bin/*.sh")
    return rogue, ghost


def hub_lines(text):
    """The lines the hub keeps: classify() of transcript.rs."""
    out = []
    for l in text.split("\n"):
        try:
            d = json.loads(l)
        except ValueError:
            continue
        if d.get("uuid") and d.get("type") in KEPT:
            out.append(l)
    return out


def rebuild(lines):
    """rebuild() of transcript.rs."""
    seen, out, last = set(), [], None
    for l in lines:
        d = json.loads(l)
        if d.get("isSidechain") is True or d["uuid"] in seen:
            continue
        seen.add(d["uuid"])
        if d.get("parentUuid") and d["parentUuid"] not in seen:
            d["parentUuid"] = last
            l = dumps(d)
        out.append(l)
        last = d["uuid"]
    return out


def dumps(d):
    return json.dumps(d, ensure_ascii=False, separators=(",", ":"))


def moves(from_cwd, to_cwd, from_home, to_home):
    m = [(from_cwd, to_cwd)]
    if from_cwd.startswith("/private"):
        m.append((from_cwd[len("/private"):], to_cwd))
    m.append((from_home, to_home))
    return sorted([x for x in m if x[0] != x[1]], key=lambda x: -len(x[0]))


def rewrite(text, mv):
    """rewrite() of fork.rs."""
    for a, b in mv:
        text = re.sub(re.escape(a) + r"(?![\w.-])", lambda _: b, text)
    return text


def rewrite_fields(v, mv):
    """The variant: every string of the parsed line but thinking blocks (whole) and base64 data."""
    if isinstance(v, str):
        return rewrite(v, mv)
    if isinstance(v, list):
        return [rewrite_fields(x, mv) for x in v]
    if isinstance(v, dict):
        if v.get("type") in ("thinking", "redacted_thinking", "base64"):
            return v
        return {rewrite(k, mv): rewrite_fields(x, mv) for k, x in v.items()}
    return v


def fork(src_text, mv, sid, paths="fields", ids="old", drop=()):
    """A fork's transcript. paths: text (today) | fields | none; ids: old (today) | new | link;
    drop: attachment types left out, their children chained to the line before."""
    out = []
    kept = [l for l in hub_lines(src_text) if not drop or (json.loads(l).get("attachment") or {}).get("type") not in drop]
    for l in rebuild(kept):
        if paths == "text":
            l = rewrite(l, mv)
        d = json.loads(l)
        if paths == "fields":
            d = rewrite_fields(d, mv)
        if ids != "old":
            if ids == "link":
                d["forkedFrom"] = {"sessionId": d["sessionId"], "messageUuid": d["uuid"]}
            d["sessionId"] = sid
        out.append(l if paths != "fields" and ids == "old" else dumps(d))
    return "\n".join(out) + "\n"


def shape(text):
    """A transcript in short: for each line its type and content blocks."""
    out = []
    for l in text.splitlines():
        try:
            d = json.loads(l)
        except ValueError:
            out.append("?")
            continue
        m = d.get("message") if isinstance(d.get("message"), dict) else {}
        c = m.get("content")
        k = d.get("type", "?") + (":" + d["subtype"] if d.get("subtype") else "")
        if isinstance(c, str):
            k += "[text]"
        elif isinstance(c, list):
            k += "[" + ",".join(b.get("type", "?") + ("+text" if b.get("thinking") else "") for b in c) + "]"
        if d.get("attachment"):
            k += "/" + d["attachment"].get("type", "")
        out.append(k)
    return out


GIT = "git -c user.name=x -c user.email=x@x -c init.defaultBranch=main -c commit.gpgsign=false"


def project(p, cwd, note):
    """A directory for a session: a repository with a note."""
    r = p.sh(f"mkdir -p {cwd} && cd {cwd} && {GIT} init -q && echo {shlex.quote(note)} > note.txt && {GIT} add . && {GIT} commit -qm note")
    assert r.returncode == 0, r.stderr


def watch(p, cwd, sid, *args, every=0.05, **kw):
    """Runs a turn on this machine and keeps every state its transcript passes through."""
    import threading
    states, path = [], p.transcript(cwd, sid)
    result = {}
    t = threading.Thread(target=lambda: result.update(p.turn(cwd, *args, **kw)))
    t0 = time.time()
    t.start()
    while True:
        alive = t.is_alive()
        try:
            text = open(path).read()
        except FileNotFoundError:
            text = ""
        if text and (not states or states[-1][1] != text):
            states.append((round(time.time() - t0, 2), text))
        if not alive:
            return result, states
        time.sleep(every)
