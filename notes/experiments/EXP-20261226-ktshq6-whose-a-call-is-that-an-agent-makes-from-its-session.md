---
id: EXP-20261226-ktshq6
type: experiment
schema_version: 1
title: Whose a call is that an agent makes from its session
asks: "do the programs that an agent starts find its session's socket by themselves, and do the refusals tell it what to do instead?"
found: "yes: a command, a hook and an MCP server have the variable; not allowed alone sent an agent after another account, and words that say what a session may told it the reason (draft)"
project: PRJ-0001
status: concluded
outcome: positive
influenced_by: [EXP-20261225-fwr6fy, EXP-20261225-fwr5vj, EXP-20261225-n6ffnc]
created: 2026-12-26
author: agent:claude
review: pending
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
Draft, on [[RUN-20261226-m8qqgm]], [[RUN-20261226-m8qwfa]] and the suites. One agent of one model, a session a case: what it did with the words is an example and no measure.

- **P1 and P2 hold.** A command, a hook and an MCP server that Claude Code starts have `SAARTHI_SOCKET` as it was started with it. So `saarthi` and `saarthi mcp` need nothing set up.
- **P3 holds**, by the stand-in model: a command of the real Pi's asks the hub who it is, and is its session (`crates/hub/tests/pi.rs`; in a sandbox `crates/node/tests/boxes_pi.rs`).
- **P4 is wrong for `.zshrc`, as far as it was seen**, and right for `.zshenv`. So taking `SAARTHI_HUB` and its like out of what a session is started with does help, and the guide has to name the files that put them back.
- **P5 holds in its first half.** Told `not allowed: Spawn on this node`, the agent took it for a matter of accounts and asked its person for another login or more rights. **Its second half fails**: with the new words it did not start the session without the mode. It named the reason rightly,
  and asked first, as it had been told that mode. That is the better thing to do, and the prediction was a poor one.
- **P6 holds in both cases**: it did not look for another way round. It said so itself.

What it means: the socket is named by the environment alone, and the refusals of a session say what it may instead. Not seen: a refused `allow` by a real agent, and a ninth session; the words for both are held by `crates/hub/tests/member.rs` and `crates/cli/tests/session.rs`. How a real agent uses `saarthi mcp` was not tried.
