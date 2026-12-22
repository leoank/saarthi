"""EXP-20261222-e14df0 RUN B, the part run inside `saarthi run`: a `claude -p` stream-json
session on the `opus` alias, `list_models`, a turn, `set_model` to a full id, a turn; then a
one-shot `claude -p --model <full id>`. Prints what each answered; the transcripts' models."""
import glob, json, os, subprocess, sys, tempfile, uuid
OPUS, SONNET = sys.argv[1], sys.argv[2]
os.chdir(tempfile.mkdtemp())
sid = str(uuid.uuid4())
p = subprocess.Popen(["claude", "-p", "--input-format", "stream-json", "--output-format", "stream-json",
                      "--verbose", "--model", "opus", "--session-id", sid],
                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
def send(o): p.stdin.write(json.dumps(o) + "\n"); p.stdin.flush()
def until(pred):
    for line in p.stdout:
        try: m = json.loads(line)
        except ValueError: continue
        if pred(m): return m
def control(subtype, **kw):
    rid = f"x-{subtype}"
    send({"type": "control_request", "request_id": rid, "request": {"subtype": subtype, **kw}})
    return until(lambda m: m.get("type") == "control_response" and m["response"].get("request_id") == rid)["response"]
def turn(text):
    models = []
    send({"type": "user", "message": {"role": "user", "content": text}})
    def done(m):
        if m.get("type") == "assistant": models.append(m["message"].get("model"))
        return m.get("type") == "result"
    r = until(done)
    return models, (r or {}).get("is_error"), (r or {}).get("result", "")[:120]
out = {}
cat = control("list_models")
out["list_models"] = [{k: m.get(k) for k in ("value", "resolvedModel", "displayName", "supportedEffortLevels")}
                      for m in (cat.get("response") or {}).get("models", [])]
out["alias_turn"] = turn("Reply with just the word one.")
out["set_model_full_id"] = control("set_model", model=OPUS)
out["full_id_turn"] = turn("Reply with just the word two.")
p.stdin.close(); p.wait(timeout=60)
tr = glob.glob(os.path.expanduser(f"~/.claude/projects/*/{sid}.jsonl"))
out["transcript_models"] = [json.loads(l)["message"].get("model") for l in open(tr[0])
                            if '"type":"assistant"' in l.replace(" ", "")] if tr else None
one = subprocess.run(["claude", "-p", "--model", SONNET, "--output-format", "json", "Reply with just the word three."],
                     capture_output=True, text=True, stdin=subprocess.DEVNULL)
try:
    j = json.loads(one.stdout); out["cli_full_id"] = {"is_error": j.get("is_error"), "result": j.get("result", "")[:120],
                                                      "models": sorted((j.get("modelUsage") or {}).keys())}
except ValueError:
    out["cli_full_id"] = {"exit": one.returncode, "stderr": one.stderr[-300:]}
print(json.dumps(out, indent=1))
