#!/usr/bin/env python3
"""EXP-20261225-aahh6q, run 2. run-2.py <scratch dir>: a session of haiku at a terminal through the deployed `saarthi run`, in a scratch
config directory, its transcript looked at every 5 ms: says when it is not what it was with more behind it. At most six turns."""
import glob, os, sys, threading, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../31-agents"))
from session import Session

w = Session("t", kind="wrapped")
stage, was, looks = "start", {}, 0


def watch():
    global looks
    while True:
        for f in glob.glob(f"{w.cfg}/projects/*/*.jsonl"):
            b = open(f, "rb").read(); looks += 1
            old = was.get(f, b"")
            if not b.startswith(old):
                same = os.path.commonprefix([b, old])
                print(f"[{stage}] {os.path.basename(f)[:8]} rewritten: {len(old)} -> {len(b)} bytes, the same up to {len(same)}; "
                      f"{old.count(b'\n')} -> {b.count(b'\n')} lines", flush=True)
            elif f not in was:
                print(f"[{stage}] {os.path.basename(f)[:8]} begins", flush=True)
            was[f] = b
        time.sleep(0.005)


threading.Thread(target=watch, daemon=True).start()


def at(name):
    global stage
    stage = name
    print(f"-- {name}: " + ", ".join(f"{os.path.basename(f)[:8]} {b.count(b'\n')} lines" for f, b in was.items()), flush=True)


def keys(*ks):
    for k in ks:
        os.write(w.fd, k); time.sleep(0.8)


def screen(n=700):
    import re
    s = open(f"{w.root}/screen", "rb").read()[-6000:].decode("utf8", "replace")
    print("   screen:", re.sub(r"\s+", " ", re.sub(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b[()][A-Z0-9]|\x1b\][^\x07]*\x07", " ", s))[-n:], flush=True)


at("a turn"); w.turn("Reply with just: one", quiet=3, secs=60)
at("a second"); w.turn("Reply with just: two", quiet=3, secs=60)
at("interrupted while it answers"); w.say("Write a poem of forty lines about the sea."); time.sleep(4); keys(b"\x1b"); time.sleep(4)
at("a prompt taken back at once"); w.say("Reply with just: three"); time.sleep(0.3); keys(b"\x1b"); time.sleep(4); screen(300)
keys(b"\x15")
at("rewind"); w.say("/rewind"); time.sleep(2); screen(); keys(b"\x1b[A", b"\r"); time.sleep(1); screen(); keys(b"\r"); time.sleep(3); screen(300)
keys(b"\x15")
at("a turn after the rewind"); w.turn("Reply with just: four", quiet=4, secs=60)
at("compaction"); w.say("/compact"); w.until(lambda: any(b"compact_boundary" in b for b in was.values()), 60); time.sleep(5)
at("left"); w.stop()
r = Session("t2", kind="wrapped", args=["--resume", w.sid], sid=w.sid, share=w)
at("resumed"); r.turn("Reply with just: five", quiet=4, secs=60); r.stop()
at("done"); print(looks, "looks")
