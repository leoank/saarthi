#!/usr/bin/env python3
"""EXP-20261228-0230a4, H7 and H8: what Pi says when it is started with less than its person has, as in a sandbox. PI names it."""
import json, os, uuid

from agent import HOME, WORK, Lines, confined  # run with PYTHONPATH=spikes/35-pi

own = lambda url, **more: {"providers": {"own": {"baseUrl": url, "api": "openai-completions", **more, "models": [{"id": "stand-in"}]}}}
CASES = [
    ("nothing, one's own model", "own/stand-in", {}, {}),
    ("nothing, no model", None, {}, {}),
    ("nothing, one of OpenAI's", "openai/gpt-5.5", {}, {}),
    ("nothing, one of Anthropic's", "anthropic/claude-sonnet-5", {}, {}),
    ("nothing, one that many have", "gpt-5.5", {}, {}),
    ("nothing, one that nobody has", "no-such-model", {}, {}),
    ("a key in the environment, no network", "openai/gpt-5.5", {}, {"OPENAI_API_KEY": "k"}),
    ("models.json, its address closed", "own/stand-in", {"models.json": own("http://127.0.0.1:9/v1", apiKey="k")}, {}),
    ("models.json, no key", "own/stand-in", {"models.json": own("http://127.0.0.1:9/v1")}, {}),
]
for name, model, files, env in CASES:
    at = f"{HOME}/{uuid.uuid4().hex[:6]}"
    os.makedirs(at)
    for f, v in files.items():
        json.dump(v, open(f"{at}/{f}", "w"))
    cmd = [os.environ["PI"], "--mode", "rpc", "--no-extensions", "--no-approve", *(["--model", model] if model else [])]
    p = Lines(uuid.uuid4().hex[:6], cmd, {"PI_OFFLINE": "1", "PI_CODING_AGENT_DIR": at, **env}, WORK, confined)
    try:
        p.say({"id": "s", "type": "get_state"})
        state, _ = p.until(lambda v: v.get("id") == "s", 20)
        p.say({"id": "p", "type": "prompt", "message": "do: say hello"})
        said, k = p.until(lambda v: v.get("id") == "p", 20)
        end, _ = p.until(lambda v: v.get("type") == "agent_settled", 60) if said and said.get("success") else (None, 0)
        last = [v["message"].get("errorMessage") for v in p.seen if v.get("type") == "message_end" and v["message"]["role"] == "assistant"]
    except BrokenPipeError:
        state = said = end = None
        last = []
    p.p.terminate()
    code = p.p.wait()
    m = ((state or {}).get("data") or {}).get("model") or {}
    print(f"== {name}\n   started: {bool(state)}, model {m.get('provider')}/{m.get('id')}\n   to the prompt: {(said or {}).get('error') or (said or {}).get('success')}\n   the turn: {last}\n   its errors: {open(p.err).read().strip()[:700]!r}", flush=True)
