#!/usr/bin/env bash
# What `saarthi run --command` starts. It strips CLAUDE* from its child, so the scratch config directory is set here;
# nothing lands in ~/.claude. A spawned session has pipes, as the node gives one it starts; another the wrapper's PTY.
export CLAUDE_CONFIG_DIR=$EXP_CFG
[ "$EXP_KIND" = wrapped ] && exec claude "$@"
claude "$@" <"$EXP_ROOT/in" 2>"$EXP_ROOT/err" >"$EXP_ROOT/out"
