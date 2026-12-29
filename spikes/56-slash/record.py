#!/usr/bin/env python3
"""EXP-20261229-26appq, H11 to H13: what Pi's record has of a template and a skill, and what an extension hears of what was typed; and Claude Code's record.
    record.py pi|claude"""
import json, os, sys, time

if sys.argv[1] == "claude":
    import headless as h
    p = h.begin("claude-record")
    for text in ["/greet", "/greet Ada and more", "/mine", "/mine with words", "/project"]:
        had = len(h.records(p))
        h.say(p, text)
        at = len(p.seen)
        p.until(lambda v: v.get("type") == "result", 20, at)
        time.sleep(1)
        print(f"\n== {text!r}")
        for e in h.records(p)[had:]:
            if e["type"] == "user":
                h.note("record", h.short(e))
    p.close()
    raise SystemExit

from pi_common import AGENT, ROOT, WORK, note, put
from pi import Pi

put(f"{ROOT}/hears.js", """
export default function (pi) {
  const say = (ctx, what) => ctx.ui.notify("HEARS " + JSON.stringify(what));
  let n = 0;
  pi.on("input", (e, ctx) => say(ctx, ["input", e.text.slice(0, 60), e.streamingBehavior ?? "idle", e.source]));
  for (const at of ["message_start", "message_end"])
    pi.on(at, ({ message: m }, ctx) => {
      if (m.role !== "user") return;
      const text = typeof m.content === "string" ? m.content : m.content.map((c) => c.text ?? "").join("");
      say(ctx, [at, text.slice(0, 60)]);
      pi.appendEntry("test:" + at, { n: n++ });
    });
  pi.on("agent_settled", (e, ctx) => say(ctx, ["settled", e.aborted === true]));
}
""")
f = f"{ROOT}/record.session.jsonl"
put(f, json.dumps({"type": "session", "version": 3, "id": "00000000-0000-4000-8000-000000000001", "timestamp": "2026-12-29T00:00:00.000Z", "cwd": WORK}) + "\n")
p = Pi("record", "--session", f, "--no-extensions", "--extension", "builtin:mcp", "--extension", f"{ROOT}/hears.js", "--no-approve")
lines = lambda: [json.loads(l) for l in open(f)][1:]


def shows(what, at, had):
    print(f"\n== {what}")
    for v in p.seen[at:]:
        if v.get("method") == "notify" and v["message"].startswith("HEARS"):
            note("hears", v["message"][6:])
        if v["type"] == "response" and v.get("command") in ("prompt", "clear_queue", "abort"):
            note("answer", v["command"], v.get("data") or v.get("error") or v["success"])
    for e in lines()[had:]:
        m = e.get("message") or {}
        if m.get("role") == "user":
            c = m["content"]
            note("record", e["id"], "after", e["parentId"], "user", c if isinstance(c, str) else c[0]["text"])
        else:
            note("record", e["id"], "after", e["parentId"], e.get("customType") or m.get("role") or e["type"])


def sends(*texts, wait=8):
    at, had = len(p.seen), len(lines())
    for t in texts:
        p.ask("prompt", message=t, streamingBehavior="steer")
        time.sleep(.3)
    p.until(lambda v: v.get("type") == "agent_settled", wait, at)
    time.sleep(.5)
    shows(" + ".join(map(repr, texts)), at, had)


for t in ("/greet", "/greet Ada and more", "/skill:mine", "/skill:mine with words", "say it plainly", "/nosuchthing"):
    sends(t)
sends("do: slow 3 a long answer", "/greet Bo", "/skill:mine two", "and a plain one", wait=20)
at, had = len(p.seen), len(lines())
for t in ("do: slow 5 a long answer", "/greet Cy"):
    p.ask("prompt", message=t, streamingBehavior="steer"); time.sleep(.5)
p.ask("clear_queue"); p.ask("abort"); time.sleep(2)
shows("let go", at, had)
sends("/greet after that")
p.ask("set_model", provider="openai", modelId="gpt-5.5")
json.dump({}, open(f"{AGENT}/models.json", "w"))
sends("/skill:mine once more")
p.close()
