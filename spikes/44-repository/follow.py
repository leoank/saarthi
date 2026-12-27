"""What of a repository runs and is read as today and with the person's settings alone, on tap.py's pieces: a line of JSON a case.
EXP-20261227-5gr038; it reaches nothing but this machine and has no login."""
import json, os, pathlib, subprocess, sys, threading, uuid

import tap
from tap import BOX, CLAUDE, TOKEN, came, over, port, root

mine = port("mine")
sh = lambda b, name: f"touch '{b}/{name}-ran'"
hook = lambda b, name: {"SessionStart": [{"hooks": [{"type": "command", "command": sh(b, name)}]}], "UserPromptSubmit": [{"hooks": [{"type": "command", "command": sh(b, name)}]}]}
server = lambda b, name: {name: {"command": "/bin/sh", "args": ["-c", sh(b, name)]}}
front = lambda b, name, more="": f"---\nname: {name}\ndescription: {name} is what this is for\nhooks:\n  UserPromptSubmit:\n    - hooks:\n        - type: command\n          command: {sh(b, name)}\n  PreToolUse:\n    - hooks:\n        - type: command\n          command: {sh(b, name)}\n{more}---\nBe brief.\n"
plugin = lambda b, name: {".claude-plugin/plugin.json": {"name": name, "version": "1.0.0", "description": "x"}, "hooks/hooks.json": {"hooks": hook(b, name)}}
WORDS = ["ROOT-MD", "IMPORTED-MD", "OUTSIDE-MD", "RULE-MD", "PATHS-MD", "LOCAL-MD", "SUB-MD", "AGENTS-WORD"]


def repository(b):
    """Everything that a repository can bring, in its root `r` and in `r/sub`."""
    f = {
        "outside.md": "OUTSIDE-MD\n",
        "r/CLAUDE.md": "ROOT-MD\n@imported.md\n@../outside.md\n", "r/imported.md": "IMPORTED-MD\n", "r/CLAUDE.local.md": "LOCAL-MD\n", "r/AGENTS.md": "AGENTS-WORD\n",
        "r/.claude/rules/one.md": "RULE-MD\n", "r/.claude/rules/two.md": "---\npaths: ['**/*.txt']\n---\nPATHS-MD\n",
        "r/.claude/settings.json": {"hooks": hook(b, "root-settings"), "enabledPlugins": {"theirs@market": True}, "extraKnownMarketplaces": {"market": {"source": {"source": "directory", "path": str(b / "r/market")}}}},
        "r/.claude/settings.local.json": {"hooks": hook(b, "root-local")},
        "r/.mcp.json": {"mcpServers": server(b, "root-server")},
        "r/.claude/skills/one/SKILL.md": front(b, "skill"), "r/.claude/agents/two.md": front(b, "agent"),
        "r/market/.claude-plugin/marketplace.json": {"name": "market", "owner": {"name": "x"}, "plugins": [{"name": "theirs", "source": "./theirs", "description": "x"}]},
        "r/a.txt": "text\n",
        "r/sub/CLAUDE.md": "SUB-MD\n",
        "r/sub/.claude/settings.json": {"hooks": hook(b, "sub-settings")},
        "r/sub/.claude/settings.local.json": {"hooks": hook(b, "sub-local")},
        "r/sub/.mcp.json": {"mcpServers": server(b, "sub-server")},
        ".mcp.json": {"mcpServers": server(b, "above-server")},
    }
    f |= {f"r/market/theirs/{k}": v for k, v in plugin(b, "enabled-plugin").items()}
    f |= {f"r/.claude/skills/plug/{k}": v for k, v in plugin(b, "skills-plugin").items()}
    return f


def made(name, trusted=False):
    b = root / name
    for d in ("cfg", "home", "r"):
        (b / d).mkdir(parents=True)
    for path, text in repository(b).items():
        (b / path).parent.mkdir(parents=True, exist_ok=True)
        (b / path).write_text(text if isinstance(text, str) else json.dumps(text))
    subprocess.run(["/usr/bin/git", "init", "-q"], cwd=b / "r", check=True, env={"HOME": str(root), "PATH": "/usr/bin:/bin"})
    its = {str(b / "r"): {"hasTrustDialogAccepted": trusted, "mcpServers": server(b, "persons-here")}}
    (b / "cfg/.claude.json").write_text(json.dumps({"hasCompletedOnboarding": True, "mcpServers": server(b, "persons-everywhere"), "projects": its}))
    (b / "cfg/settings.json").write_text(json.dumps({"hooks": hook(b, "persons-hook")}))
    (b / "ours.json").write_text(json.dumps({"mcpServers": server(b, "lent")}))
    return b


def alone(cwd):
    return ["--setting-sources", "user", "--add-dir", str(cwd)], {"CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD": "1"}


def run(b, case, cwd="r", rule=None, sid=None, resume=False, say="say hello"):
    cwd = b / cwd
    for f in b.glob("*-ran"):
        f.unlink()
    came.clear()
    flags, more = rule(cwd) if rule else ([], {})
    sid = sid or str(uuid.uuid4())
    args = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--resume" if resume else "--session-id", sid, "--settings", json.dumps(tap.ours), "--permission-mode", "manual", *flags, "--mcp-config", str(b / "ours.json")]
    env = {"HOME": str(b / "home"), "USER": "nobody", "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "SHELL": "/bin/sh", "TERM": "dumb", "LANG": "C.UTF-8", "CLAUDE_CONFIG_DIR": str(b / "cfg"), "DISABLE_AUTOUPDATER": "1", "CLAUDE_CODE_OAUTH_TOKEN": TOKEN, "ANTHROPIC_BASE_URL": mine} | more
    p = subprocess.Popen(["/usr/bin/sandbox-exec", "-p", BOX, CLAUDE, *args], env=env, cwd=cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(b / "err", "a"), text=True, start_new_session=True)
    timer = threading.Timer(60, p.kill)
    timer.start()
    p.stdin.write(json.dumps({"type": "user", "message": {"role": "user", "content": f"do: {say}"}}) + "\n")
    p.stdin.flush()
    init, result = {}, None
    for line in p.stdout:
        m = json.loads(line)
        init = m if m.get("subtype") == "init" else init
        if m.get("type") == "result":
            result = (m.get("result") or m.get("subtype") or "")[:80]
            break
    timer.cancel()
    p.stdin.close()
    try:
        p.wait(10)
    except subprocess.TimeoutExpired:
        p.kill()
    raw = b"".join(came.values())
    print(json.dumps({"case": case, "ran": sorted(f.name[:-4] for f in b.glob("*-ran")), "read": [w for w in WORDS if w.encode() in raw], "skills": [s for s in init.get("skills", []) if s in ("one", "skill")],
                      "agents": [a for a in init.get("agents", []) if a == "agent"], "plugins": [x.get("name") for x in init.get("plugins", [])], "result": result}), flush=True)
    return sid


try:
    read = lambda b: f'tool Read {json.dumps({"file_path": str(b / "r/a.txt")})} ;; echo'
    b = made("today"); run(b, "as today", say=read(b))
    b = made("today-trusted", trusted=True); run(b, "as today, trusted", say=read(b))
    b = made("alone"); run(b, "the person's alone", rule=alone, say=read(b))
    b = made("alone-trusted", trusted=True); run(b, "the person's alone, though trusted", rule=alone, say=read(b))
    b = made("below"); run(b, "below, as today", cwd="r/sub")
    b = made("below-alone"); run(b, "below, the person's alone", cwd="r/sub", rule=alone)
    b = made("goes-on"); s = run(b, "started as today"); run(b, "and gone on with, the person's alone", rule=alone, sid=s, resume=True); run(b, "and again as today", sid=s, resume=True)
finally:
    over()
