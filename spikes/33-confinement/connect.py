#!/usr/bin/env python3
"""ssh's ProxyCommand through the proxy that $https_proxy names: connect.py <host> <port>."""
import base64, os, socket, sys, threading, urllib.parse

u = urllib.parse.urlsplit(os.environ["https_proxy"])
s = socket.create_connection((u.hostname, u.port))
who = f"Proxy-Authorization: Basic {base64.b64encode(f'{u.username}:{u.password}'.encode()).decode()}\r\n" if u.username else ""
s.sendall(f"CONNECT {sys.argv[1]}:{sys.argv[2]} HTTP/1.1\r\n{who}\r\n".encode())
head = b""
while b"\r\n\r\n" not in head:
    if not (b := s.recv(1)):
        break
    head += b
if b" 200 " not in head.split(b"\r\n")[0]:
    sys.exit(head.split(b"\r\n")[0].decode())


def up():
    while data := os.read(0, 65536):
        s.sendall(data)
    s.shutdown(socket.SHUT_WR)


threading.Thread(target=up, daemon=True).start()
while data := s.recv(65536):
    os.write(1, data)
