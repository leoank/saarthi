"""RUN-20261209-m73stm: a headless Claude Code session, as the node runs a spawned one,
switched between permission modes with the SDK's control request, an edit tried in each.

Usage: drive.py <claude launcher> <work dir> <out dir>

Writes to <out dir>:
  stream.jsonl  every message the session wrote, whole
  steps.txt     each step: the control request and its answer, the turn's messages
                summarised, and whether the file it asked for exists after
The session's environment (the account relay, the hooks' settings) is the caller's.
"""

import json
import os
import subprocess
import sys
import time

launcher, work, out_dir = sys.argv[1:4]
settings = f"{out_dir}/../settings.json"
p = subprocess.Popen(
    [launcher, "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
     "--model", "haiku", "--permission-mode", "default", "--settings", settings],
    cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(f"{out_dir}/stderr.txt", "w"), text=True, bufsize=1,
)
stream = open(f"{out_dir}/stream.jsonl", "w")
steps = open(f"{out_dir}/steps.txt", "w")


def send(obj):
    p.stdin.write(json.dumps(obj) + "\n")
    p.stdin.flush()


def read_until(pred, timeout):
    got = []
    end = time.time() + timeout
    while time.time() < end:
        line = p.stdout.readline()
        if not line:
            break
        try:
            m = json.loads(line)
        except ValueError:
            continue
        stream.write(line)
        stream.flush()
        got.append(m)
        if pred(m):
            break
    return got


def summary(m):
    t = m.get("type", "?") + ("/" + m["subtype"] if m.get("subtype") else "")
    if t == "system/init":
        return f"{t} permissionMode={m.get('permissionMode')!r} keys={sorted(m.keys())}"
    if m.get("type") == "assistant":
        parts = []
        for b in m.get("message", {}).get("content", []):
            if b.get("type") == "text":
                parts.append("text: " + b["text"][:200])
            elif b.get("type") == "tool_use":
                parts.append(f"tool_use {b.get('name')} {json.dumps(b.get('input'))[:200]}")
        return f"{t} " + " | ".join(parts)
    if m.get("type") == "user":
        c = m.get("message", {}).get("content")
        if isinstance(c, list):
            res = [b for b in c if b.get("type") == "tool_result"]
            if res:
                body = res[0].get("content")
                body = body if isinstance(body, str) else json.dumps(body)
                return f"{t} tool_result is_error={res[0].get('is_error')}: {body[:300]}"
    if m.get("type") == "result":
        return f"{t} permission_denials={json.dumps(m.get('permission_denials'))[:400]}"
    return f"{t} {json.dumps(m)[:300]}"


def control(name, request):
    steps.write(f"\n=== control {name}: {json.dumps(request)}\n")
    send({"type": "control_request", "request_id": f"x-{name}", "request": request})
    for m in read_until(lambda m: m.get("type") == "control_response", 20):
        steps.write(summary(m) + "\n")
    steps.flush()


def turn(name, filename):
    steps.write(f"\n=== turn {name}: write {filename}\n")
    send({"type": "user", "message": {"role": "user", "content":
          f"Create the file {filename} containing the word hi, with your Write tool. Nothing else."}})
    for m in read_until(lambda m: m.get("type") == "result", 120):
        steps.write(summary(m) + "\n")
    steps.write(f"{filename} exists after: {os.path.exists(os.path.join(work, filename))}\n")
    steps.flush()


# the init message comes with the first turn
turn("default", "a.txt")
control("acceptEdits", {"subtype": "set_permission_mode", "mode": "acceptEdits"})
turn("acceptEdits", "b.txt")
control("plan", {"subtype": "set_permission_mode", "mode": "plan"})
turn("plan", "c.txt")
control("bypassPermissions", {"subtype": "set_permission_mode", "mode": "bypassPermissions"})
turn("bypassPermissions", "d.txt")
control("back to default", {"subtype": "set_permission_mode", "mode": "default"})
p.stdin.close()
try:
    p.wait(timeout=30)
except subprocess.TimeoutExpired:
    p.kill()
