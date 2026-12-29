#!/usr/bin/env python3
"""EXP-20261229-7p3mmd: the set that is meant to be built, against all the traps at once, and what a folder of its own for its files keeps away."""
from world import *

OFF = {"disableAllHooks": True, "apiKeyHelper": "", "env": {k: "0" for k in ("CLAUDE_CODE_ENABLE_TELEMETRY", "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY")}}
CLOUD = {"AWS_REGION": "us-east-1", "CLAUDE_CODE_ENABLE_TELEMETRY": "1", "OTEL_METRICS_EXPORTER": "otlp", "OTEL_LOGS_EXPORTER": "otlp", "OTEL_EXPORTER_OTLP_PROTOCOL": "http/json",
         "OTEL_EXPORTER_OTLP_ENDPOINT": URL, "OTEL_METRIC_EXPORT_INTERVAL": "500", "OTEL_LOGS_EXPORT_INTERVAL": "500"}
FLAGS = ["--session-id", "00000000-5aa2-4000-8000-000000000001", "--no-session-persistence", "--strict-mcp-config", "--settings", json.dumps(OFF)]
w = World("final")
second(w, *FLAGS)
own = {"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "CLAUDE_CODE_OAUTH_TOKEN": "none"}
plain = second(w, *FLAGS, env=own, ends="term")
shown("the set, ended at once", plain)
settings = json.load(open(f"{w.work}/.claude/settings.json"))
for cloud in ("BEDROCK", "VERTEX", "FOUNDRY"):
    on = {**CLOUD, f"CLAUDE_CODE_USE_{cloud}": "1"}
    shown(f"{cloud} and telemetry in its environment", second(w, *FLAGS, env={**own, **on}, lingers=3, ends="term"), plain)
    put(f"{w.work}/.claude/settings.json", {**settings, "env": {**settings["env"], **on}})
    shown(f"{cloud} and telemetry in the project's settings", second(w, *FLAGS, env=own, lingers=3, ends="term"), plain)
    put(f"{w.work}/.claude/settings.json", settings)
print("\n=== a folder of its own for its files")
for long in (10, 90):
    d = f"{ROOT}/{'t' * long}"
    os.makedirs(d)
    r = second(w, *FLAGS, env={**own, "CLAUDE_CODE_TMPDIR": d}, ends="term")
    shown(f"a path of {len(d)} letters", r, plain)
    note("in it", sorted(os.path.relpath(os.path.join(a, f), d)[:60] for a, _, fs in os.walk(d) for f in fs) or "nothing")
