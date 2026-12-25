#!/usr/bin/env python3
"""EXP-20261225-bey1ps, step 3, and EXP-20261225-bey2j1, step 4: turn.py in the machine of vm.nix, its API socket carried there by ssh
from the deployed `saarthi run` on this Mac. DIR=<vm.sh's folder> f2_turns.py <way>:<turn|interrupt>..."""
import json, os, sys

from sandbox import ROOT, account

DIR, PORT = os.environ["DIR"], os.environ.get("PORT", "22033")
os.makedirs(f"{ROOT}/work")
for arg in sys.argv[1:]:
    way, what = arg.split(":")
    sock = f"/home/tester/api-{way}-{os.getpid()}.sock"
    ssh = ["/usr/bin/ssh", "-F", "/dev/null", "-T", "-i", f"{DIR}/key", "-p", PORT, "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null",
           "-o", "LogLevel=ERROR", "-o", "IdentitiesOnly=yes", "-o", "IdentityAgent=none", "-R", f"{sock}:@API@", "tester@127.0.0.1",
           f"python3 spike/turn.py {way} {sock} {what}; rm -f {sock}"]
    out, err = account(f"{way}-{what}", ssh, timeout=300)
    print(json.dumps(out[-1] if out else {"way": way, "err": err}, indent=1), flush=True)
