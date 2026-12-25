#!/usr/bin/env bash
# What `saarthi run --command` starts, in one of three ways ($EXP_KIND). `saarthi run` strips CLAUDE*
# from its child, so the scratch config directory is set here; nothing lands in ~/.claude.
export CLAUDE_CONFIG_DIR=$EXP_CFG
case $EXP_KIND in
wrapped) exec claude "$@" ;; # on the wrapper's own PTY
hand) # in a terminal of its own: `saarthi run` is only what gives it an account
  tmux -L "$EXP_NAME" -f /dev/null new-session -d -x 160 -y 50 claude "$@"
  while tmux -L "$EXP_NAME" has-session 2>/dev/null; do sleep 0.3; done ;;
spawned) # pipes, as the node gives a session it starts
  claude "$@" <"$EXP_ROOT/in" 2>"$EXP_ROOT/err" >"$EXP_ROOT/out" ;;
esac
