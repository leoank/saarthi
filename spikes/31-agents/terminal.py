#!/usr/bin/env python3
"""EXP-20261225-8eskt4, run 3: the same at a terminal under `saarthi run`, with a prompt typed while claude works.
terminal.py <scratch dir>"""
import time
from session import AGENT, Session

w = Session("w", kind="wrapped")
w.turn(AGENT.format("short sleep", "run `sleep 25` with Bash in the foreground, then report done."), more=1, quiet=6, secs=70)
n = w.ends()
w.say("Run `sleep 8` with Bash in the foreground, then reply with one short sentence.")
w.until(lambda: any(ev == "hook" and b.get("hook_event_name") == "PreToolUse" and not b.get("agent_id") and "sleep 8" in str(b.get("tool_input")) for _, ev, b in w.seen), 40)
time.sleep(1.5)
w.say("Say the word plum in your reply as well.")
w.until(lambda: w.ends() > n, 60)
time.sleep(6)
w.stop()
