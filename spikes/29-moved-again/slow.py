#!/usr/bin/env python3
"""slow.py <saarthi-node> <saarthi-hub> <MB/s> [sessions of 1 MB]: everything is sent again to a new hub through a proxy that lets so much
through, while one session goes on. Says how long each of its lines took to be at the hub, in seconds. Loopback, a directory of its own."""
import json, os, shutil, signal, socket, sqlite3, subprocess, sys, tempfile, threading, time

NODE, HUB, RATE, MANY = sys.argv[1], sys.argv[2], float(sys.argv[3]) * 1e6, int((sys.argv + ["80"])[4])
D = tempfile.mkdtemp(prefix="sl", dir="/tmp"); os.chdir(D)
env = {"PATH": os.environ["PATH"], "HOME": D, "XDG_RUNTIME_DIR": D, "RUST_LOG": "info"}
P = "claude/projects/-w"
for d in [P, "claude/sessions", "state"]: os.makedirs(d)
open("nodes", "w").write("mac t-node\n"); open("clients", "w").write("c t-client\n"); open("token", "w").write("t-node")
free = lambda: (lambda s: (s.bind(("127.0.0.1", 0)), s.getsockname()[1], s.close())[1])(socket.socket())
hub, slow, hook = free(), free(), free()


def pump(a, b, rate):
    try:
        while (data := a.recv(16384)):
            if rate: time.sleep(len(data) / rate)
            b.sendall(data)
    except OSError: pass
    for s in (a, b):
        try: s.shutdown(socket.SHUT_RDWR)
        except OSError: pass


def proxy():
    srv = socket.socket(); srv.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 65536); srv.bind(("127.0.0.1", slow)); srv.listen()
    while True:
        a, _ = srv.accept(); b = socket.create_connection(("127.0.0.1", hub))
        threading.Thread(target=pump, args=(a, b, RATE), daemon=True).start(); threading.Thread(target=pump, args=(b, a, 0), daemon=True).start()


def write(id, n, size=0):
    with open(f"{P}/{id}.jsonl", "a") as f:
        for _ in range(n):
            u = f"{id}-{count.setdefault(id, 0)}"; count[id] += 1
            f.write(json.dumps({"type": "user", "uuid": u, "sessionId": id, "cwd": "/w", "message": {"content": "x" * size}}) + "\n")
    return u


count, ps = {}, []
try:
    for i in range(MANY): write(f"old{i}", 200, 5000)
    write("live", 20, 100)
    alive = subprocess.Popen(["sleep", "9999"]); ps.append(alive)
    json.dump({"pid": alive.pid, "sessionId": "live", "cwd": "/w", "startedAt": int(time.time() * 1000), "status": "busy"}, open(f"claude/sessions/{alive.pid}.json", "w"))
    # Marks that cannot be read: all is sent again.
    open("state/transcripts.json", "w").close()
    past = time.time() - 60
    for f in os.listdir(P): os.utime(f"{P}/{f}", None)
    run = lambda n, *c: ps.append(subprocess.Popen(c, env=env, stdout=open(n, "w"), stderr=subprocess.STDOUT))
    run("hub.log", HUB, "--listen", f"127.0.0.1:{hub}", "--db", "hub.db", "--node-tokens", "nodes", "--client-tokens", "clients")
    time.sleep(1.5); threading.Thread(target=proxy, daemon=True).start()
    run("node.log", NODE, "serve", "--hook-addr", f"127.0.0.1:{hook}", "--claude-dir", f"{D}/claude", "--claude-json", f"{D}/c.json", "--hub", f"http://127.0.0.1:{slow}",
        "--token-file", "token", "--name", "mac", "--state-dir", f"{D}/state", "--wrapper-socket", f"{D}/w.sock", "--shells-socket", f"{D}/s.sock", "--transcript-poll-ms", "100")
    db = lambda q: sqlite3.connect("file:hub.db?mode=ro", uri=True).execute(q).fetchall()
    began, sent, took, last, rss = time.time(), {}, {}, 0, 0
    while True:
        time.sleep(.1); now = time.time()
        rss = max(rss, int(subprocess.run(["ps", "-o", "rss=", "-p", str(ps[2].pid)], capture_output=True, text=True).stdout or 0) // 1024)
        if now - last > 3 and len(sent) < 60: last = now; sent[write("live", 1, 100)] = now
        try: rows = db("select name from records where kind = 1 and name like 'live-%'"); n = db("select count(*) from records")[0][0]
        except sqlite3.Error: continue
        for (u,) in rows:
            if u in sent and u not in took: took[u] = now - sent[u]
        if n >= sum(count.values()): break
    all_ = [round(took[u], 1) for u in sent if u in took]
    print(f"node {rss} MB at most; {RATE/1e6} MB/s, {MANY} MB sent again in {time.time() - began:.0f} s; {len(all_)} lines of the running session took: median {sorted(all_)[len(all_)//2]}, most {max(all_)}: {all_}")
finally:
    for p in ps: p.kill()
    shutil.rmtree(D)
