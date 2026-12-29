#!/usr/bin/env python3
"""EXP-20261229-26appq: the same Pi, whose settings have it keep little, so that there is something to compact."""
import json

from pi_common import AGENT, WORK, begin, log, note, records, tries

json.dump({"compaction": {"enabled": True, "keepRecentTokens": 20, "reserveTokens": 100}}, open(f"{AGENT}/settings.json", "w"))
LONG = "do: say " + "a long answer about nothing " * 40


def talks(p, n=2):
    for i in range(n):
        tries(p, f"{LONG} {i}")


p = begin("compact")
talks(p)
tries(p, "", 3, "compact")
note("the events whole", [v for v in p.seen if v["type"].startswith("compaction")])
note("the record whole", [e for e in records(p) if e["type"] == "compaction"])
tries(p, "", 3, "get_session_stats")
tries(p, "do: say after it")
talks(p)
tries(p, "", 3, "compact", customInstructions="keep the numbers")
note("what was asked for it", [e["said"][-1][1][-300:] for e in log()[-2:]])
print("\n=== at work")
talks(p)
at = len(p.seen)
p.ask("prompt", message="do: slow 5 an answer that takes long ;; echo", streamingBehavior="steer")
p.until(lambda v: v.get("type") == "message_update", 10, at)
tries(p, "", 10, "compact")
note("how the turn ended", [v for v in p.seen[at:] if v["type"] in ("agent_settled",)], [v["message"].get("stopReason") for v in p.seen[at:] if v["type"] == "message_end"])
tries(p, "do: say and after that")
print("\n=== a model that fails, and one that takes its time")
talks(p)
p.say({"id": "slow", "type": "compact", "customInstructions": "do: slow 6 a summary"})
p.until(lambda v: v.get("type") == "compaction_start", 5, len(p.seen) - 1)
at = len(p.seen)
tries(p, "do: say beside it", 12)
note("the compact beside it", p.until(lambda v: v.get("id") == "slow", 15, 0)[0])
talks(p)
p.say({"id": "cut", "type": "compact", "customInstructions": "do: slow 6 a summary"})
p.until(lambda v: v.get("type") == "compaction_start", 5, at)
import time; time.sleep(1)
note("abort", p.ask("abort"))
note("the one that was broken off", p.until(lambda v: v.get("id") == "cut", 15, 0)[0], [v for v in p.seen if v["type"] == "compaction_end"][-1])
talks(p)
tries(p, "", 20, "compact", customInstructions="do: fail 400 9 | say x")
p.close()
