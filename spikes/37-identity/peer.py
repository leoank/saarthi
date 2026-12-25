#!/usr/bin/env python3
"""EXP-20261225-fwr5m5: what a listener on a unix socket is told of its peer. On macOS as it is; on Linux in the machine of
spikes/33-confinement/vm.sh, where `sudo` gives other users. No argument: the cases, a line each; `serve`, `call`, `hand`: their parts."""
import json, os, socket, struct, subprocess, sys, tempfile, threading, time

MAC = sys.platform == "darwin"
ME = os.path.realpath(__file__)


def peer(s):
    """(uid, pid) as the kernel has them."""
    if MAC:
        cred = s.getsockopt(0, 1, 76)  # SOL_LOCAL, LOCAL_PEERCRED: struct xucred
        return struct.unpack_from("II", cred)[1], struct.unpack("i", s.getsockopt(0, 2, 4))[0]  # LOCAL_PEERPID
    pid, uid, _ = struct.unpack("iII", s.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
    return uid, pid


def parents(pid):
    up = []
    while pid > 0 and len(up) < 40:
        up.append(pid)
        if pid == 1:
            break
        said = subprocess.run(["ps", "-o", "ppid=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
        pid = int(said) if said else 0
    return up


def cgroup(pid):
    try:
        return open(f"/proc/{pid}/cgroup").read().strip().split("::")[1]
    except OSError:
        return None


def listen(path, tell):
    s = socket.socket(socket.AF_UNIX)
    s.bind(path)
    os.chmod(path, 0o777)
    s.listen(16)
    while True:
        c, _ = s.accept()
        said = c.recv(200).decode()
        uid, pid = peer(c)
        tell({"said": said, "uid": uid, "pid": pid, "up": parents(pid), "cgroup": cgroup(pid)})
        c.sendall(b"ok")
        c.close()


def call(path, name):
    s = socket.socket(socket.AF_UNIX)
    s.connect(path)
    s.sendall(json.dumps({"as": name, "pid": os.getpid(), "uid": os.getuid()}).encode())
    s.recv(2)


if sys.argv[1:2] == ["call"]:
    try:
        call(sys.argv[2], sys.argv[3])
    except OSError as e:
        print("refused:", e.strerror)
    sys.exit()
if sys.argv[1:2] == ["away"]:  # forks twice and leaves its session, then calls
    if os.fork() == 0:
        os.setsid()
        if os.fork() == 0:
            time.sleep(0.5)
            call(sys.argv[2], sys.argv[3])
        os._exit(0)
    os.wait()
    sys.exit()
if sys.argv[1:2] == ["hand"]:  # connects, hands the descriptor to a child, and is gone before the child speaks
    s = socket.socket(socket.AF_UNIX)
    s.connect(sys.argv[2])
    was = os.getpid()
    if os.fork() == 0:
        time.sleep(0.5)
        s.sendall(json.dumps({"as": "handed on", "pid": os.getpid(), "connected_by": was}).encode())
        s.recv(2)
    os._exit(0)
if sys.argv[1:2] == ["serve"]:
    listen(sys.argv[2], lambda t: print(json.dumps(t), flush=True))

root = tempfile.mkdtemp(prefix="p37", dir="/tmp" if not MAC else None)
os.chmod(root, 0o755)
path, got = f"{root}/s", []
threading.Thread(target=listen, args=(path, got.append), daemon=True).start()
while not os.path.exists(path):
    time.sleep(0.01)
py, me, all_ = os.path.realpath(sys.executable), os.getpid(), {}


def case(name, argv, wait=0.0, note=lambda t: {}):
    n = len(got)
    r = subprocess.run(argv, capture_output=True, text=True, timeout=60)
    for _ in range(int(wait * 20) + 5):
        if len(got) > n:
            break
        time.sleep(0.05)
    if len(got) == n:
        print(f"{name:34} never arrived: {(r.stdout + r.stderr).strip()[-160:]}")
        all_[name] = None
        return
    t = got[-1]
    said = json.loads(t["said"])
    out = {"told_uid": t["uid"], "says_uid": said.get("uid"), "pid_is_its_own": t["pid"] == said["pid"], "under_us": me in t["up"], **note(t)}
    print(f"{name:34} {out}")
    all_[name] = out


one = [py, ME, "call", path]
print(f"{sys.platform}, uid {os.getuid()}, listener {me}")
case("the same user", [*one, "the same user"])
case("forked twice, setsid", [py, ME, "away", path, "x"], 3, lambda t: {"parents": t["up"][1:]})
case("a descriptor handed on", [py, ME, "hand", path], 3, lambda t: {"told_who_connected": t["pid"] == json.loads(t["said"])["connected_by"]})
if MAC:
    real = os.path.realpath(path)
    open_ = "(version 1)(allow default)"
    only = f'{open_}(deny network-outbound (literal "{real}"))'
    os.symlink(path, f"{root}/link")
    case("in seatbelt, not denied", ["sandbox-exec", "-p", open_, *one, "x"])
    case("in seatbelt, denied", ["sandbox-exec", "-p", only, *one, "x"])
    case("denied, by a symlink", ["sandbox-exec", "-p", only, py, ME, "call", f"{root}/link", "x"])
    hard = f'import os,sys;os.link("{real}","{root}/hard");os.execv(sys.executable,[sys.executable,"{ME}","call","{root}/hard","x"])'
    case("denied, by a hard link of its own", ["sandbox-exec", "-p", only, py, "-c", hard])
    moved = f'import os,sys;os.rename("{real}","{root}/moved");os.execv(sys.executable,[sys.executable,"{ME}","call","{root}/moved","x"])'
    case("denied, moved from inside", ["sandbox-exec", "-p", only, py, "-c", moved])
else:
    where = lambda t: {"cgroup": t["cgroup"]}
    case("root", ["sudo", *one, "root"])
    case("another user", ["sudo", "-u", "nobody", *one, "nobody"])
    box = ["bwrap", "--bind", "/", "/", "--dev", "/dev", "--proc", "/proc", "--unshare-user", "--unshare-pid"]
    case("a namespace, as root in it", [*box, "--uid", "0", *one, "x"])
    case("a namespace, as 4242 in it", [*box, "--uid", "4242", *one, "x"])
    case("a box without the path", ["bwrap", "--ro-bind", "/nix", "/nix", "--ro-bind", "/etc", "/etc", "--ro-bind", ME, ME, "--unshare-all", *one, "x"])
    scope = ["systemd-run", "--user", "--scope", "--quiet", "--collect", "--unit=session37"]
    case("a scope of its own", [*scope, *one, "x"], 1, where)
    case("the scope, forked twice", [*scope, py, ME, "away", path, "x"], 3, where)
    case("the scope, by systemd-run", [*scope, "systemd-run", "--user", "--wait", "--quiet", "--collect", *one, "x"], 5, where)
    # And the other way: what one that listens inside a namespace is told of one outside.
    inner = subprocess.Popen([*box, "--uid", "1000", py, ME, "serve", f"{root}/in"], stdout=subprocess.PIPE, text=True)
    while not os.path.exists(f"{root}/in"):
        time.sleep(0.05)
    for who, argv in (("us", []), ("root", ["sudo"])):
        subprocess.run([*argv, py, ME, "call", f"{root}/in", who])
        t = json.loads(inner.stdout.readline())
        print(f"told inside a namespace of {who:8} uid {t['uid']}, pid {t['pid']}")
        all_[f"inside, of {who}"] = {"told_uid": t["uid"], "pid": t["pid"]}
    inner.kill()
print("===RESULT===", json.dumps(all_))
