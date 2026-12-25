#!/usr/bin/env python3
"""EXP-20261225-8eskt4, run 4: a prompt posted to a session's messaging socket, as a node sends one to a session it did not start,
once while claude works and once after; then every line that has it. mail.py <scratch dir>"""
import glob, json, socket, time
from session import Session

SAID = ("Say the word plum in your reply as well.", "Reply with just the word fig.")


def post(s, text):
    d = json.load(open(glob.glob(f"{s.cfg}/sessions/*.json")[0]))
    key = json.load(open(glob.glob(f"{s.cfg}/sessions/{d['pid']}.*.key")[0]))["peerToken"]
    c = socket.socket(socket.AF_UNIX)
    c.connect(d["messagingSocketPath"])
    user = {"type": "user", "session_id": d["sessionId"], "message": {"role": "user", "content": text}}
    c.sendall("".join(json.dumps(l) + "\n" for l in ({"type": "auth", "token": key}, user)).encode())
    c.close()


s = Session("m", kind="wrapped")
n = s.ends()
s.say("Run `sleep 10` with Bash in the foreground, then reply with one short sentence.")
s.until(lambda: any(ev == "hook" and b.get("hook_event_name") == "PreToolUse" for _, ev, b in s.seen), 60)
time.sleep(1.5)
post(s, SAID[0])
s.until(lambda: s.ends() > n, 60)
time.sleep(4)
n = s.ends()
post(s, SAID[1])
s.until(lambda: s.ends() > n, 40)
time.sleep(3)
s.stop()
for f in glob.glob(f"{s.cfg}/projects/*/*.jsonl"):
    for l in open(f):
        v = json.loads(l)
        if any(t in l for t in SAID) and v["type"] != "assistant":
            v.pop("rendered", None), v.pop("renderedInHumanTurn", None)
            keep = {k: v[k] for k in ("type", "operation", "reason", "content", "isMeta", "origin", "attachment", "message", "version") if k in v}
            print(json.dumps(keep))
