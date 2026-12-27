"""EXP-20261226-sazn08, H13 and H14: what Linux says of the other end of a connection whose program is gone, by its list and by a
question for the one, some time after it went. A line for each time."""
import collections, os, platform, socket, struct, time


def by_list(me, at):
    word = lambda a: "%08X:%04X" % (struct.unpack("=I", socket.inet_aton(a[0]))[0], a[1])
    for line in open("/proc/net/tcp"):
        f = line.split()
        if f[1] == word(me) and f[2] == word(at):
            return f"state {int(f[3], 16)} user {f[7]}"
    return "not there"


def by_question(me, at):
    """inet_diag_req_v2 for one socket: its own port and address, then the other's."""
    s = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 4)
    one = struct.pack("!HH", me[1], at[1]) + socket.inet_aton(me[0]).ljust(16, b"\0") + socket.inet_aton(at[0]).ljust(16, b"\0") + struct.pack("=III", 0, 0xFFFFFFFF, 0xFFFFFFFF)
    ask = struct.pack("=BBBBI", socket.AF_INET, 6, 0, 0, 0xFFFFFFFF) + one
    s.sendto(struct.pack("=IHHII", 16 + len(ask), 20, 1, 1, 0) + ask, (0, 0))
    data = s.recv(8192)
    if struct.unpack_from("=H", data, 4)[0] == 2:
        return f"error {-struct.unpack_from('=i', data, 16)[0]}"
    return f"state {data[17]} user {struct.unpack_from('=I', data, 16 + 4 + 48 + 12)[0]}"


l = socket.create_server(("127.0.0.1", 0), backlog=128)
at = l.getsockname()
print("Linux", platform.release(), "user", os.getuid(), flush=True)
for wait in [None, 0, 5, 20, 35, 60, 100, 300, 1000]:
    said = collections.Counter()
    for _ in range(20):
        c = socket.create_connection(at)
        me = c.getsockname()
        c.sendall(b"some")
        if wait is not None:
            c.close()
            time.sleep(wait / 1000)
        taken, _ = l.accept()
        said[f"list: {by_list(me, at)}; question: {by_question(me, at)}"] += 1
        taken.close()
        c.close()
    print("it is there" if wait is None else f"gone for {wait} ms", dict(said), flush=True)
