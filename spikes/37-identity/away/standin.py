#!/usr/bin/env python3
"""A stand-in for claude: takes its arguments and stream, writes a transcript, and asks its hooks before "Bash"."""
import datetime, json, os, re, sys, urllib.request, uuid

args = sys.argv[1:]
arg = lambda name: args[args.index(name) + 1] if name in args else None
sid = arg("--session-id") or arg("--resume")
hooks = json.loads(arg("--settings") or "{}").get("hooks", {})
cwd = os.getcwd()
file = f"{os.environ['CLAUDE_CONFIG_DIR']}/projects/{re.sub('[^A-Za-z0-9]', '-', cwd)}/{sid}.jsonl"
os.makedirs(os.path.dirname(file), exist_ok=True)
last = None


def hook(event, **more):
    for h in (h for e in hooks.get(event, []) for h in e["hooks"] if h.get("url")):
        body = {"hook_event_name": event, "session_id": sid, "transcript_path": file, "cwd": cwd, "permission_mode": "default", **more}
        r = urllib.request.Request(h["url"], json.dumps(body).encode(), {"Content-Type": "application/json"})
        return json.loads(urllib.request.urlopen(r, timeout=300).read() or "{}")
    return {}


def line(kind, content, **message):
    global last
    now = datetime.datetime.now(datetime.timezone.utc).isoformat().replace("+00:00", "Z")
    new = str(uuid.uuid4())
    out = {"type": kind, "uuid": new, "parentUuid": last, "sessionId": sid, "timestamp": now, "cwd": cwd, "isSidechain": False,
           "version": "2.1.354", "message": {"role": kind, "content": content, **message}}
    last = new
    with open(file, "a") as f:
        f.write(json.dumps(out) + "\n")


def says(text):
    line("assistant", [{"type": "text", "text": text}], id=f"msg_{uuid.uuid4().hex[:12]}", model="stand-in", stop_reason="end_turn",
         usage={"input_tokens": 1, "output_tokens": 1})


hook("SessionStart", source="startup")
for raw in sys.stdin:
    said = json.loads(raw)
    if said.get("type") == "control_request":
        print(json.dumps({"type": "control_response", "response": {"subtype": "success", "request_id": said["request_id"], "response": {}}}), flush=True)
    if said.get("type") != "user":
        continue
    text = said["message"]["content"]
    text = text if isinstance(text, str) else "".join(b.get("text", "") for b in text)
    print(json.dumps({"type": "system", "subtype": "init", "session_id": sid, "cwd": cwd, "permissionMode": "default"}), flush=True)
    hook("UserPromptSubmit", prompt=text)
    line("user", text)
    reply = text.split()[-1]
    if "Bash" in text:
        sum_ = re.search(r"print\((\d+)\*(\d+)\)", text)
        answer = hook("PermissionRequest", tool_name="Bash", tool_input={"command": sum_.group(0)})
        allowed = answer.get("hookSpecificOutput", {}).get("decision", {}).get("behavior") == "allow"
        reply = str(int(sum_.group(1)) * int(sum_.group(2))) if allowed else "refused"
    says(reply)
    hook("Stop", stop_hook_active=False, last_assistant_message=reply)
    print(json.dumps({"type": "result", "subtype": "success", "is_error": False, "result": reply, "session_id": sid}), flush=True)
