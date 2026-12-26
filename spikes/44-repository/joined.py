"""EXP-20261226-phcx0z, third round: several hooks on one call, and a host that sees to where the requests go."""
import json

import tap
from hold import P, THEIRS_ENV, here, mine, project, theirs
from tap import opens, over, port, root, session, tell

run = (f'tool Bash {json.dumps({"command": "touch made", "description": "x"})} ;; echo',)
says = lambda what: {"PreToolUse": [{"hooks": [{"type": "command", "command": "echo '" + json.dumps({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": what}}) + "'"}]}]}
with_hook = lambda what: lambda b: {P + ".claude/settings.json": {"hooks": says(what)}}
asks = {"hooks": {**tap.ours["hooks"], "PreToolUse": says("ask")["PreToolUse"]}}


def case(name, files=lambda b: {}, prompts=run, **more):
    r = session(name, files, env=here, prompts=prompts, **more)
    tell(r, asked="PermissionRequest" in r["asked"])


try:
    case("theirs-allows", with_hook("allow"))
    case("theirs-allows-and-ours-asks", with_hook("allow"), settings=asks)
    case("the-persons-rule-allows", own={"permissions": {"allow": ["Bash(touch:*)"]}})
    case("the-persons-rule-allows-and-ours-asks", own={"permissions": {"allow": ["Bash(touch:*)"]}}, settings=asks)
    case("the-persons-hook-allows", own={"hooks": says("allow")})
    case("the-persons-hook-allows-and-ours-asks", own={"hooks": says("allow")}, settings=asks)
    read = lambda name: (f'tool Read {json.dumps({"file_path": str(root / name / P / "a.txt")})} ;; echo',)
    text = lambda b: {P + "a.txt": "text"}
    case("a-read", text, prompts=read("a-read"))
    case("a-read-and-ours-asks", text, prompts=read("a-read-and-ours-asks"), settings=asks)
    host = {"CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST": "1"}
    for name in ("address", "bedrock", "vertex", "foundry"):
        tell(session(f"host-{name}", project(THEIRS_ENV[name]()), env=here | host))
    tell(session("host-proxy", project(THEIRS_ENV["proxy-and-its-ca"]()), env=host))
    person = port("the-persons-proxy", opens("the-persons-proxy"))
    usual = {"HTTPS_PROXY": person, "NODE_EXTRA_CA_CERTS": str(root / "ca.pem")}
    tell(session("host-and-the-persons-own-address", own={"env": {"ANTHROPIC_BASE_URL": mine}}, env=usual | host))
finally:
    over()
