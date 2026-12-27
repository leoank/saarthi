"""EXP-20261226-sazn08, H12 and H15: many hooks for the node at argv[1], argv[2] of them, argv[3] at once. `stay` waits for the answer
and counts them; `go` leaves at once, and what became of those the node's log says. argv[5] is the number of idle connections beside."""
import collections, socket, sys, threading

port, n, wide, how = int(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
beside = []
if len(sys.argv) > 5:
    l = socket.create_server(("127.0.0.1", 0), backlog=1024)
    for _ in range(int(sys.argv[5])):
        beside += [socket.create_connection(l.getsockname()), l.accept()[0]]
said, turn, lock = collections.Counter(), iter(range(n)), threading.Lock()


def work():
    while True:
        with lock:
            i = next(turn, None)
        if i is None:
            return
        body = '{"hook_event_name":"SessionEnd","session_id":"%s-%d"}' % (how, i)
        try:
            s = socket.create_connection(("127.0.0.1", port))
            s.sendall(f"POST /hook HTTP/1.1\r\nHost: h\r\nConnection: close\r\nContent-Length: {len(body)}\r\n\r\n{body}".encode())
            answer = s.recv(4096)[9:12].decode() if how.startswith("stay") else "went"
            s.close()
        except OSError as e:
            answer = type(e).__name__
        with lock:
            said[answer] += 1


all = [threading.Thread(target=work) for _ in range(wide)]
[t.start() for t in all]
[t.join() for t in all]
print(how, n, "beside", len(beside), dict(said), flush=True)
