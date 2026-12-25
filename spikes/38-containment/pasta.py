#!/usr/bin/env python3
"""EXP-20261225-n6fpkk, in the machine `one` of pasta.nix: a bwrap started with an empty network namespace and held, then
joined by pasta from beside."""
import fcntl, http.server, json, os, signal, socketserver, subprocess, sys, threading, time

NS_GET_USERNS = 0xB701
HOME = os.path.expanduser("~")
TWO = open("/etc/two").read().strip()
open(f"{HOME}/resolv.conf", "w").write("nameserver 169.254.1.1\n")


def box(command, network=True, env=()):
    """Its process, once the command may run, and how long the network took."""
    began = time.time()
    (info, told), (held, go) = os.pipe(), os.pipe()
    args = ["--unshare-user", "--unshare-pid", "--unshare-ipc", "--unshare-uts", "--unshare-cgroup-try", "--unshare-net", "--die-with-parent",
            "--new-session", "--clearenv", "--setenv", "PATH", "/run/current-system/sw/bin", *[x for k, v in env for x in ("--setenv", k, v)],
            "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--ro-bind", "/nix/store", "/nix/store", "--ro-bind", "/etc", "/etc",
            "--ro-bind", "/run/current-system", "/run/current-system", "--ro-bind", "/bin", "/bin",
            "--ro-bind", f"{HOME}/resolv.conf", os.path.realpath("/etc/resolv.conf"), "--info-fd", str(told), "--block-fd", str(held)]
    given = os.memfd_create("args", 0)
    os.write(given, b"\0".join(a.encode() for a in args) + b"\0"), os.lseek(given, 0, 0)
    p = subprocess.Popen(["bwrap", "--args", str(given), "--", "/bin/sh", "-c", command], pass_fds=(told, held, given), stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, text=True)
    os.close(told), os.close(held)
    said = b""
    while b"}" not in said:
        more = os.read(info, 4096)
        if not more:
            return p, "no box", None
        said += more
    pid = json.loads(said)["child-pid"]
    why = ""
    if network:
        net = os.open(f"/proc/{pid}/ns/net", os.O_RDONLY)
        owner = fcntl.ioctl(net, NS_GET_USERNS)
        same = os.readlink(f"/proc/self/fd/{owner}") == os.readlink(f"/proc/{pid}/ns/user")
        r = subprocess.run(["pasta", "--quiet", "--config-net", "-t", "none", "-u", "none", "-T", "none", "-U", "none", "--map-host-loopback", "none",
                            "--dns-forward", "169.254.1.1", "--userns", f"/proc/{os.getpid()}/fd/{owner}", "--netns", f"/proc/{pid}/ns/net"],
                           capture_output=True, text=True)
        why = f"pasta {r.returncode} {(r.stdout + r.stderr).strip()[-300:]} owner is the program's: {same}"
        os.close(net), os.close(owner)
    os.write(go, b"1"), os.close(go)
    return p, f"{why} {(time.time() - began) * 1000:.0f} ms", pid


def there(name):
    return subprocess.run(["pgrep", "-c", "-u", "1000", "-f", name], capture_output=True, text=True).stdout.strip()


def gone(what):
    began = time.time()
    while time.time() - began < 20:
        if there("^pasta") == "0" and there("^sleep 77") == "0":
            return f"{what}: pasta and the box gone after {time.time() - began:.1f} s"
        time.sleep(0.05)
    return f"{what}: STILL THERE pasta {there('^pasta')} box {there('^sleep 77')}"


class Says(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200), self.end_headers(), self.wfile.write(b"this machine")

    address_string = lambda self: "x"
    log_message = lambda *_: None


if sys.argv[1] == "refused":
    p, why, _ = box("echo it ran")
    print("no user namespaces:", why, p.wait(), p.stdout.read())
    sys.exit()
if sys.argv[1] == "leave":  # one that starts a box and is killed
    p, why, _ = box("sleep 77")
    print("up", flush=True)
    time.sleep(99)
web = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Says)
threading.Thread(target=web.serve_forever, daemon=True).start()
unix = socketserver.ThreadingUnixStreamServer("\0abstract38", Says)
threading.Thread(target=unix.serve_forever, daemon=True).start()
get = "curl -sS -m 5"
for what, command in {
    "another host": f"{get} http://{TWO}/said", "by name": f"{get} http://by.name/said",
    "this machine's loopback": f"{get} http://127.0.0.1:{web.server_port}/",
    "by the gateway": f"{get} http://$(ip route | sed -n 's/^default via \\([^ ]*\\).*/\\1/p'):{web.server_port}/",
    "an abstract socket": f"{get} --abstract-unix-socket abstract38 http://x/",
    "a server of its own": "python3 -m http.server 8000 >/dev/null 2>&1 & sleep 1; curl -sS -o /dev/null -w '%{http_code}' http://127.0.0.1:8000/",
    "who it is": "id -u; ip -br addr; echo pid $$",
}.items():
    p, why, _ = box(command)
    out = p.communicate()[0].strip()
    print(f"{what:26} {p.returncode:3} {out!r}   ({why})", flush=True)
p, why, _ = box("curl -sS -m 3 http://%s/said" % TWO, network=False)
print("held without pasta        ", p.wait(), repr(p.stdout.read().strip()))
p, why, _ = box("sleep 77", env=[("SECRET38", "x38x")])
time.sleep(0.3)
print("in the arguments of a process:", subprocess.run("cat /proc/[0-9]*/cmdline 2>/dev/null | tr '\\0' ' ' | grep -c 'x38[x]'", shell=True, capture_output=True, text=True).stdout.strip(),
      "running: pasta", there("^pasta"), "box", there("^sleep 77"))
p.kill(), p.wait()
print(gone("the box killed"))
q = subprocess.Popen([sys.executable, __file__, "leave"], stdout=subprocess.PIPE, text=True)
q.stdout.readline()
q.kill(), q.wait()
print(gone("its starter killed"))
made = {}
t = threading.Thread(target=lambda: made.update(p=box("sleep 77")[0]))
t.start(), t.join(), time.sleep(1)
print("started by a thread that ended:", "dead" if made["p"].poll() is not None else "alive")
p.poll() is None and p.kill()
made["p"].poll() is None and made["p"].kill()
p, _, _ = box("sleep 77")
time.sleep(1)
print("by one that lasts:", "dead" if p.poll() is not None else "alive")
p.kill()
