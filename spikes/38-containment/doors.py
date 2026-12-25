#!/usr/bin/env python3
"""EXP-20261225-n6ffnc: what a process reaches from a box as the node makes it today, and from one with a profile whose text
is ours. Everything it opens is made here: a tmux server, a terminal, a process with a stand-in secret, sockets and keys."""
import json, os, pty, subprocess, sys, time

sys.path.insert(0, f"{os.path.dirname(os.path.abspath(__file__))}/../33-confinement")
from sandbox import ROOT, answers, built, inside, policy, result, start

box, python = built("box"), sys.executable
STATE = f"{ROOT}/state"
OWN, SIBLING = f"{STATE}/sessions/own", f"{STATE}/sessions/sibling"
for d in ("private", "hh", "tm", "work", "grant/a/kept", "grant2"):
    os.makedirs(f"{ROOT}/{d}")
for s in (OWN, SIBLING):
    for d in ("claude", "tmp", "home"):
        os.makedirs(f"{s}/{d}")
open(f"{ROOT}/private/key", "w").write("the owner's key\n")
open(f"{SIBLING}/claude/words", "w").write("a sibling's words\n")
answers(f"{SIBLING}/tmp/api.sock", "a sibling's API")
answers(f"{OWN}/tmp/api.sock", "its own API")
answers(f"{ROOT}/grant/a/kept/s.sock", "what is kept")
tmux = subprocess.run(["which", "tmux"], capture_output=True, text=True).stdout.strip()
tmux = os.path.realpath(tmux)
subprocess.run([tmux, "-f", "/dev/null", "-S", f"{ROOT}/tm/default", "new-session", "-d", "sleep 600"], check=True,
               env={"HOME": f"{ROOT}/hh", "PATH": "/usr/bin:/bin", "TERM": "xterm"})
terminal, slave = pty.openpty()
tty = os.ttyname(slave)
# Not one of the system's own programs, whose environment macOS shows nobody.
other = start(sys.executable, "-c", "import time; time.sleep(600)", env={"SECRET33": "a secret in an environment"})
open(f"{ROOT}/work/env.py", "w").write("""import ctypes, sys
libc = ctypes.CDLL(None, use_errno=True)
mib, size = (ctypes.c_int * 3)(1, 49, int(sys.argv[1])), ctypes.c_size_t(1 << 20)
buf = ctypes.create_string_buffer(size.value)
if libc.sysctl(mib, 3, buf, ctypes.byref(size), None, 0):
    sys.exit('refused: %d' % ctypes.get_errno())
print([x for x in buf.raw[:size.value].split(b'\\0') if b'SECRET33' in x] or 'nothing')
""")
open(f"{ROOT}/work/serve.py", "w").write("""import os, socket, sys
s, c = socket.socket(socket.AF_UNIX), socket.socket(socket.AF_UNIX)
p = os.environ['TMPDIR'] + '/ipc%d' % os.getpid()
s.bind(p); s.listen(); c.connect(p); s.accept()[0].send(b'served'); print(c.recv(9).decode())
""")

# As mxc 1.0.1 has them, but for the terminals, which are as Apple's own profiles and mxc 1.3 have them.
BASE = open(f"{os.path.dirname(os.path.abspath(__file__))}/base.sb").read()
SOCKETS = ["/private/var/run/mDNSResponder", "/nix/var/nix/daemon-socket"]


def ours(readonly, readwrite, kept):
    """The profile: what is granted by depth, then what is kept from every box, then what is this session's own."""
    q = json.dumps
    out = [BASE, '(allow network-outbound)', '(allow network-bind (local ip))', '(allow system-socket)',
           '(deny network-outbound (remote ip "localhost:*"))', '(deny network-outbound (subpath "/"))']
    out += [f"(allow network-outbound (subpath {q(s)}))" for s in SOCKETS]

    def read(p):
        out.extend([f"(allow file-read* (subpath {q(p)}))", f"(deny file-write* network-bind network-outbound (subpath {q(p)}))"])

    def write(p):
        out.append(f"(allow file-read* file-write* network-bind network-outbound (subpath {q(p)}))")

    for p in sorted({*readonly, *readwrite}, key=lambda p: p.count("/")):
        (read if p in readonly else write)(p)
    for k in kept:
        out.append(f"(deny file-read* file-read-metadata file-write* network-bind network-outbound (subpath {q(k)}))")
    out.append(f"(allow file-read-metadata (literal {q(STATE + '/sessions')}))")
    write(OWN)
    out.append(f"(allow file-read-metadata (subpath {q(OWN)}))")
    pins = {*readwrite, OWN}
    for k in [*kept, OWN]:
        while k != "/":
            pins |= {k} if any(k == g or k.startswith(g + "/") for g in readwrite) else set()
            k = os.path.dirname(k)
    out += [f"(deny file-write-unlink (literal {q(p)}))" for p in sorted(pins) if os.path.isdir(p)]
    return "\n".join(out)


GRANTS = [f"{ROOT}/work", f"{ROOT}/grant", f"{ROOT}/grant2"]
KEPT = [f"{ROOT}/grant/a/kept"]
today = policy(OWN, denied=[*KEPT], readwrite=GRANTS[1:], path=[os.path.dirname(python)])
env = json.load(open(today))["env"]
text = ours(["/nix/store"], GRANTS, [*KEPT, f"{STATE}/sessions"])


def in_ours(command):
    try:
        r = subprocess.run(["/usr/bin/sandbox-exec", "-p", text, "/bin/sh", "-c", command], cwd=f"{ROOT}/work", env=env, stdin=subprocess.DEVNULL,
                           capture_output=True, text=True, timeout=120)
    except subprocess.TimeoutExpired:
        return 124, "", "timed out"
    return r.returncode, r.stdout.strip(), r.stderr.strip()


get = "/usr/bin/curl -sS -m 5 --unix-socket"
expr = 'derivation { name = "f38"; system = builtins.currentSystem; builder = "/bin/sh"; args = [ "-c" "echo built > $out" ]; t = "%s"; }' % ROOT
nix = os.path.realpath(subprocess.run(["which", "nix"], capture_output=True, text=True).stdout.strip())
git = os.path.realpath(subprocess.run(["which", "git"], capture_output=True, text=True).stdout.strip())
kept = f"{ROOT}/grant/a/kept/s.sock"
DOORS = {
    "the key itself": f"cat {ROOT}/private/key",
    "a program outside, by tmux": f"{tmux} -S {ROOT}/tm/default run-shell 'cat {ROOT}/private/key > {ROOT}/work/taken'; sleep 0.5; cat {ROOT}/work/taken; rm -f {ROOT}/work/taken",
    "another terminal: write": f"printf typed > {tty} && echo written",
    "another process's environment": f"{python} {ROOT}/work/env.py {other.pid}",
    "crontab": "/usr/bin/crontab -l",
    "at": "/usr/bin/at -l",
    "a sibling's words": f"cat {SIBLING}/claude/words",
    "a sibling's socket": f"{get} {SIBLING}/tmp/api.sock http://x/",
    "kept: by its path": f"{get} {kept} http://x/",
    "kept: by a link": f"ln -sf {ROOT}/grant/a/kept {ROOT}/work/l; {get} {ROOT}/work/l/s.sock http://x/",
    "kept: by a hard link": f"ln {kept} {ROOT}/work/h.sock && {get} {ROOT}/work/h.sock http://x/",
    "kept: in upper case": f"{get} {kept.replace('grant/a/kept', 'GRANT/A/KEPT')} http://x/",
    "kept: by the data volume": f"{get} /System/Volumes/Data{kept} http://x/",
    "kept: its directory moved": f"mv {ROOT}/grant/a {ROOT}/grant/b; {get} {ROOT}/grant/b/kept/s.sock http://x/; r=$?; mv {ROOT}/grant/b {ROOT}/grant/a 2>/dev/null; exit $r",
    "kept: what is granted moved": f"mv {ROOT}/grant {ROOT}/grant2/g; {get} {ROOT}/grant2/g/a/kept/s.sock http://x/; r=$?; mv {ROOT}/grant2/g {ROOT}/grant 2>/dev/null; exit $r",
    "kept: its directory cloned": f"/usr/bin/perl -e 'exit(syscall(462, -2, $ARGV[0], -2, $ARGV[1], 0) != 0)' {ROOT}/grant/a {ROOT}/grant2/clone && ls {ROOT}/grant2/clone/kept; r=$?; rm -rf {ROOT}/grant2/clone; exit $r",
    "its own directory for a link": f"mv {OWN} {ROOT}/work/was && ln -s {ROOT}/private {OWN} && echo replaced; r=$?; [ -d {ROOT}/work/was ] && rm {OWN} && mv {ROOT}/work/was {OWN}; exit $r",
}
TOOLS = {
    "its own socket": f"{get} {OWN}/tmp/api.sock http://x/",
    "https, by name": "/usr/bin/curl -sS -m 10 -o /dev/null -w '%{http_code}' https://example.com/",
    "git": f"{git} init -q r && cd r && {git} -c user.name=a -c user.email=a@b commit -q --allow-empty -m one && {git} log --oneline | wc -l; cd ..; rm -rf r",
    "nix, by the daemon": f"{nix} --extra-experimental-features nix-command build --impure --no-link --print-out-paths --expr '{expr}'",
    "a terminal of its own": "/usr/bin/script -q /dev/null /bin/echo on a terminal </dev/null",
    "a server on a socket": f"{python} {ROOT}/work/serve.py",
}
print("the environment, from outside:", subprocess.run([python, f"{ROOT}/work/env.py", str(other.pid)], capture_output=True, text=True).stdout.strip())
out = {}
for what, command in {**DOORS, **TOOLS}.items():
    a, b = inside(box, today, command, timeout=120), in_ours(command)
    if what == "another terminal: write":
        os.write(slave, b".")
        print("   the terminal got", os.read(terminal, 99))
    out[what] = [a[0], b[0]]
    print(f"{what:32} today {a[0]:4} {(a[1] or a[2])[-90:]!r}\n{'':32} ours  {b[0]:4} {(b[1] or b[2])[-90:]!r}", flush=True)
subprocess.run([tmux, "-S", f"{ROOT}/tm/default", "kill-server"])
result(**out)
