#!/usr/bin/env python3
"""EXP-20261229-7p3mmd: whether `--bare`, which runs nothing by itself, can be told where the commands are; and what else of a
person's or a project's could run: what is left when one of the settings of ours is not there."""
from world import *

NO_TRAFFIC = {"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}
OFF = {"disableAllHooks": True, "apiKeyHelper": "", "awsAuthRefresh": "", "awsCredentialExport": "", "otelHeadersHelper": "", "env": {"CLAUDE_CODE_ENABLE_TELEMETRY": "0"}}
QUIET = ["--no-session-persistence", "--strict-mcp-config", "--settings", json.dumps(OFF)]
w = World("bare")
plain = second(w, *QUIET, env=NO_TRAFFIC, ends="term")
shown("all of it off", plain)
for what, flags in [("--bare --add-dir the project", ["--bare", "--add-dir", w.work]), ("and the configuration's own", ["--bare", "--add-dir", w.work, w.config]),
                    ("and a folder with a .claude", ["--bare", "--add-dir", w.side]), ("--bare --plugin-dir", ["--bare", "--plugin-dir", w.plug])]:
    shown(what, second(w, *flags, env=NO_TRAFFIC, lingers=2, ends="term"), plain)
print("\n=== with more in the environment")
for k, v in [("ANTHROPIC_API_KEY", "sk-ant-none"), ("CLAUDE_CODE_USE_VERTEX", "1"), ("CLAUDE_CODE_SIMPLE", "1"), ("CLAUDE_CODE_SYNC_PLUGIN_INSTALL", "1"), ("FORCE_AUTOUPDATE_PLUGINS", "1")]:
    shown(k, second(w, *QUIET, env={**NO_TRAFFIC, k: v}, lingers=2, ends="term"), plain)
print("\n=== ended in the middle of its start")
for after in (0.2, 0.5, 0.8, 1.1):
    was = w.files()
    p = confined([CLAUDE, "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", *QUIET], {**w.env, **NO_TRAFFIC}, w.work, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(after)
    os.killpg(p.pid, signal.SIGTERM)
    t0 = time.time()
    p.wait()
    now = w.files()
    note(f"after {after} s", f"gone in {time.time() - t0:.2f} s", "left", sorted(now.keys() - was.keys()) or "nothing", "changed", sorted(k for k in was if now.get(k) != was[k]) or "nothing")
