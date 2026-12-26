#!/usr/bin/env python3
"""size.py <0.30.1's saarthi-hub> <0.31's> <grpcurl> <folder with a large hub.db, nodes, clients, accounts>: how long the hub is away for a record of
that size, there, back and there again, with the releases' own programs, and what the first answers take."""
import json, os, signal, socket, sqlite3, subprocess, sys, time

OLD, NEW, GRPC, D = sys.argv[1:]
PROTO = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../crates/proto/proto")
with socket.socket() as s:
    s.bind(("127.0.0.1", 0)); AT = f"127.0.0.1:{s.getsockname()[1]}"
db, p = f"{D}/hub.db", None


def ask(call, body="{}"):
    files = [x for f in ("hub", "sessions", "stats", "nodes", "accounts") for x in ("-proto", f"saarthi/control/v2/{f}.proto")]
    since = time.time()
    r = subprocess.run([GRPC, "-plaintext", "-max-time", "300", "-max-msg-sz", "99999999", "-import-path", PROTO, *files, "-H", "authorization: Bearer t-ctl", "-d", body, AT, f"saarthi.control.v2.{call}"], capture_output=True, text=True)
    return time.time() - since if r.returncode == 0 else None


def start(bin):
    global p
    log = open(f"{D}/log", "a")
    since = time.time()
    p = subprocess.Popen([bin, "--listen", AT, "--db", db, "--node-tokens", f"{D}/nodes", "--client-tokens", f"{D}/clients", "--accounts", f"{D}/accounts"], env={"PATH": os.environ["PATH"], "HOME": D, "RUST_LOG": "info"}, stdout=log, stderr=log)
    while True:
        try:
            socket.create_connection(AT.split(":"), 1).close(); break
        except OSError:
            if p.poll() is not None:
                sys.exit(open(f"{D}/log").read()[-800:])
            time.sleep(.01)
    return time.time() - since


def stop():
    since = time.time(); p.send_signal(signal.SIGTERM); p.wait(); return time.time() - since


def change(what, bin, between=None):
    s = stop(); b = time.time(); between and between(); b = time.time() - b; up = start(bin)
    took = {"a list": ask("Sessions/List", '{"limit": 200}'), "statistics": ask("Stats/Query", '{"group_by": "GROUP_BY_ACCOUNT"}'), "a search": ask("Sessions/List", '{"filter": {"text": "first"}}')}
    rss = int(subprocess.run(["ps", "-o", "rss=", "-p", str(p.pid)], capture_output=True, text=True).stdout) / 1024
    print(f"{what}: {s + b + up:.2f} s away (stop {s:.2f}, by hand {b:.2f}, start {up:.2f}); then " + ", ".join(f"{c} {t:.2f}" for c, t in took.items() if t) + f" s; {rss:.0f} MB", flush=True)


def back():
    c = sqlite3.connect(db); c.execute("DELETE FROM _sqlx_migrations WHERE version > 1"); c.commit(); c.close()


def drops():
    c = sqlite3.connect(db)
    for t in ["quotas", "spent", "spenders", "refused"]:
        c.execute(f"DROP TABLE {t}")
    c.commit(); c.close()


print(f"{os.path.getsize(db) / 1e9:.2f} GB")
print(f"0.30.1 as it is: up in {start(OLD):.2f} s; " + ", ".join(f"{t:.2f}" for t in (ask("Sessions/List", '{"limit": 200}'), ask("Stats/Query", '{"group_by": "GROUP_BY_ACCOUNT"}'))))
change("0.31", NEW); change("back at 0.30.1", OLD, back); change("0.31 again", NEW, drops); change("a start of 0.31 alone", NEW)
stop()
print("errors:", [l.split("Z", 1)[-1][:200] for l in open(f"{D}/log") if "ERROR" in l or " WARN" in l][:5])
