#!/usr/bin/env bash
# EXP-20261226-ktshq6, P1, P2 and P4: which of saarthi's variables do a command, a hook and an MCP server have that a real claude starts?
# By the deployed `saarthi run`, under an account of the hub's, one turn of haiku.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${YAJNA_RUN_DIR:-$here/live}; mkdir -p "$out"
export EXP; EXP=$(cd "$(mktemp -d)" && pwd -P); mkdir -p "$EXP"/{home,config,work}
echo 'export SAARTHI_HUB=http://from-the-shells-file:1' >"$EXP/home/.zshrc"
cat >"$EXP/settings.json" <<J
{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "env | grep ^SAARTHI | sort > $EXP/hook"}]}]}}
J
echo "{\"mcpServers\": {\"stub\": {\"command\": \"$(command -v python3)\", \"args\": [\"$here/server.py\", \"$EXP/server\"]}}}" >"$EXP/mcp.json"
cd "$EXP/work"
env -i HOME="$HOME" USER="$USER" PATH="$PATH" SHELL=/bin/zsh TERM=xterm-256color LANG=C.UTF-8 EXP="$EXP" SAARTHI_SOCKET=/nowhere/its.sock \
  saarthi run --command "$here/shim.sh" -- -p "Run this command once with Bash, exactly as it is, and then say done: env | grep ^SAARTHI | sort > $EXP/bash" \
  --model haiku --max-turns 3 --settings "$EXP/settings.json" --mcp-config "$EXP/mcp.json" --strict-mcp-config \
  --allowedTools "Bash" >"$EXP/said" 2>&1 || true
for who in bash hook server; do echo "== $who"; cat "$EXP/$who" 2>/dev/null || echo "(nothing)"; done | tee "$out/found.txt"
tail -c 300 "$EXP/said"
echo "$EXP"
