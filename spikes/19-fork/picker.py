#!/usr/bin/env python3
"""What claude's own `--resume` list shows for each form of fork, in a scratch project that holds one
session, a fork whose lines keep the old id, one with the new id and one with `forkedFrom`: each given
a title of its own. No turn. MID=<pickle> is run 2's source on rogue."""
import fcntl, pickle, pty, select, signal, struct, termios
from fork import *

src, _, cwd0, sid0, states = pickle.load(open(os.environ["MID"], "rb"))
rogue, _ = places("picker")
cwd = f"{rogue.home}/p"
project(rogue, cwd, "x")
text = rewrite(states[-1][1], [(cwd0, cwd)])
# the list leaves out sessions made with -p (seen on the first try): these pass for a terminal's
text = text.replace('"entrypoint":"sdk-cli"', '"entrypoint":"cli"').replace('"promptSource":"sdk"', '"promptSource":"typed"').replace('"turnOrigin":"sdk"', '"turnOrigin":"human"')
def title(sid, t): return dumps({"type": "custom-title", "customTitle": t, "sessionId": sid}) + "\n"
rogue.put(rogue.transcript(cwd, sid0), text.rstrip("\n") + "\n" + title(sid0, "THE-PARENT"))
for ids in ("old", "new", "link"):
    sid = new_id()
    # one more prompt of its own, as a fork that was used has
    f = fork(text, [], sid, ids=ids)
    last = json.loads(f.splitlines()[-1])
    own = {**json.loads(hub_lines(text)[0]), "uuid": new_id(), "parentUuid": last["uuid"], "sessionId": sid, "message": {"role": "user", "content": f"a prompt of {ids}"}}
    rogue.put(rogue.transcript(cwd, sid), f + dumps(own) + "\n" + title(sid, f"FORK-{ids}"))
# the scratch config's own first run, and trust in the scratch project
rogue.put(f"{rogue.cfg}/.claude.json", json.dumps({"hasCompletedOnboarding": True, "theme": "dark", "projects": {cwd: {"hasTrustDialogAccepted": True, "hasCompletedProjectOnboarding": True}}}))


def screen(keys, secs=6):
    pid, fd = pty.fork()
    if pid == 0:
        os.execv(f"{HERE}/turn.sh", ["turn.sh", rogue.cfg, cwd, "--resume"])
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))
    out, t0, keys = b"", time.time(), list(keys)
    while time.time() - t0 < secs + 2 * len(keys):
        if select.select([fd], [], [], 0.2)[0]:
            try:
                out += os.read(fd, 65536)
            except OSError:
                break
        if keys and time.time() - t0 > secs - 2 + 2 * (1):
            os.write(fd, keys.pop(0))
            t0 = time.time() - secs + 2
    os.kill(pid, signal.SIGTERM)
    os.waitpid(pid, 0)
    s = out.decode(errors="replace")
    s = re.sub(r"\x1b\[(\d*)C", lambda m: " " * int(m[1] or 1), s)
    s = re.sub(r"\x1b\[[\d;]*[HfABEFd]", "\n", s)
    s = re.sub(r"\x1b(\][^\x07\x1b]*(\x07|\x1b\\)|\[[?>=\d;]*[a-zA-Z]|[()][AB0]|[=>78])", "", s)
    return "\n".join(l.rstrip() for l in s.replace("\r", "\n").split("\n") if l.strip())


print(screen([]))
print("=== after the right arrow")
print(screen([b"\x1b[C"]))
