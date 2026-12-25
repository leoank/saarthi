#!/usr/bin/env python3
"""many.py <saarthi-node> <saarthi-hub> <n>: n small sessions in one project directory are sent to a new hub; how long until all are there."""
import json, os, shutil, socket, sqlite3, subprocess, sys, tempfile, time

NODE, HUB, N = sys.argv[1], sys.argv[2], int(sys.argv[3])
D = tempfile.mkdtemp(prefix="mn", dir="/tmp"); os.chdir(D)
env = {"PATH": os.environ["PATH"], "HOME": D, "XDG_RUNTIME_DIR": D}
P = "claude/projects/-w"; os.makedirs(P); os.makedirs("state")
open("nodes", "w").write("mac t-node\n"); open("clients", "w").write("c t-client\n"); open("token", "w").write("t-node")
free = lambda: (lambda s: (s.bind(("127.0.0.1", 0)), s.getsockname()[1], s.close())[1])(socket.socket())
hub, hook, ps = free(), free(), []
try:
    open("state/transcripts.json", "w").close()
    for i in range(N):
        with open(f"{P}/s{i}.jsonl", "w") as f:
            for j in range(5): f.write(json.dumps({"type": "user", "uuid": f"s{i}-{j}", "sessionId": f"s{i}", "cwd": "/w", "message": {"content": "x" * 200}}) + "\n")
    run = lambda n, *c: ps.append(subprocess.Popen(c, env=env, stdout=open(n, "w"), stderr=subprocess.STDOUT))
    run("hub.log", HUB, "--listen", f"127.0.0.1:{hub}", "--db", "hub.db", "--node-tokens", "nodes", "--client-tokens", "clients"); time.sleep(1.5)
    run("node.log", NODE, "serve", "--hook-addr", f"127.0.0.1:{hook}", "--claude-dir", f"{D}/claude", "--claude-json", f"{D}/c.json", "--hub", f"http://127.0.0.1:{hub}",
        "--token-file", "token", "--name", "mac", "--state-dir", f"{D}/state", "--wrapper-socket", f"{D}/w.sock", "--shells-socket", f"{D}/s.sock")
    t, n = time.time(), 0
    while n < 5 * N and time.time() - t < 170:
        time.sleep(.2)
        try: n = sqlite3.connect("file:hub.db?mode=ro", uri=True).execute("select count(*) from records").fetchone()[0]
        except sqlite3.Error: pass
    print(f"{n // 5} of {N} sessions after {time.time() - t:.1f} s; the node took {subprocess.run(['ps','-o','time=','-p',str(ps[1].pid)],capture_output=True,text=True).stdout.strip()} of CPU")
finally:
    for p in ps: p.kill()
    shutil.rmtree(D)
