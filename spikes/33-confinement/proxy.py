#!/usr/bin/env python3
"""The egress proxy of phase F's experiments: CONNECT and plain HTTP, to the hosts of a list alone.

    proxy.py <listen> <log.jsonl> [--password <p>] [--unix] <host:port>...

<listen> is a loopback port, or with --unix a socket's path. A host may start with `*.`. A refusal is a 403 that says why.
With a password a request without it gets a 407. Every request is a line of the log."""
import base64, http.client, json, os, socket, socketserver, sys, threading, time, urllib.parse

args = sys.argv[1:]
password = args.pop(args.index("--password") + 1) if "--password" in args else None
unix = "--unix" in args
args = [a for a in args if a not in ("--password", "--unix")]
listen, log, allow = args[0], open(args[1], "a", buffering=1), args[2:]


def allowed(host, port):
    for entry in allow:
        name, _, p = entry.rpartition(":")
        if (p == "*" or int(p) == port) and (host == name or name.startswith("*.") and host.endswith(name[1:])):
            return True
    return False


def pipe(a, b):
    try:
        while data := a.recv(1 << 18):
            b.sendall(data)
    except OSError:
        pass
    try:
        b.shutdown(socket.SHUT_WR)
    except OSError:
        pass


class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        line = self.rfile.readline(65536).decode("latin1").split()
        if len(line) != 3:
            return
        method, target, _ = line
        head = {}
        raw = []
        while (h := self.rfile.readline(65536)) not in (b"\r\n", b"\n", b""):
            k, _, v = h.decode("latin1").partition(":")
            head[k.lower()] = v.strip()
            if k.lower() not in ("proxy-authorization", "proxy-connection", "connection"):
                raw.append(h)
        url = urllib.parse.urlsplit(target if method != "CONNECT" else f"//{target}")
        host, port = (url.hostname or "").lower(), url.port or 80
        told = head.get("proxy-authorization", "")
        knows = password is None or told == "Basic " + base64.b64encode(f"s:{password}".encode()).decode()
        verdict = "no password" if not knows else "allowed" if allowed(host, port) else "refused"
        log.write(json.dumps({"t": round(time.time(), 2), "method": method, "host": host, "port": port, "verdict": verdict,
                              "agent": head.get("user-agent", "")[:40]}) + "\n")
        if not knows:
            return self.say(407, "a password is needed", "Proxy-Authenticate: Basic realm=\"saarthi\"\r\n")
        if verdict == "refused":
            return self.say(403, f"{host}:{port} is not on this session's list")
        try:
            up = socket.create_connection((host, port), 10)
        except OSError as e:
            return self.say(502, str(e))
        up.settimeout(None)
        up.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        if method == "CONNECT":
            self.wfile.write(b"HTTP/1.1 200 Connection established\r\n\r\n")
        else:
            path = urllib.parse.urlunsplit(("", "", url.path or "/", url.query, ""))
            up.sendall(f"{method} {path} HTTP/1.1\r\n".encode() + b"".join(raw) + b"Connection: close\r\n\r\n")
        # What came with the head is in the buffer, and goes first.
        self.connection.setblocking(False)
        early = self.rfile.peek() if hasattr(self.rfile, "peek") else b""
        self.connection.setblocking(True)
        if early:
            up.sendall(early)
        t = threading.Thread(target=pipe, args=(self.connection, up), daemon=True)
        t.start()
        pipe(up, self.connection)

    def say(self, code, why, more=""):
        body = (why + "\n").encode()
        self.wfile.write(f"HTTP/1.1 {code} {why}\r\n{more}Content-Length: {len(body)}\r\nConnection: close\r\n\r\n".encode() + body)


class Tcp(socketserver.ThreadingTCPServer):
    daemon_threads, allow_reuse_address = True, True


class Unix(socketserver.ThreadingUnixStreamServer):
    daemon_threads = True


if unix and os.path.exists(listen):
    os.unlink(listen)
(Unix(listen, Handler) if unix else Tcp(("127.0.0.1", int(listen)), Handler)).serve_forever()
