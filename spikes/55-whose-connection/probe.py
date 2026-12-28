"""Can a program tell whose a local connection is? Asked at a terminal, then as a background job, as saarthi's node runs.
Reads macOS's list of connections, and opens a few to itself. Prints no names, no addresses but this machine's. Leaves nothing."""
import collections, ctypes, ipaddress, os, platform, plistlib, shutil, socket, struct, subprocess, sys, tempfile, time

NAME = b"net.inet.tcp.pcblist_n"
c = ctypes.CDLL(None, use_errno=True)

def the_list():
    n = ctypes.c_size_t(0)
    c.sysctlbyname(NAME, None, ctypes.byref(n), None, ctypes.c_size_t(0))
    room = n.value + n.value // 4 + 4096
    n, b = ctypes.c_size_t(room), ctypes.create_string_buffer(room)
    r = c.sysctlbyname(NAME, b, ctypes.byref(n), None, ctypes.c_size_t(0))
    return b.raw[:n.value] if r == 0 else b""

def parts(a):
    u = lambda p: struct.unpack_from("=I", a, p)[0]
    at, end = (u(0) + 7) // 8 * 8 if len(a) >= 4 else 0, None
    while at + 8 <= len(a):
        l, k = u(at), u(at + 4)
        if l < 8 or at + l > len(a):
            return
        q = a[at:at + l]
        if k == 0x10:
            def e(ip, port):
                ip = q[ip:ip + 16]
                ip = ipaddress.ip_address(ip[12:] if q[44] & 1 else ip)
                return str(ip), struct.unpack_from(">H", q, port)[0]
            end = e(64, 18), e(48, 16)
        elif k == 1 and end:
            yield end, u(at + 64)
            end = None
        at += (l + 7) // 8 * 8

def by_list(frm, to):
    return next(("user %d" % u for e, u in parts(the_list()) if e == (frm, to)), "NOT THERE")

def by_program(frm, to):
    want = "n%s:%d->%s:%d" % (*frm, *to)
    out = subprocess.run(["/usr/sbin/lsof", "-nP", "-a", "-u", str(os.getuid()), "-iTCP@127.0.0.1:%d" % to[1], "-Fn"], capture_output=True, text=True).stdout
    return "found" if want in out.split("\n") else "NOT THERE"

def ask():
    s = socket.create_server(("127.0.0.1", 0))
    to = s.getsockname()
    me = socket.create_connection(to); s.accept()
    print("  its own connection:    ", by_list(me.getsockname(), to), "/", by_program(me.getsockname(), to))
    seen = collections.Counter()
    for _ in range(4):
        kid = subprocess.Popen(["/usr/bin/curl", "-s", "-m", "5", "http://127.0.0.1:%d/" % to[1]])
        k, frm = s.accept()
        seen[by_list(frm, to) + " / " + by_program(frm, to)] += 1
        kid.kill(); kid.wait(); k.close()
    print("  another program's (x4):", dict(seen))
    print("  connections in the list, by user:", dict(collections.Counter(u for _, u in parts(the_list()))), flush=True)

if sys.argv[1:] == ["job"]:
    ask(); print("end", flush=True); sys.exit()
print("macOS", platform.mac_ver()[0], "user", os.getuid(), "   (by the list / by lsof)")
print("at a terminal:"); ask()
d = tempfile.mkdtemp(prefix="saarthi-probe.")
where, out, plist = "gui/%d" % os.getuid(), d + "/out", d + "/job.plist"
shutil.copy(__file__, d + "/probe.py")
try:
    for name, python in ("Apple's python", "/usr/bin/python3"), ("a nix python", shutil.which("python3", path="/etc/profiles/per-user/%s/bin:/run/current-system/sw/bin" % os.environ.get("USER", ""))):
        if not python:
            print("no", name); continue
        label = "saarthi.probe.%d" % time.time_ns()
        open(out, "w").close()
        with open(plist, "wb") as f:
            plistlib.dump({"Label": label, "ProgramArguments": [os.path.realpath(python) if "nix" in name else python, "-I", d + "/probe.py", "job"], "RunAtLoad": True, "StandardOutPath": out, "StandardErrorPath": out}, f)
        print("as a background job,", name + ":", flush=True)
        r = subprocess.run(["/bin/launchctl", "bootstrap", where, plist], capture_output=True, text=True)
        for _ in range(60):
            if r.returncode or "\nend" in open(out).read(): break
            time.sleep(0.25)
        subprocess.run(["/bin/launchctl", "bootout", where + "/" + label], capture_output=True)
        print((open(out).read().replace("\nend", "") + r.stderr).rstrip())
finally:
    shutil.rmtree(d)
