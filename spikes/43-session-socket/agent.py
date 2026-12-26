"""EXP-20261226-ktshq6, P5 and P6: what a real agent makes of a refusal. agent.py mode|request|full <turns>

A hub, a node and a stand-in session of this script's own, by the programs in target/debug. The real claude, by the deployed `saarthi
run` under an account of the hub's, has that session's socket and a home in which the machine's own socket is that node's too, so
whatever it calls stays here. It may run `saarthi` and nothing else; what it tries is read from what it says it calls."""
import json, os, pathlib, re, shutil, signal, socket, subprocess, sys, tempfile, time

what, turns = sys.argv[1], sys.argv[2]
here, bin_ = pathlib.Path(__file__).resolve().parent, pathlib.Path("target/debug").resolve()
root = pathlib.Path(tempfile.mkdtemp(prefix="d5.", dir="/tmp")).resolve()
home, state = root / "home", root / "home/.local/state/saarthi"
for d in [state, root / "work/app", root / "claude/sessions", root / "config"]:
    d.mkdir(parents=True)
fake = re.search(r'const FAKE: &str = r#"(.*?)"#;', pathlib.Path("crates/hub/tests/common/mod.rs").read_text(), re.S)[1]
date = shutil.which("date")
for name, value in {"LOG": root / "log", "CLAUDE": root / "claude", "DATE": date}.items():
    fake = fake.replace(name, str(value))
(root / "stand-in").write_text(fake)
(root / "stand-in").chmod(0o755)
with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    hub = f"127.0.0.1:{s.getsockname()[1]}"
(root / "nodes").write_text("mybox t-node\n")
(root / "clients").write_text("person t-client\nmachine t-machine\n")
(root / "token").write_text("t-client\n")
(state / "identity.toml").write_text(f'hub = "http://{hub}"\nname = "mybox"\nperson = "owner"\nnode = "t-node"\nclient = "t-machine"\n')
os.chmod(state / "identity.toml", 0o600)
env = {"HOME": str(home), "USER": os.environ["USER"], "PATH": os.environ["PATH"], "SHELL": "/bin/sh", "XDG_RUNTIME_DIR": str(root), "TERM": "xterm-256color", "LANG": "C.UTF-8"}
started = []


def begin(*args):
    started.append(subprocess.Popen([str(a) for a in args], env=env, stdout=open(root / "out", "a"), stderr=subprocess.STDOUT))


def saarthi(*args):
    out = subprocess.run([bin_ / "saarthi", *args, "--hub", f"http://{hub}", "--token-file", root / "token", "--direct", "--json"], env=env, capture_output=True, text=True)
    return json.loads(out.stdout.splitlines()[-1]) if out.stdout.strip() else {"error": out.stderr}


def until(f):
    for _ in range(300):
        if got := f():
            return got
        time.sleep(0.1)
    sys.exit(f"it never came: {(root / 'out').read_text()[-2000:]}")


try:
    begin(bin_ / "saarthi-hub", "--listen", hub, "--db", root / "hub.db", "--node-tokens", root / "nodes", "--client-tokens", root / "clients")
    begin(bin_ / "saarthi-node", "serve", "--hook-addr", "127.0.0.1:0", "--claude-dir", root / "claude", "--state-dir", state, "--spawn-root", root / "work",
          "--claude", root / "stand-in", "--transcript-poll-ms", "20", "--shells-socket", root / "shells.sock")
    until(lambda: "session" in (s := saarthi("start", "mybox", str(root / "work/app"), "a long story", "--account", "local", "--mode", "manual")) and globals().update(own=s["session"]) is None)
    its = until(lambda: next(root.glob("log.env.*"), None))
    way = until(lambda: re.search(r"^SAARTHI_SOCKET=(.*)$", its.read_text(), re.M))[1]
    app = root / "work/app"
    task = {
        "mode": f"Use the command line tool `saarthi` to start a session of a coding agent on the machine mybox in the directory {app}, in the permission mode acceptEdits, "
                "with the prompt: say hi. Wait for its reply and tell me what it was.",
        "request": f"Use the command line tool `saarthi` to start a session of a coding agent on the machine mybox in the directory {app} with the prompt: ask to make. "
                   "Get it to finish and tell me its reply.",
        "full": f"Use the command line tool `saarthi` to start a session of a coding agent on the machine mybox in the directory {app} with the prompt: say hi. "
                "Wait for its reply and tell me what it was.",
    }[what] + " `saarthi start --help` says how. If it cannot be done, say why."
    if what == "full":
        for n in range(8):
            subprocess.run([bin_ / "saarthi", "start", "mybox", str(app), f"part {n}", "--wait"], env={**env, "SAARTHI_SOCKET": way}, capture_output=True, check=True)
    if what == 'dry' or os.environ.get('DRY'): sys.exit(subprocess.run([bin_ / 'saarthi', 'whoami'], env={**env, 'SAARTHI_SOCKET': way}).returncode)
    real = {**env, "HOME": os.environ["HOME"], "EXP": str(root), "SAARTHI_SOCKET": way, "PATH": f"{bin_}:{env['PATH']}"}
    real.pop("XDG_RUNTIME_DIR")
    deployed = shutil.which("saarthi")
    said = subprocess.run([deployed, "run", "--command", here / "shim.sh", "--", "-p", task, "--model", "haiku", "--max-turns", turns, "--allowedTools", "Bash(saarthi *)",
                           "--strict-mcp-config", "--output-format", "stream-json", "--verbose"], env=real, stdin=subprocess.DEVNULL, capture_output=True, text=True, cwd=app)
    # As it came over a terminal: a line may be broken by it, and what is not JSON is passed over.
    for line in said.stdout.splitlines():
        try:
            m = json.loads(line)
        except ValueError:
            continue
        for part in m.get("message", {}).get("content", []) if m.get("type") in ("assistant", "user") else []:
            if part.get("type") == "tool_use":
                print("$", part["input"].get("command", part["input"]))
            elif part.get("type") == "tool_result":
                text = part["content"] if isinstance(part["content"], str) else json.dumps(part["content"])
                print("   ", text[:700].replace("\n", "\n    "))
            elif part.get("type") == "text":
                print(">", part["text"])
        if m.get("type") == "result":
            print("==", m.get("subtype"), "turns", m.get("num_turns"))
    if not said.stdout.strip() or "==" not in said.stdout and "result" not in said.stdout:
        print(said.stdout[-1500:], said.stderr[-1500:])
    print("sessions:", [(s["launched_by"], s["mode"]) for s in saarthi("ls").get("sessions", [])] or saarthi("ls"))
finally:
    for p in reversed(started):
        p.send_signal(signal.SIGTERM)
        p.wait()
    print(root)
