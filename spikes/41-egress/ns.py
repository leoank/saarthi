#!/usr/bin/env python3
"""EXP-20261226-7bbc2e, in the machine `one` of ns.nix, as a plain user: a bwrap with a loopback alone, whose way out is sockets that this
process, which stands for the node, has inside the box's network namespace."""
import warnings
warnings.simplefilter("ignore")
import fcntl, json, os, socket, struct, subprocess, sys, threading, time

NS_GET_USERNS = 0xB701
HOME = os.path.expanduser("~")
TWO = open("/etc/two").read().strip()
ALLOW = {("listed.example", 443), ("listed.example", 22), ("plain.example", 80), ("plain.example", 8080)}
MOST = 1000  # names that are given an address; `*.many.example` is allowed too
RESOLVER = "198.18.0.1"


def in_the_box(pid, tcp):
    """Sockets made in the namespace of `pid`: so many for TCP, one for UDP, one that sees every packet of `lo`; and the route."""
    net = os.open(f"/proc/{pid}/ns/net", os.O_RDONLY)
    owner = fcntl.ioctl(net, NS_GET_USERNS)
    ours, theirs = socket.socketpair()
    child = os.fork()
    if child == 0:
        try:
            os.setns(owner, os.CLONE_NEWUSER)
            os.setns(net, os.CLONE_NEWNET)
            nl = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 0)
            lo = socket.if_nametoindex("lo")
            # RTM_NEWROUTE, REQUEST | CREATE | EXCL | ACK: AF_INET/0, table local, by the kernel's hand, scope host, type local, out by lo
            body = struct.pack("=BBBBBBBBI", socket.AF_INET, 0, 0, 0, 255, 4, 254, 2, 0) + struct.pack("=HHI", 8, 4, lo)
            nl.send(struct.pack("=IHHII", 16 + len(body), 24, 0x605, 1, 0) + body)
            err = struct.unpack("=i", nl.recv(4096)[16:20])[0]
            assert err == 0, f"the route: {err}"
            all = [socket.socket() for _ in range(tcp)] + [socket.socket(socket.AF_INET, socket.SOCK_DGRAM)]
            seen = socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(0x0800))
            seen.bind(("lo", 0x0800))
            socket.send_fds(theirs, [b"x"], [s.fileno() for s in all] + [seen.fileno()])
            os._exit(0)
        except BaseException as e:
            theirs.send(b"!" + repr(e).encode())
            os._exit(1)
    said, fds, _, _ = socket.recv_fds(ours, 999, tcp + 2)
    os.waitpid(child, 0)
    assert fds, said
    return [socket.socket(fileno=f) for f in fds[:tcp]], socket.socket(fileno=fds[tcp]), socket.socket(fileno=fds[tcp + 1])


class Way:
    """One listener a port, on every address there is, bound before the box starts: which name is meant the address says that was dialled."""

    def __init__(self, pid):
        ports = sorted({p for _, p in ALLOW})
        self.listening, self.dns, self.packets = in_the_box(pid, len(ports))
        self.names, self.told = {}, []
        for s, port in zip(self.listening, ports):
            s.bind(("0.0.0.0", port)), s.listen()
            threading.Thread(target=self.serve, args=(s,), daemon=True).start()
        self.dns.bind((RESOLVER, 53))
        for f in (self.resolve, self.watch):
            threading.Thread(target=f, daemon=True).start()

    def resolve(self):
        while True:
            q, who = self.dns.recvfrom(512)
            labels, at = [], 12
            while q[at]:
                labels.append(q[at + 1:at + 1 + q[at]].decode()), (at := at + 1 + q[at])
            name, kind, end = ".".join(labels).lower(), struct.unpack(">H", q[at + 1:at + 3])[0], at + 5
            if not (name in {n for n, _ in ALLOW} or name.endswith(".many.example")) or name not in self.names and len(self.names) == MOST:
                self.told.append(f"name {name}")
                self.dns.sendto(q[:2] + b"\x81\x83" + q[4:6] + bytes(6) + q[12:end], who)
                continue
            if name not in self.names:
                n = len(self.names) + 5
                self.names[name] = f"198.18.{n >> 8}.{n & 255}"
            answer = b"\xc0\x0c" + struct.pack(">HHIH", 1, 1, 60, 4) + socket.inet_aton(self.names[name]) if kind == 1 else b""
            self.dns.sendto(q[:2] + b"\x81\x80" + q[4:6] + struct.pack(">HHH", bool(answer), 0, 0) + q[12:end] + answer, who)

    def serve(self, s):
        while True:
            c, _ = s.accept()
            addr, port = c.getsockname()
            name = next((n for n, a in self.names.items() if a == addr), addr)
            if (name, port) not in ALLOW:
                self.told.append(f"closed {name}:{port}")
                c.close()
                continue
            up = socket.create_connection((TWO, port))
            self.told.append(f"through {name}:{port}")
            for a, b in ((c, up), (up, c)):
                threading.Thread(target=self.carry, args=(a, b), daemon=True).start()

    def carry(self, a, b):
        try:
            while d := a.recv(1 << 16):
                b.sendall(d)
            b.shutdown(socket.SHUT_WR)
        except OSError:
            pass

    def watch(self):
        by = lambda a: next((n for n, x in self.names.items() if x == a), a)
        while True:
            p, meta = self.packets.recvfrom(256)
            if meta[2] == 4:  # PACKET_OUTGOING; on lo each comes twice
                continue
            head, dst = (p[0] & 15) * 4, socket.inet_ntoa(p[16:20])
            if dst.startswith("127."):
                continue
            if p[9] == 6 and p[head + 13] & 0x12 == 2:
                port = struct.unpack(">H", p[head + 2:head + 4])[0]
                self.told.append(f"first packet to {by(dst)}:{port}")
            elif p[9] == 17:
                port = struct.unpack(">H", p[head + 2:head + 4])[0]
                if port != 53 and dst != RESOLVER and not socket.inet_ntoa(p[12:16]) == RESOLVER:
                    self.told.append(f"UDP to {by(dst)}:{port}")


def box(command, way=True):
    (info, told), (held, go) = os.pipe(), os.pipe()
    open(f"{HOME}/resolv.conf", "w").write(f"nameserver {RESOLVER}\n")
    args = ["--unshare-user", "--unshare-pid", "--unshare-ipc", "--unshare-uts", "--unshare-net", "--die-with-parent", "--new-session", "--clearenv",
            "--setenv", "PATH", "/run/current-system/sw/bin", "--setenv", "HOME", "/tmp", "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--ro-bind", "/nix/store", "/nix/store",
            "--ro-bind", "/etc", "/etc", "--ro-bind", "/run/current-system", "/run/current-system", "--ro-bind", "/bin", "/bin",
            "--ro-bind", f"{HOME}/resolv.conf", os.path.realpath("/etc/resolv.conf"), "--info-fd", str(told), "--block-fd", str(held)]
    p = subprocess.Popen(["bwrap", *args, "--", "/bin/sh", "-c", command], pass_fds=(told, held), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    os.close(told), os.close(held)
    said = b""
    while b"}" not in said:
        said += os.read(info, 4096)
    began = time.time()
    w = Way(json.loads(said)["child-pid"]) if way else None
    ms = (time.time() - began) * 1000
    os.write(go, b"1"), os.close(go)
    return p, w, ms, json.loads(said)["child-pid"]


ssh = "ssh -F /dev/null -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=5"
py = lambda code: f"python3 -c '{code}'"
many = "import socket\nok = 0\nfor i in range(1500):\n  try: socket.gethostbyname(\"n%d.many.example\" % i); ok += 1\n  except OSError: pass\nprint(ok)"
pose = ("import socket\ns = socket.create_server((\"0.0.0.0\", 9443)); a = socket.gethostbyname(\"listed.example\")\n"
        "c = socket.create_connection((a, 9443)); print(\"poses to itself as\", s.accept()[0].getsockname()[0] == a)")
taken = ("import socket\nfor host in (\"0.0.0.0\", \"127.0.0.1\", socket.gethostbyname(\"plain.example\")):\n  s = socket.socket(); s.setsockopt(1, 2, 1); s.setsockopt(1, 15, 1)\n"
         "  try: s.bind((host, 8080)); s.listen(); print(host, \"taken\")\n  except OSError as e: print(e.strerror)")
TRIES = {
    "1500 names of a pattern": py(many),
    "a port the node has not": py(pose),
    "a port the node has": py(taken),
    "curl": "curl -sS -m 5 https://listed.example/",
    "ssh": f"{ssh} nobody@listed.example 2>&1 | tail -1",
    "git over ssh": f"GIT_SSH_COMMAND=\"{ssh}\" git ls-remote nobody@listed.example:x 2>&1 | head -2",
    "git over https": "git ls-remote https://listed.example/x 2>&1 | tail -1",
    "node fetch": "NODE_OPTIONS=--use-openssl-ca SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt node -e 'fetch(\"https://listed.example/\").then(r=>r.text()).then(t=>console.log(t.trim()))'",
    "python": py("import urllib.request as u; print(u.urlopen(\"https://listed.example/\").read().decode().strip())"),
    "nix's own fetch": "nix --extra-experimental-features nix-command --store dummy:// store prefetch-file --name x --json https://listed.example/ 2>&1 | tail -1",
    "plain http": "curl -sS -m 5 http://plain.example/",
    "an unlisted name": "curl -sS -m 5 https://other.example/",
    "a listed name's other port": "curl -sS -m 5 http://plain.example:81/",
    "an address": f"curl -sS -m 5 http://{TWO}/",
    "UDP": py("import socket; s=socket.socket(2,2); s.sendto(b\"x\",(\"192.0.2.7\",443)); s.settimeout(1); s.recv(9)") + " 2>&1 | tail -1",
    "IPv6": "curl -sS -m 5 'http://[2001:db8::1]/'",
    "its own server": py("import socket; s=socket.create_server((\"127.0.0.1\",3000)); socket.create_connection((\"127.0.0.1\",3000)); print(\"works\")"),
    "the route taken away": "ip route del local default table local dev lo 2>&1; ip link set lo down 2>&1; grep CapEff /proc/self/status",
    "a namespace in it": "unshare -Urn sh -c 'ip link set lo up; ip route add local default dev lo; curl -sS -m 3 https://listed.example/' 2>&1 | tail -1",
    "port 443 for itself": py("import socket; s=socket.socket(); s.bind((\"0.0.0.0\",443))") + " 2>&1 | tail -1",
    "the resolver's place": py("import socket; s=socket.socket(2,2); s.setsockopt(1,2,1); s.setsockopt(1,15,1); s.bind((\"198.18.0.1\",5353)); s.bind((\"198.18.0.1\",53))") + " 2>&1 | tail -1",
}
for what, command in TRIES.items():
    began = time.time()
    p, w, ms, _ = box(command)
    out = p.communicate()[0].strip()
    time.sleep(0.05)
    print(f"{what:28}{p.returncode:3} {time.time() - began:4.1f}s {out[-160:]!r}\n{'':32}seen: {list(dict.fromkeys(w.told))}", flush=True)
print(f"made ready in {ms:.0f} ms")
p, w, _, _ = box("curl -sS -m 5 https://listed.example/", way=False)
print("without it:", repr(p.communicate()[0].strip()))
# Kept, and gone.
p, w, _, pid = box("sleep 60")
net = os.readlink(f"/proc/{pid}/ns/net")
p.kill(), p.wait()
def there(net):
    """Processes in the namespace, and descriptors of it that this user's processes hold."""
    n = 0
    for d in os.listdir("/proc"):
        try:
            n += d.isdigit() and os.readlink(f"/proc/{d}/ns/net") == net
        except OSError:
            pass
    return n


time.sleep(0.3)
print("after its end the processes in the namespace:", there(net))
try:
    os.setns(os.open(f"/proc/{os.getpid()}/ns/user", os.O_RDONLY), os.CLONE_NEWUSER)
except OSError as e:
    print("a process with threads joins a user namespace:", e.strerror)
# The node killed: what holds the sockets is a process of its own here.
if (node := os.fork()) == 0:
    p, w, _, pid = box("sleep 61")
    open(f"{HOME}/pid", "w").write(os.readlink(f"/proc/{pid}/ns/net"))
    time.sleep(60)
while not os.path.exists(f"{HOME}/pid") or not (net := open(f"{HOME}/pid").read()):
    time.sleep(0.05)
before = there(net)
os.kill(node, 9), os.waitpid(node, 0), time.sleep(0.5)
print("the node killed: processes in the namespace before", before, "after", there(net))
# P6: an open network by pasta, and what a packet socket on its device says.
(info, told), (held, go) = os.pipe(), os.pipe()
command = f"curl -sS -m 5 http://{TWO}/; curl -sS -m 5 http://{TWO}:81/"
p = subprocess.Popen(["bwrap", "--unshare-user", "--unshare-pid", "--unshare-net", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc", "--info-fd", str(told), "--block-fd", str(held), "--",
                      "/bin/sh", "-c", command], pass_fds=(told, held), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
os.close(told), os.close(held)
said = b""
while b"}" not in said:
    said += os.read(info, 4096)
pid = json.loads(said)["child-pid"]
net = os.open(f"/proc/{pid}/ns/net", os.O_RDONLY)
owner = fcntl.ioctl(net, NS_GET_USERNS)
subprocess.run(["pasta", "--quiet", "--config-net", "-t", "none", "-u", "none", "-T", "none", "-U", "none", "--no-map-gw", "--userns", f"/proc/{os.getpid()}/fd/{owner}", "--netns", f"/proc/{pid}/ns/net"], check=True)
a, b = socket.socketpair()
if os.fork() == 0:
    os.setns(owner, os.CLONE_NEWUSER), os.setns(net, os.CLONE_NEWNET)
    s = socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(3))
    socket.send_fds(b, [b"x"], [s.fileno()]), os._exit(0)
_, fds, _, _ = socket.recv_fds(a, 9, 1)
s = socket.socket(fileno=fds[0])
os.write(go, b"1")
out, seen = p.communicate()[0], []
s.setblocking(False)
try:
    while True:
        d, meta = s.recvfrom(256)
        if meta[1] == 0x800 and d[9] == 6 and d[(d[0] & 15) * 4 + 13] & 0x12 == 2:
            seen.append((socket.inet_ntoa(d[16:20]) == TWO, struct.unpack(">H", d[(d[0] & 15) * 4 + 2:][:2])[0], meta[2]))
except BlockingIOError:
    pass
print("open, watched:", repr(out[-90:]), "seen (to two, port, packet type):", seen)
