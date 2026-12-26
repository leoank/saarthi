#!/usr/bin/env bash
# What `saarthi run --command` starts. It strips CLAUDE* from its child, so the scratch directories are set here. No account of the
# hub's, no run: this machine's own login is not to be used.
[ -n "${ANTHROPIC_UNIX_SOCKET:-}" ] || { echo "no account of the hub's"; exit 9; }
export CLAUDE_CONFIG_DIR=$EXP/config HOME=$EXP/home
exec claude "$@" </dev/null
