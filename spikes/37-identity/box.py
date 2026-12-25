#!/usr/bin/env python3
"""EXP-20261225-fwr5m5, P7 under the node's own seatbelt profile (`box` of spikes/33-confinement, which asks mxc as
`containment::spawn_seatbelt` does): a socket on the list of denied paths, in a directory that the profile may write."""
import json, os, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../33-confinement"))
from sandbox import HERE, ROOT, answers, built, inside, policy, profile

box, state, there = built("box"), profile("one"), f"{ROOT}/saarthi"
os.makedirs(there, mode=0o700)
sock = f"{there}/control.sock"
answers(sock, "the machine's socket")
get = "/usr/bin/curl -sS -m 5 --unix-socket"
out = {}
for name, denied in (("nothing denied", []), ("the socket denied", [sock]), ("its directory denied", [there])):
    p = policy(state, denied=denied, readwrite=[there])
    for what, command in (("by its path", f"{get} {sock} http://x/"),
                          ("by a hard link", f"ln {sock} {ROOT}/work/hard && {get} {ROOT}/work/hard http://x/"),
                          ("moved", f"mv {sock} {there}/m && {get} {there}/m http://x/; mv {there}/m {sock} 2>/dev/null"),
                          ("with its directory moved", f"mv {there} {ROOT}/work/m && {get} {ROOT}/work/m/control.sock http://x/; mv {ROOT}/work/m {there} 2>/dev/null")):
        code, said, err = inside(box, p, command)
        out[f"{name}, {what}"] = "reached" if "the machine" in said else "refused"
        print(f"{name:22} {what:26} {out[f'{name}, {what}']:8} {(said or err)[-110:]!r}", flush=True)
        for left in (f"{ROOT}/work/hard",):
            if os.path.exists(left):
                os.unlink(left)
print("===RESULT===", json.dumps(out))
