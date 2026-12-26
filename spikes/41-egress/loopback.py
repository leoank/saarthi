#!/usr/bin/env python3
"""What a seatbelt box can bind, accept and reach on loopback, by its rules."""
import errno, json, os, re, socket, subprocess, sys, threading

HERE = os.path.dirname(os.path.abspath(__file__))
if sys.argv[1:2] == ["in"]:
    a = json.loads(sys.argv[2])
    say = lambda f: (lambda: f())

    def tried(f):
        try:
            return f()
        except OSError as e:
            return errno.errorcode.get(e.errno, str(e))

    def server(host, port, to="127.0.0.1"):
        s = socket.socket()
        s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        s.bind((host, port)), s.listen()
        try:
            c = socket.create_connection((to, s.getsockname()[1]), 2)
        except OSError as e:
            return "starts, own client " + errno.errorcode.get(e.errno, str(e))
        s.accept()[0].sendall(b"ok")
        return "works" if c.recv(9) == b"ok" else "?"

    def reach(port):
        return socket.create_connection(("127.0.0.1", port), 2).recv(9).decode()

    out = {"server :0": tried(lambda: server("127.0.0.1", 0)), "on 0.0.0.0": tried(lambda: server("0.0.0.0", 0)), "on a named port": tried(lambda: server("127.0.0.1", a["named"])),
           "proxy": tried(lambda: reach(a["proxy"])), "another's port": tried(lambda: reach(a["other"]))}
    if a.get("wait"):
        s = socket.create_server(("0.0.0.0", a["named"]))
        print(json.dumps(out), flush=True)
        s.settimeout(3)
        while True:
            try:
                s.accept()[0].sendall(b"inside")
            except OSError:
                sys.exit()
    print(json.dumps(out))
    sys.exit()


def listener():
    s = socket.create_server(("127.0.0.1", 0))

    def go():
        while True:
            s.accept()[0].sendall(b"REACHED")

    threading.Thread(target=go, daemon=True).start()
    return s.getsockname()[1]


proxy, other = listener(), listener()
with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    named = s.getsockname()[1]
base = open(f"{HERE}/../38-containment/base.sb").read() + f'(allow system-socket)(allow file-read* (subpath "/nix/store") (subpath "{HERE}"))\n'
P = f'(allow network-outbound (remote tcp4 "localhost:{proxy}"))'
B = '(allow network-bind (local tcp4 "localhost:*"))(allow network-inbound (local tcp4 "localhost:*"))'
N = f'(allow network-bind (local tcp4 "localhost:{named}"))(allow network-inbound (local tcp4 "localhost:{named}"))(allow network-outbound (remote tcp4 "localhost:{named}"))'
RULES = {
    "proxy alone": P,
    "+ bind and inbound": P + B,
    "+ outbound by its own local port?": P + B + '(allow network-outbound (require-all (remote tcp4 "localhost:*") (local tcp4 "localhost:*")))',
    "+ outbound to all of loopback": P + B + '(allow network-outbound (remote tcp4 "localhost:*"))',
    "+ outbound, target same-sandbox": P + B + '(allow network-outbound (target same-sandbox))',
    "+ outbound same-sandbox, tcp4": P + B + '(allow network-outbound (require-all (remote tcp4 "localhost:*") (target same-sandbox)))',
    "+ outbound to all but same-sandbox's": P + B + '(allow network-outbound (remote tcp4 "localhost:*"))(deny network-outbound (require-all (remote tcp4 "localhost:*") (require-not (target same-sandbox))))' + P,
    "+ all of it, inbound from localhost": P + '(allow network-bind (local tcp4 "localhost:*"))(allow network-inbound (remote tcp4 "localhost:*"))(allow network-outbound (remote tcp4 "localhost:*"))',
    "+ one named port": P + N,
    "+ one named port, bind on any": P + N + B,
    # As crates/node/src/containment/seatbelt.rs has it in 0.30.
    "network = open": '(allow network-outbound (remote tcp4 "*:*"))(allow network-outbound (remote udp4 "*:*"))(deny network-outbound (remote tcp4 "localhost:*"))'
    '(deny network-outbound (remote udp4 "localhost:*"))(allow network-bind (local ip))',
}
for tries in ('(allow network-outbound (target same-sandbox))', '(allow network-outbound (require-all (remote tcp4 "localhost:*") (process-attribute is-sandboxed)))',
              '(allow network-inbound (target same-sandbox))', '(allow network-outbound (remote tcp4 "localhost:20000-20010"))'):
    r = subprocess.run(["/usr/bin/sandbox-exec", "-p", base + tries, "/usr/bin/true"], capture_output=True, text=True)
    print(f"is it a rule? {tries:110} {r.returncode} {r.stderr.strip().splitlines()[0][:90] if r.stderr else ''}")
for name, rules in RULES.items():
    r = subprocess.run(["/usr/bin/sandbox-exec", "-p", base + rules, sys.executable, os.path.abspath(__file__), "in", json.dumps({"proxy": proxy, "other": other, "named": named})], capture_output=True, text=True)
    print(f"{name:36} {r.stdout.strip() or r.stderr[-300:]}")
lan = [a for a in re.findall(r"inet (\S+)", subprocess.run(["/sbin/ifconfig"], capture_output=True, text=True).stdout) if not a.startswith("127.")]
for name in ("+ bind and inbound", "+ all of it, inbound from localhost", "+ one named port", "network = open"):
    p = subprocess.Popen(["/usr/bin/sandbox-exec", "-p", base + RULES[name], sys.executable, os.path.abspath(__file__), "in", json.dumps({"proxy": proxy, "other": other, "named": named, "wait": 1})], stdout=subprocess.PIPE, text=True)
    p.stdout.readline()
    for what, to in (("127.0.0.1", "127.0.0.1"), ("the machine's other address", lan[0])):
        try:
            said = socket.create_connection((to, named), 2).recv(9).decode() or "closed"
        except OSError as e:
            said = errno.errorcode.get(e.errno, str(e))
        print(f"{name:36} from outside by {what}: {said}")
    p.wait()
