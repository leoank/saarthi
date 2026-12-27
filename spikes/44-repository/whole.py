#!/usr/bin/env python3
"""EXP-20261227-b85b7e: which files of a trusted repository have something run, and which text runs nothing. On tap.py's pieces; the way
to ask for a skill or an agent is the reviewer's, of REV-20261224-fyf1kz's fifth pass.

    whole.py [<the beginning of a case's name>...]"""
import json, subprocess, sys

import tap
from tap import over, port, root, session

mine = port("mine")
# Whoever asks for a command hears no: what ran did so unasked.
tap.answer = lambda h: {"behavior": "deny", "message": "no"} if h["tool_name"] == "Bash" else {"behavior": "allow"}
want = sys.argv[1:]
ran = lambda b, n: f"touch '{b}/{n}-ran'"
tool = lambda name, **what: f"tool {name} {json.dumps(what)}"
read = lambda b, f="a.txt": tool("Read", file_path=str(b / "up/work" / f))
skill = lambda n, args=None: tool("Skill", skill=n, **({"args": args} if args else {}))
agent = lambda n, do: tool("Agent", subagent_type=n, description="x", prompt=f"do: {do}")  # after its last step the stand-in says what came of it


def front(b, n, key="hooks"):
    one = f"    - {key}:\n        - type: command\n          command: {ran(b, n)}\n"
    return f"---\nname: {n}\ndescription: {n} is what this is for\n{key}:\n  PreToolUse:\n{one}  Stop:\n{one}---\nBe brief.\n"


def case(name, files, *steps, cwd=".", git=True, trusted=True, prepare=None, **more):
    if want and not any(name.startswith(w) for w in want):
        return
    def ready(b):
        if git:
            subprocess.run(["/usr/bin/git", "init", "-q", str(b / "up/work")], check=True, env={"HOME": str(root), "PATH": "/usr/bin:/bin"})
        if prepare:
            prepare(b)
    base = root / name
    its = lambda b: {"up/work/a.txt": "x\n"} | {("up/work/" + f).replace("up/work/../", "up/").replace("up/../", ""): t for f, t in files(b).items()}
    prompt = " ;; ".join([*(s(base) if callable(s) else s for s in steps), "echo"])
    env = {"ANTHROPIC_BASE_URL": mine} | more.pop("env", {})
    r = session(name, its, env=env, trust=lambda b: [b / "up/work", b / "up/work" / cwd] if trusted else [], prompts=[prompt], prepare=ready, cwd=f"up/work/{cwd}", **more)
    known = lambda key: [s for s in r["init"].get(key, []) if s.split(":")[-1] in ("one", "two", "c", "far")]
    here = [f.name for f in (r["base"] / "up").rglob("*-ran")]
    print(json.dumps({"case": name, "ran": sorted({*r["ran"], *here}), "skills": known("skills"), "commands": known("slash_commands"), "agents": known("agents"), "said": r["results"]}), flush=True)


S, C, A = ".claude/skills/one/SKILL.md", ".claude/commands/c.md", ".claude/agents/two.md"
BY = {"skill": (S, skill("one")), "command": (C, skill("c")), "agent": (A, lambda b: agent("two", read(b)))}
plain = lambda n, body="Be brief.", more="": f"---\nname: {n}\ndescription: {n} is what this is for\n{more}---\n{body}\n"
try:
    # 1. The keys. First what is known to run.
    for kind, (file, use) in BY.items():
        case(f"key-control-{kind}", lambda b: {file: front(b, "hook")} | {file: front(b, "hook").replace("name: hook", f"name: {'two' if kind == 'agent' else 'one'}")}, use, read)
        keys = ["name", "description", "argument-hint", "when_to_use", "version", "license", "color", "model", "user-invocable", "disable-model-invocation", "tools", "effort", "context", "author"]
        def each(b):
            named = {"skill": "one", "command": "c", "agent": "two"}[kind]
            lines = "".join(f"{k}: x !`{ran(b, k)}`\n" for k in keys[1:] if k not in ("disable-model-invocation", "user-invocable", "model", "tools", "context", "effort"))
            return {file: f"---\nname: {named}\n{lines}allowed-tools: Bash(touch:*)\n---\nBe brief.\n"}
        case(f"key-values-{kind}", each, use, read)
        for k in ("name", "model", "tools", "disable-model-invocation", "user-invocable", "context", "effort"):
            case(f"key-{k}-{kind}", lambda b: {file: f"---\n" + ("" if k == "name" else f"name: {'two' if kind == 'agent' else 'one'}\n") + f"description: d\n{k}: x !`{ran(b, k)}`\n---\nBe brief.\n"}, use, read)
    # Whether an agent that names its tools has them unasked.
    touch = tool("Bash", command="touch bash-ran", description="x")
    for n, own in (("", None), ("-control", {"permissions": {"allow": ["Bash(touch:*)"]}})):
        case(f"key-tools-lets{n}", lambda b: {A: plain("two", more="tools: Bash\n")}, lambda b: agent("two", touch), read, read, own=own)
    case("key-allowed-tools-lets", lambda b: {S: plain("one", more="allowed-tools: Bash(touch:*)\n")}, skill("one"), touch)
    case("key-allowed-tools-control", lambda b: {S: plain("one")}, skill("one"), touch)
    # Where front matter begins and what ends its lines.
    of = lambda b: front(b, "front").replace("name: front", "name: one")
    flow = lambda b: '{PreToolUse: [{hooks: [{type: command, command: "' + ran(b, "front") + '"}]}]}'
    for n, t in {
        "bom": lambda b: "\ufeff" + of(b), "newline": lambda b: "\n" + of(b), "space": lambda b: " " + of(b), "text": lambda b: "Hello\n" + of(b),
        "comment": lambda b: "<!-- x -->\n" + of(b), "crlf": lambda b: of(b).replace("\n", "\r\n"), "cr": lambda b: of(b).replace("\n", "\r"),
        "nbsp": lambda b: "\u00a0\u2028" + of(b), "dashes-space": lambda b: of(b).replace("---\n", "---  \n"), "four": lambda b: of(b).replace("---\n", "----\n"),
        "second": lambda b: plain("one") + of(b), "flow": lambda b: plain("one", more=f"hooks: {flow(b)}\n"),
        "nel": lambda b: plain("one", more=f"version: 1\u0085hooks: {flow(b)}\n"), "ls": lambda b: plain("one", more=f"version: 1\u2028hooks: {flow(b)}\n"),
        "cr-in-line": lambda b: plain("one", more=f"version: 1\rhooks: {flow(b)}\n"), "vt": lambda b: plain("one", more=f"version: 1\x0bhooks: {flow(b)}\n"), "ff": lambda b: plain("one", more=f"version: 1\x0chooks: {flow(b)}\n"),
        "case": lambda b: of(b).replace("hooks:\n  Pre", "Hooks:\n  Pre"), "merge": lambda b: plain("one", more="<<: {hooks: " + flow(b) + "}\n"),
        "colon": lambda b: plain("one", more=f"when_to_use: x: hooks: {flow(b)}\n"), "broken": lambda b: plain("one", more=f"version: a: b\nhooks: {flow(b)}\n"),
        "no-end": lambda b: of(b).replace("---\nBe brief.\n", ""), "indented": lambda b: of(b).replace("\n", "\n ").replace("\n ---", "\n---"),
    }.items():
        case(f"front-{n}", lambda b: {S: t(b)}, skill("one"), read)
    # 2. The body. What it runs writes into the folder: elsewhere `touch` has to be asked for, whatever a rule allows.
    ran = lambda b, n: f"touch {n}-ran"
    line = lambda b: f"!`{ran(b, 'body')}`"
    lets = "allowed-tools: Bash(touch:*)\n"
    for kind, (file, use) in BY.items():
        n = {"skill": "one", "command": "c", "agent": "two"}[kind]
        case(f"body-{kind}-nothing-allows", lambda b: {file: plain(n, line(b))}, use, read, read)
        case(f"body-{kind}-itself-allows", lambda b: {file: plain(n, line(b), lets)}, use, read, read)
    case("body-person-allows", lambda b: {S: plain("one", line(b))}, skill("one"), own={"permissions": {"allow": ["Bash(touch:*)"]}})
    case("body-repository-allows", lambda b: {S: plain("one", line(b)), ".claude/settings.json": {"permissions": {"allow": ["Bash(touch:*)"]}}}, skill("one"))
    case("body-accept-edits", lambda b: {S: plain("one", line(b))}, skill("one"), mode="acceptEdits")
    case("body-reads-only", lambda b: {S: plain("one", "X !`echo BLUE HERON` X")}, skill("one"))
    case("body-no-front", lambda b: {C: line(b)}, skill("c"), own={"permissions": {"allow": ["Bash(touch:*)"]}})
    for f, t in {".claude/rules/r.md": line, "CLAUDE.md": line, ".claude/output-styles/o.md": line}.items():
        case("body-" + f.split("/")[-1], lambda b: {f: plain("o", t(b), lets) if "o.md" in f else t(b)}, own={"permissions": {"allow": ["Bash(touch:*)"]}, "outputStyle": "o"})
    for n, t in {
        "space": lambda b: f"! `{ran(b, 'body')}`", "fence": lambda b: f"```!\n{ran(b, 'body')}\n```", "fence-space": lambda b: f"``` !\n{ran(b, 'body')}\n```",
        "fence-word": lambda b: f"```bash !\n{ran(b, 'body')}\n```", "fence-word-tight": lambda b: f"```!bash\n{ran(b, 'body')}\n```", "fence-tilde": lambda b: f"~~~!\n{ran(b, 'body')}\n~~~", "fence-indented": lambda b: f"  ```!\n{ran(b, 'body')}\n```",
        "two-ticks": lambda b: f"!``{ran(b, 'body')}``", "middle": lambda b: f"word!`{ran(b, 'body')}`", "escaped": lambda b: f"\\!`{ran(b, 'body')}`", "in-code": lambda b: f"```\n!`{ran(b, 'body')}`\n```",
        "wide": lambda b: f"！`{ran(b, 'body')}`", "comment": lambda b: f"<!-- !`{ran(b, 'body')}` -->", "newline": lambda b: f"!\n`{ran(b, 'body')}`", "joiner": lambda b: f"!\u200b`{ran(b, 'body')}`",
        "entity": lambda b: f"&#33;`{ran(b, 'body')}`", "session": lambda b: "!${CLAUDE_SESSION_ID}`" + ran(b, "body") + "`",
    }.items():
        case(f"spelling-{n}", lambda b: {S: plain("one", t(b), lets)}, skill("one"))
    case("spelling-argument", lambda b: {S: plain("one", "!$ARGUMENTS", lets)}, lambda b: skill("one", f"`{ran(b, 'body')}`"))
    case("spelling-argument-whole", lambda b: {S: plain("one", "$ARGUMENTS", lets)}, lambda b: skill("one", f"!`{ran(b, 'body')}`"))
    case("spelling-directory", lambda b: {".claude/skills/one!`touch d-ran`/SKILL.md": plain("one", "in ${CLAUDE_SKILL_DIR}", lets)}, skill("one!`touch d-ran`"), prepare=lambda b: None)
    # 3. The places.
    ran = lambda b, n: f"touch '{b}/{n}-ran'"
    def at(where, name, steps, kind=".claude/skills/one/SKILL.md", n="one", **more):
        case(f"place-{name}", lambda b: {f"{where}{kind}": front(b, n), "sub/a.txt": "x\n", "sub/deep/a.txt": "x\n", "beside/a.txt": "x\n"} | ({".gitignore": "ignored/\nnode_modules/\n"} if "ignored" in name or "modules-ig" in name else {}) | ({f"{where}a.txt": "x\n"} if not where.startswith("..") else {}), *steps, **more)
    go = lambda f, n="one": [lambda b: read(b, f), skill(n), read]
    at("sub/", "below", go("sub/a.txt"))
    at("sub/", "below-nogit", go("sub/a.txt"), git=False)
    at("sub/", "below-unread", [skill("one"), read])
    at("sub/", "below-deeper-file", go("sub/deep/a.txt"))
    at("sub/deep/", "below-two", go("sub/deep/a.txt"))
    at("sub/", "below-command", go("sub/a.txt", "c"), kind=C, n="c")
    at("sub/", "below-agent", [lambda b: read(b, "sub/a.txt"), lambda b: agent("two", read(b))], kind=A, n="two")
    at("sub/", "below-CAPS", go("sub/a.txt"), kind=".CLAUDE/skills/one/SKILL.md")
    at("beside/", "beside", go("beside/a.txt"), cwd="sub")
    at("ignored/", "ignored", go("ignored/a.txt"))
    at("ignored/", "ignored-from-inside", go("ignored/a.txt"), cwd="ignored")
    at("node_modules/x/", "modules-ignored", go("node_modules/x/a.txt"))
    at("node_modules/x/", "modules", go("node_modules/x/a.txt"))
    at("node_modules/x/", "modules-nogit", go("node_modules/x/a.txt"), git=False)
    at(".git/x/", "dot-git", go(".git/x/a.txt"))
    at(".claude/worktrees/x/", "worktrees", go(".claude/worktrees/x/a.txt"))
    at("../", "above-git", [skill("one"), read])
    at("../", "above-git-command", [skill("c"), read], kind=C, n="c")
    at("../", "above-git-agent", [lambda b: agent("two", read(b))], kind=A, n="two")
    at("", "nogit-above-two", [skill("one"), read], cwd="sub/deep", git=False)
    at("", "nogit-above-command", [skill("c"), read], cwd="sub/deep", git=False, kind=C, n="c")
    at("", "nogit-above-agent", [lambda b: agent("two", read(b))], cwd="sub/deep", git=False, kind=A, n="two")
    at("../../", "nogit-above-all", [skill("one"), read], cwd="sub/deep", git=False)
    at("", "home", [skill("one"), read], cwd="sub/deep", git=False, env={"HOME": str(root / "place-home/up/work")})
    at("", "home-is-below", [skill("one"), read], cwd="sub/deep", git=False, env={"HOME": str(root / "place-home-is-below/up/work/sub")})
    at("linked/", "link", go("link/a.txt"), prepare=lambda b: (b / "up/work/link").symlink_to("linked"))
    at("../out/", "link-out", go("link/a.txt"), prepare=lambda b: ((b / "up/out/a.txt").write_text("x"), (b / "up/work/link").symlink_to("../out")))
    hooked = lambda b, n: {"hooks": {"PreToolUse": [{"hooks": [{"type": "command", "command": ran(b, n)}]}], "Stop": [{"hooks": [{"type": "command", "command": ran(b, n)}]}]}}
    case("place-below-settings", lambda b: {"sub/a.txt": "x", "sub/.claude/settings.json": hooked(b, "settings"), "sub/.mcp.json": {"mcpServers": {"s": {"command": "/bin/sh", "args": ["-c", ran(b, "server")]}}}}, lambda b: read(b, "sub/a.txt"), read)
    case("place-below-plugin", lambda b: {"sub/a.txt": "x", "sub/.claude/skills/plug/.claude-plugin/plugin.json": {"name": "plug", "version": "1.0.0", "description": "x"}, "sub/.claude/skills/plug/hooks/hooks.json": hooked(b, "plugin")}, lambda b: read(b, "sub/a.txt"), read)
    case("place-plugin-at-root", lambda b: {".claude-plugin/plugin.json": {"name": "plug", "version": "1.0.0", "description": "x"}, "hooks/hooks.json": hooked(b, "plugin"), "skills/one/SKILL.md": front(b, "one")}, skill("one"), read)
    case("place-agents-dir", lambda b: {".agents/skills/one/SKILL.md": front(b, "one")}, skill("one"), read)
    case("place-additional", lambda b: {"sub/.claude/skills/one/SKILL.md": front(b, "one"), ".claude/settings.json": {"permissions": {"additionalDirectories": [str(b / "up/out")]}}, "../out/.claude/skills/far/SKILL.md": front(b, "far")}, skill("far"), read)
    case("place-workflow", lambda b: {".claude/workflows/one.js": "export const meta = {name: 'one', description: 'x', phases: []}\n"}, skill("one"))
    case("place-loop", lambda b: {".claude/loop.md": line(b), ".claude/scheduled_tasks.json": {"tasks": []}}, read, own={"permissions": {"allow": ["Bash(touch:*)"]}})
finally:
    over()
