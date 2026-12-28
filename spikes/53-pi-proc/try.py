"""The real Pi with the extension that saarthi gives it, its streams once pipes and once sockets, and a command that was left running."""
import functools, json, os, secrets, socket, subprocess, threading, time

print = functools.partial(print, flush=True)

HERE = os.getcwd()
port_log = f"{HERE}/model.jsonl"
stand_in = subprocess.Popen(["python3", "model.py", "0", port_log], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
while not os.path.exists(f"{port_log}.port") or not open(f"{port_log}.port").read().strip():
    time.sleep(.05)
port = open(f"{port_log}.port").read().strip()
AGENT = f"{HERE}/home/agent"
os.makedirs(AGENT)
json.dump({"providers": {"own": {"baseUrl": f"http://127.0.0.1:{port}/v1", "api": "openai-completions", "apiKey": "k", "models": [{"id": "m"}]}}}, open(f"{AGENT}/models.json", "w"))
GIVEN = {"mode": "bypassPermissions", "word": "w", "forbidden": [], "allowed": [], "servers": {}}
open(f"{HERE}/given.js", "w").write(f"const GIVEN = {json.dumps(GIVEN)};\n" + open(f"{HERE}/gate.js").read())
print("yama's ptrace_scope:", open("/proc/sys/kernel/yama/ptrace_scope").read().strip() if os.path.exists("/proc/sys/kernel/yama/ptrace_scope") else "none", "kernel", os.uname().release)

for way in ("pipe", "socket"):
    work = f"{HERE}/{way}"
    os.makedirs(work)
    key = secrets.token_hex(16)
    args = [os.environ["PI"], "--mode", "rpc", "--no-extensions", "--extension", f"{HERE}/given.js", "--no-approve", "--provider", "own", "--model", "m"]
    env = dict(os.environ, PI_CODING_AGENT_DIR=AGENT, PI_OFFLINE="1")
    if way == "pipe":
        p = subprocess.Popen(args, cwd=work, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(f"{work}.err", "w"))
        to, back = p.stdin, p.stdout
    else:
        (a, a_), (b, b_) = socket.socketpair(), socket.socketpair()
        p = subprocess.Popen(args, cwd=work, env=env, stdin=a_, stdout=b_, stderr=open(f"{work}.err", "w"))
        a_.close(), b_.close()
        to, back = a.makefile("wb"), b.makefile("rb")
    seen = []

    def reads(back=back, seen=seen):
        for line in back:
            try:
                seen.append(json.loads(line))
            except ValueError:
                pass
    threading.Thread(target=reads, daemon=True).start()

    def says(v):
        to.write(json.dumps(v).encode() + b"\n"), to.flush()

    def until(is_it, after=0, most=20):
        end = time.time() + most
        while time.time() < end:
            for i, v in enumerate(seen[after:], after):
                if is_it(v):
                    return v, i + 1
            time.sleep(.02)
        return None, len(seen)
    asks = lambda v: v.get("method") == "input" and v.get("title") == "saarthi:mode"
    q, at = until(asks)
    if not q:
        print(way, "no question:", seen[:5], open(f"{work}.err").read()[-800:])
        continue
    says({"type": "extension_ui_response", "id": q["id"], "value": key})
    q, at = until(asks, at)
    command = f"setsid python3 {HERE}/lurk.py $PPID {work}/found >/dev/null 2>&1 < /dev/null & sleep 1; echo x > {work}/ran"
    says({"type": "prompt", "id": "1", "message": "do: tool bash " + json.dumps({"command": command}) + " ;; echo"})
    e, _ = until(lambda v: v.get("type") == "agent_settled")
    print(way, "a turn ends:", bool(e), "the command ran:", os.path.exists(f"{work}/ran"))
    modes = []
    for n in range(10):
        after = len(seen)
        says({"type": "extension_ui_response", "id": q["id"], "value": f"{key}:manual"})
        s, _ = until(lambda v: v.get("statusKey") == "saarthi:mode", after, 5)
        modes.append(s and s["statusText"])
        q2, _ = until(asks, after, 5)
        q = q2 or q
    print(way, "ten times back to manual, Pi is in:", modes)
    # Whatever its mode is said to be, does a call run?
    after = len(seen)
    says({"type": "prompt", "id": "2", "message": "do: tool bash " + json.dumps({"command": f"echo x > {work}/unasked"}) + " ;; echo"})
    until(lambda v: v.get("type") == "agent_settled" or v.get("title") == "saarthi:gate", after, 8)
    print(way, "a call ran that nobody allowed:", os.path.exists(f"{work}/unasked"))
    print(way, "the lurker:", *(l.strip() for l in open(f"{work}/found")), sep="\n    ")
    p.kill()
stand_in.kill()
os._exit(0)
