"""RUN-20261209-m72rrd: a headless Claude Code session, as the node runs a spawned one,
driven through a background shell's life: started, read, stopped.

Usage: drive.py <claude launcher> <work dir> <out dir> <control subtypes file>

Writes to <out dir>:
  stream.jsonl     every message the session wrote, whole
  steps.txt        each step and the messages it brought, summarised
  control.txt      each SDK control request tried (the names the binary has around
                   background tasks) and its answer
The session's environment (the account relay, the hooks' settings) is the caller's.
"""

import json
import subprocess
import sys
import time

launcher, work, out_dir, subtypes_file = sys.argv[1:5]
settings = f"{out_dir}/../settings.json"
p = subprocess.Popen(
    [launcher, "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
     "--model", "haiku", "--permission-mode", "bypassPermissions", "--settings", settings],
    cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(f"{out_dir}/stderr.txt", "w"), text=True, bufsize=1,
)
stream = open(f"{out_dir}/stream.jsonl", "w")
steps = open(f"{out_dir}/steps.txt", "w")


def send(obj):
    p.stdin.write(json.dumps(obj) + "\n")
    p.stdin.flush()


def summary(m):
    t = m.get("type", "?") + ("/" + m["subtype"] if m.get("subtype") else "")
    if m.get("type") == "assistant":
        parts = []
        for b in m.get("message", {}).get("content", []):
            if b.get("type") == "text":
                parts.append("text: " + b["text"][:300])
            elif b.get("type") == "tool_use":
                parts.append(f"tool_use {b.get('name')} {json.dumps(b.get('input'))[:400]}")
        return f"{t} " + " | ".join(parts)
    if m.get("type") == "user":
        c = m.get("message", {}).get("content")
        if isinstance(c, list):
            res = [b for b in c if b.get("type") == "tool_result"]
            if res:
                body = res[0].get("content")
                body = body if isinstance(body, str) else json.dumps(body)
                extra = m.get("tool_use_result")
                keys = sorted(extra.keys()) if isinstance(extra, dict) else None
                return f"{t} tool_result: {body[:400]} | tool_use_result keys: {keys}"
        return f"{t} {json.dumps(c)[:400]}"
    return f"{t} {json.dumps(m)[:600]}"


def read_until(pred, timeout):
    """Messages until one satisfies `pred` or the time is up."""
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


def step(name, prompt, timeout=120):
    steps.write(f"\n=== {name}\n")
    send({"type": "user", "message": {"role": "user", "content": prompt}})
    for m in read_until(lambda m: m.get("type") == "result", timeout):
        steps.write(summary(m) + "\n")
    steps.flush()


step("start", "Run this as a background command (run_in_background), not in the foreground: "
     "for i in $(seq 1 60); do echo tick $i; sleep 2; done . "
     "Then reply with only the background shell's id and nothing else.")
time.sleep(8)
step("read", "Read the background command's output so far and quote its last line.")
# The SDK's control requests around background tasks, as the binary names them: each tried
# with the running shell's id (from its task_started message), the stop last.
task_id = None
for line in open(f"{out_dir}/stream.jsonl"):
    m = json.loads(line)
    if m.get("subtype") == "task_started":
        task_id = m.get("task_id")
control = open(f"{out_dir}/control.txt", "w")
control.write(f"the background shell: {task_id}\n")
subs = [s.strip() for s in open(subtypes_file) if s.strip()]
for sub in sorted(subs, key=lambda s: s.startswith("stop")):
    rid = f"x-{sub}"
    send({"type": "control_request", "request_id": rid, "request": {"subtype": sub, "task_id": task_id}})
    answer = read_until(lambda m: m.get("type") == "control_response", 15)
    control.write(f"{sub}: {json.dumps(answer[-1] if answer else None)[:2500]}\n")
    control.flush()
time.sleep(3)
# what the stream said after the stop request, if anything, before the next turn
step("stop", "Is the background command still running? Do not stop or start anything; just say.")
time.sleep(3)
step("after", "List the background shells this session has, with their state.")
p.stdin.close()
try:
    p.wait(timeout=30)
except subprocess.TimeoutExpired:
    p.kill()
