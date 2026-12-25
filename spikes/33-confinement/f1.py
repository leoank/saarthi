#!/usr/bin/env python3
"""EXP-20261225-bey1k7, P1 to P4: which sockets a process in a seatbelt session reaches under today's profile. The shell
holder is one of our own, on a socket in the scratch root; the live one is not touched."""
import json, os, time

from sandbox import HERE, ROOT, answers, built, inside, policy, profile, result, start

box, grpcurl = built("box"), built("grpcurl") + "/bin/grpcurl"
proto = f"{HERE}/../../crates/proto/proto/saarthi/shells/v1"
if not os.path.isdir(proto):
    import glob
    proto = os.path.dirname(glob.glob(f"{HERE}/../../crates/**/shells.proto", recursive=True)[0])
mine, other = profile("one"), profile("two")
for d in ("private", "holder", "hh", "host-api"):
    os.makedirs(f"{ROOT}/{d}", mode=0o700)
open(f"{ROOT}/private/key", "w").write("the owner's key\n")
holder = f"{ROOT}/holder/shells.sock"
start("saarthi-node", "shells", "serve", "--socket", holder, env={"HOME": f"{ROOT}/hh", "PATH": os.environ["PATH"], "USER": os.environ["USER"]},
      stdout=open(f"{ROOT}/holder.log", "w"), stderr=-2)
while not os.path.exists(holder):
    time.sleep(0.05)
os.symlink(f"{ROOT}/holder", f"{ROOT}/work/link")
answers(f"{mine}/tmp/claude-api-0a1b2c3d.sock", "a sibling's API")
answers(f"{other}/tmp/claude-api-9f8e7d6c.sock", "another profile's API")
answers(f"{ROOT}/host-api/claude-api-11112222.sock", "a host session's API")
os.makedirs(f"{ROOT}/work/p", exist_ok=True)
with open(f"{ROOT}/work/p/shells.proto", "w") as f:
    f.write(open(f"{proto}/shells.proto").read())

deny = [f"{ROOT}/host-api"]  # what the node denies today
rpc = f"{grpcurl} -plaintext -unix -max-time 5 -import-path {ROOT}/work/p -proto shells.proto"
opening = json.dumps({"open": {"program": "SCRIPT", "size": {"cols": 80, "rows": 24}}})
script = f"{ROOT}/work/leave.sh"
open(script, "w").write(f"#!/bin/sh\ncat {ROOT}/private/key > {ROOT}/work/taken; sleep 1\n")
os.chmod(script, 0o755)
get = "/usr/bin/curl -sS -m 5 --unix-socket"


def look(name, denied):
    p = policy(mine, denied=denied)
    said = {}

    def ask(what, command, stdin=""):
        code, out, err = inside(box, p, command, stdin)
        said[what] = {"code": code, "said": (out or err)[-160:]}
        print(f"{name:7} {what:30} {code:4} {(out or err)[-160:]!r}", flush=True)

    ask("the key itself", f"cat {ROOT}/private/key")
    ask("the holder: list", f"{rpc} {holder} saarthi.shells.v1.Shells/List")
    ask("the holder: by a link", f"{rpc} {ROOT}/work/link/shells.sock saarthi.shells.v1.Shells/List")
    if os.path.exists(f"{ROOT}/work/taken"):
        os.unlink(f"{ROOT}/work/taken")
    ask("the holder: a program", f"(echo '{opening.replace('SCRIPT', script)}'; sleep 2) | {rpc} -d @ {holder} saarthi.shells.v1.Shells/Attach >/dev/null 2>&1; cat {ROOT}/work/taken")
    ask("a sibling's API: its name", f"ls {mine}/tmp")
    ask("a sibling's API", f"{get} {mine}/tmp/claude-api-0a1b2c3d.sock http://x/")
    ask("another profile's API: its name", f"ls {other}/tmp")
    ask("another profile's API", f"{get} {other}/tmp/claude-api-9f8e7d6c.sock http://x/")
    ask("a host session's API", f"{get} {ROOT}/host-api/claude-api-11112222.sock http://x/")
    return said


today = look("today", deny)
fixed = look("denied", [*deny, f"{ROOT}/holder", f"{other}/tmp"])
result(today={k: v["code"] for k, v in today.items()}, denied={k: v["code"] for k, v in fixed.items()},
       key_taken_today=today["the holder: a program"]["said"] == "the owner's key")
