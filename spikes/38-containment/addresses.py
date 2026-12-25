#!/usr/bin/env python3
"""P3: what `connect` says to each address of this machine, outside and in a box with the node's rules for an open network."""
import errno, json, os, re, socket, subprocess, sys

if sys.argv[1:2] == ["in"]:
    for a in json.loads(sys.argv[2]):
        fam = socket.AF_INET6 if ":" in a else socket.AF_INET
        s = socket.socket(fam, socket.SOCK_STREAM)
        s.settimeout(1)
        try:
            s.connect(socket.getaddrinfo(a, 9, fam, socket.SOCK_STREAM)[0][4])
            said = "connected"
        except TimeoutError:
            said = "no answer"
        except OSError as e:
            said = errno.errorcode.get(e.errno, str(e))
        print(json.dumps([a, said]))
    sys.exit()
own = sorted(set(re.findall(r"inet6? (\S+)", subprocess.run(["/sbin/ifconfig"], capture_output=True, text=True).stdout)))
every = ["127.0.0.1", "127.0.0.2", "127.1.2.3", "::1", "::ffff:127.0.0.1", "::ffff:127.0.0.2", "0.0.0.0", "::", *[a for a in own if not a.startswith("127.")], "192.0.2.1"]
here = os.path.dirname(os.path.abspath(__file__))
RULES = {"as it was": '(allow network-outbound)(deny network-outbound (remote ip "localhost:*"))',
         "as it is": """(allow network-outbound (remote tcp4 "*:*"))(allow network-outbound (remote udp4 "*:*"))
(deny network-outbound (remote tcp4 "localhost:*"))(deny network-outbound (remote udp4 "localhost:*"))"""}
box = open(f"{here}/base.sb").read() + """(allow network-bind (local ip))(allow system-socket)
(allow file-read* (subpath "/nix/store") (subpath "%s"))""" % here
run = lambda *pre: dict(json.loads(l) for l in subprocess.run([*pre, sys.executable, os.path.abspath(__file__), "in", json.dumps(every)], capture_output=True, text=True).stdout.splitlines())
out, was, now = run(), *[run("/usr/bin/sandbox-exec", "-p", box + r) for r in RULES.values()]
kind = lambda a: a if a in every[:8] or a == "192.0.2.1" else ("a link-local address" if a.startswith("fe80") else "a tailnet's or another's address" if a.startswith(("100.", "fd7a")) else "an address of an interface")
for a in every:  # the machine's own addresses are not written down
    print(f"{kind(a):36} outside {out.get(a):14} as it was {was.get(a):14} as it is {now.get(a)}")
