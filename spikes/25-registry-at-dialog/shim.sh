#!/usr/bin/env bash
# What `saarthi run --command` starts: it strips CLAUDE* from its child, so the scratch config directory is set here.
export CLAUDE_CONFIG_DIR=$EXP_CFG
exec claude "$@"
