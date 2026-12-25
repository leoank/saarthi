#!/usr/bin/env python3
"""What `saarthi run --command` starts for a session in a box: $EXP_CMD, a JSON list, with stdin, stdout and stderr on
the files of $EXP_IO, and the account's variables put into the policy $EXP_POLICY when there is one. The account's
token is a dummy (ADR-0051); anything else ends it here, so no credential is written."""
import json, os, subprocess, sys

env = {k: os.environ[k] for k in ("CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_UNIX_SOCKET", "ANTHROPIC_BASE_URL")}
assert env["CLAUDE_CODE_OAUTH_TOKEN"] == "saarthi-proxied", "not a session under a hub account"
if policy := os.environ.get("EXP_POLICY"):
    p = json.load(open(policy))
    p["env"] = {**env, **p["env"]}
    if p["network"] != "open":  # its own API socket, which the node would have put in the profile's tmp/
        p["readwrite"].append(env["ANTHROPIC_UNIX_SOCKET"])
    json.dump(p, open(policy, "w"))
io = os.environ["EXP_IO"]
cmd = [a.replace("@API@", env["ANTHROPIC_UNIX_SOCKET"]) for a in json.loads(os.environ["EXP_CMD"])]
sys.exit(subprocess.run(cmd, stdin=open(f"{io}/in"), stdout=open(f"{io}/out", "w"), stderr=open(f"{io}/err", "w")).returncode)
