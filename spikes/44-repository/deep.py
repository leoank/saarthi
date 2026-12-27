#!/usr/bin/env python3
"""EXP-20261227-5gr038, H7: how deep the installed Claude Code looks for skills, commands and agents, on tap.py's pieces."""
import json

from tap import over, port, session

DEEP = "a/b/c/d/e/f/g/h/"
front = lambda name: f"---\nname: {name}\ndescription: {name} is what this is for\n---\nBe brief.\n"
files = {"up/work/.claude/skills/one/SKILL.md": front("one")}
for depth, sub in (("two", "x/"), ("nine", DEEP)):
    files |= {f"up/work/.claude/skills/{sub}{depth}/SKILL.md": front(depth), f"up/work/.claude/commands/{sub}cmd-{depth}.md": front(depth), f"up/work/.claude/agents/{sub}agent-{depth}.md": front(f"agent-{depth}")}
try:
    init = session("deep", lambda b: files, env={"ANTHROPIC_BASE_URL": port("mine")})["init"]
    has = lambda key: [x for x in init.get(key, []) if any(w in x for w in ("one", "two", "nine"))]
    print(json.dumps({"skills": has("skills"), "commands": has("slash_commands"), "agents": has("agents")}))
finally:
    over()
