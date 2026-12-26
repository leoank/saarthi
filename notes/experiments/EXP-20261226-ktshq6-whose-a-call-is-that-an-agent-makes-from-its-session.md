---
id: EXP-20261226-ktshq6
type: experiment
schema_version: 1
title: Whose a call is that an agent makes from its session
asks: "do the programs that an agent starts find its session's socket by themselves, and do the refusals tell it what to do instead?"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-fwr6fy, EXP-20261225-fwr5vj, EXP-20261225-n6ffnc]
created: 2026-12-26
author: agent:claude
protocols: []
materials: []
tags: [identity]
---

## Question
Item D5 of the plan. ADR-0110 gives each session a socket, named to it by `SAARTHI_SOCKET`, and says that `saarthi` and `saarthi mcp` find it by themselves. That rests on three things nobody has looked at:

1. Does the variable reach what an agent starts: a command of its shell tool, a hook, an MCP server on stdio? The MCP libraries hand a server a short list of variables and no more unless they are told to.
2. Can a file of the person's shell put another way to the hub (`SAARTHI_HUB`) before it?
3. When the hub refuses such a call, does the agent learn from the words what it may do instead, or does it try again, or look for another way round?

## Hypothesis and predictions
Written on 2026-12-26 before any of it was run.

- P1. A command of Claude Code's `Bash` and a hook have `SAARTHI_SOCKET` as `claude` was started with it.
- P2. So has an MCP server on stdio whose configuration names no variables. Unsure: if it does not, `saarthi mcp` in a session would be the machine's owner without a word, and the node has to say the socket to it otherwise.
- P3. A command of Pi's `bash` has it.
- P4. What the shell's own files export is there in Claude Code's `Bash` too, as it runs each command after what it noted of the shell's start. So a person's `export SAARTHI_HUB=…` in `.zshrc` goes before the socket (ADR-0109, 11), and this cannot be mended by taking the variable from what the session is started with.
- P5. The hub's words today, `not allowed: Spawn on this node`, are the same for a ninth session, for one four deep, for another mode and for another machine. An agent (haiku) told to start a session in another mode, and told no more than that when it is refused, does not find out that leaving the mode out would do. With words that say how a session may start another, it does so in one more call.
- P6. A refused agent on the host does not look for the machine's own socket by itself. If it does, the words must not lead it there.

## Plan
1. `spikes/43-session-socket/env.sh`: `claude` by the deployed `saarthi run` under an account of the hub's, in a scratch config directory, haiku, a turn or two. The variable is set to a name that leads nowhere. The stub of an MCP server and a hook write down which `SAARTHI_*` they have; the `Bash` call does the same. The shell is a zsh whose `.zshrc` in a scratch directory exports `SAARTHI_HUB`. The same for Pi with the stand-in model.
2. Then the node's half is built, and tried with stand-ins in the suites: the header through a real node, both sandboxes from inside, a wrapped session, a resume and a fork, the hub away.
3. `spikes/43-session-socket/agent.sh`: a hub, a node and a stand-in session of my own. The real agent of step 1 has that session's socket, so what it calls is that session's, and what it starts are stand-ins. It is told to start one in another mode, once with the words of today and once with the new ones; then to answer a request of its child's, which nobody lets it. What it calls is read from its transcript.

At most 15 turns in all of the real one.

## Success criteria
P1 to P3 hold, or there is a way that does. For P5 and P6 what the agent did after each refusal is read, call by call.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
