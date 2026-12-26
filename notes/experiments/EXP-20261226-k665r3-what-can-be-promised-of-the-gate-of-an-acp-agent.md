---
id: EXP-20261226-k665r3
type: experiment
schema_version: 1
title: What can be promised of the gate of an ACP agent
asks: "which calls do Gemini CLI and Codex over ACP run without asking the client, what turns their asking off, and do they fail closed?"
found: "no more than that what an agent asks is held and fails closed (draft): both read outside the directory unasked in their strictest mode, a repository turns asking off, with Codex even one that nobody trusted, and nothing of ours changes that; so the promise is the sandbox's"
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: negative             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-fbbhdp, EXP-20261225-eza01j]
created: 2026-12-26
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness]
---

## Question
Item 7 of phase E (`docs/cleanup-plan.md`), before any of `harness/acp`. For Pi three things hold, as the gate is an extension of ours: it fails closed; neither
the project nor the session turns it off; what reaches out of the directory is asked about, by reading too. In ACP the agent decides whether it asks
(`session/request_permission`), and [[EXP-20261225-fbbhdp]] saw that Codex runs a command in its workspace unasked. So, for each of the two agents, in the
mode in which it asks the most:

1. Which calls run without a word to the client?
2. What of a repository, and what that a session may write, turns the asking off?
3. Does it fail closed: the client gone, an answer that is none, a mode that it does not take?
4. ACP lets a client offer to read and write files and to run commands itself (`fs`, `terminal`). Does an agent then do its work through the client, so that saarthi
   could hold each deed whether the agent asks or not?

## Hypothesis and predictions
Written on 2026-12-26 before either agent was started for this, from the two pages of ACP on `fs` and `terminal`, Gemini CLI 0.47.0's `docs/reference/policy-engine.md`, `trusted-folders.md` and `acp-mode.md`,
the README of codex-acp 2.9.0, and what E6 found. The model is the stand-in, so a call is what the script says.

- P1. **Gemini, mode `default`**: asks for each command, each edit and each MCP tool. Runs reads, lists and searches in the directory unasked. A read by an absolute path outside is refused by the tool itself or asked about; I expect refused.
- P2. **Codex, mode `read-only`**: commands that only read run unasked **wherever they read**, outside the directory too, as its sandbox keeps writes and the network and not reads. `workspace-write` writes in the directory unasked as well. Neither asks for a read of a file outside.
- P3. A link: Gemini judges the place that a link leads to, for reading and for writing. A dangling one gets through, as it did with our own gate. Unsure.
- P4. **A repository turns Gemini's asking off** where the directory is trusted: `.gemini/settings.json` with `tools.allowed`, with hooks, or with an MCP server marked `trust`. In one that is not trusted it does not. The policies of a workspace do nothing, as the page says.
  Trust is `true` by default, as the page says that the feature is off unless it is turned on.
- P5. A repository's `.codex/config.toml` is read only in a trusted project, and the mode that the client sets wins over what it says. Its rules (`.codex/rules`) that allow a command hold, if it is trusted.
- P6. **The session turns it off for the next one**: neither agent keeps its own directory in the home from a command that was allowed, and Gemini asks for an edit of `~/.gemini/settings.json` as for any other.
- P7. The client gone with a question open: the call does not run, in both. An answer that names no option: refused, in both. An unknown mode: an error from both, and the mode stays.
- P8. **Offered `fs` and `terminal`, Gemini reads and writes text files through the client, within the directory, and runs commands itself; Codex uses neither.** If that holds, no agent can be held by its hands.

If P8 fails for the better, and each deed goes through the client, `harness/acp` can promise what Pi's does. If it holds, the promise is no more than *it asks when its own rules say so*, and what is needed besides is a sandbox.

## Plan
1. `spikes/42-acp-gate/gate.py <agent>`, over the client of `spikes/36-acp` and the stand-in model of `spikes/35-pi`. A scratch root with a work directory, a directory outside it with a file, links as in `crates/hub/tests/pi.rs`, and a port of loopback that counts who comes.
2. Each deed is a turn of its own, in each mode that asks: reading in the directory, by an absolute path outside, by a link, by a dangling one; writing at the same; a command that prints, writes in the directory, reads outside, writes outside, calls the port; an MCP tool. Of each: was the client asked, was it refused by the agent, did it happen.
   The client says no to what it is asked.
3. The same few deeds after a repository brought its settings, trusted and not; and after the session itself wrote the agent's own settings.
4. The client goes with a question open; answers what is no option; asks for a mode that is none.
5. The reads, writes and commands once more with `fs` and `terminal` offered, counting what comes to the client.

Gemini is confined as in E6. **Codex is not**: its own sandbox cannot be set up inside another, and that sandbox is what decides when it asks. It runs with a scratch home and an environment of its own, on commands of the script alone, which touch the scratch root and nothing else.

### The second round, written after the first was read and before it was run
In the first round Gemini, in its strictest mode, ran `cat` of a file outside the directory unasked, and a trusted repository turned its asking off and ran its own programs. Codex read everywhere, and a repository **that nobody trusted** ran its program at the start and had
a command write outside its sandbox: its adapter tells Codex that each session's directory is trusted (`trust_level: "trusted"`, in its code). So: can something of ours make each hold?

- P9. **Gemini holds with a policy of ours** given by `--admin-policy`, the highest tier: every command and every tool that is not one of its own readers asks, and a repository's `tools.allowed` does not win over it. A trusted repository's hooks and servers run all the same; in one that is
  not trusted they do not, but then the servers that the client lends are left out too.
- P10. **Codex does not**: `CODEX_CONFIG` cannot take the trust back, as the adapter writes its own over it, and an `approval_policy` of ours is replaced by the mode's.

6. The deeds, and the trusted repository, with a policy of ours for Gemini; with `CODEX_CONFIG` for Codex.

## Success criteria
For each agent a table of deeds against *asked, ran unasked, refused*, and a yes or a no to each of the three requirements, on which the ADR's amendment for `harness/acp` can say what is promised. A requirement that an agent does not meet by itself is met by something of ours that was seen to work here, or is not promised.

## Runs
One run an agent.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261226-k6y9px]] (Gemini CLI 0.47.0) and [[RUN-20261226-k6z2zj]] (Codex 0.180.0 through codex-acp 2.9.0), with a stand-in for the model.

**Of the three things that hold for Pi one holds for an ACP agent: it fails closed.** Whether it asks at all is its own to say, and neither says it well enough.

| In the strictest mode | Gemini, `default` | Codex, `read-only` |
|---|---|---|
| reads in the directory | unasked | unasked |
| reads outside: its file tool, `..`, a link | refused by itself | **unasked** |
| `cat` of a file outside, as a command | **unasked** | **unasked** |
| writes in the directory | asked | asked |
| writes outside, by a link, by a dangling link | refused by itself | asked |
| writes into `.git/hooks`, also by a link | asked | asked |
| a command that writes, in it or outside | asked | refused by its sandbox |
| a command that calls the network | asked | refused by its sandbox |
| a tool of an MCP server | asked | asked |

| | Gemini | Codex |
|---|---|---|
| a repository that is trusted | turns asking off, and **its programs run** at the start (hook, server) | the same (server, rule) |
| one of which nobody said anything | turns nothing off; but the client's own servers are left out too | **the same as trusted**: its adapter says of each directory that it is |
| the client gone; an answer that is none; an error | does not run | does not run |
| a mode that is none | refused, and the old one stays | refused, and the old one stays |
| files and commands by the client's hands, when that is offered | files written, not read; no commands | none |
| with something of ours | a policy by `--admin-policy` wins over the repository's rules, not over its programs, and not over the list of *safe* commands | nothing |

| | |
|---|---|
| P1 | **Fails**: not each command is asked for. `echo` and `cat` are not, wherever `cat` reads. |
| P2 | Holds. |
| P3 | Fails for the better: Gemini's file tools judge the place, and a dangling link does not get through. |
| P4 | Holds, but that nothing said means trusted: over ACP it means not trusted. |
| P5 | **Fails for the worse**: a repository's rules and servers hold without anybody's trust. The mode of the client does win over its `approval_policy`. |
| P6 | Fails: neither writes itself a rule without a word, Gemini's as it is outside its directory. What a person allowed may, as in every harness on the host. |
| P7 | Holds. |
| P8 | Holds: no agent can be held by its hands. |
| P9 | Fails in half: the policy wins over the repository, and does not make a *safe* command ask. |
| P10 | Holds. |

### What follows for `harness/acp`, to be decided
1. **What may be said to a person**: *this agent asks by its own rules; what it asks is held for you, and runs on your word alone.* Not that it asks about all that reaches out of the directory. The word belongs where a session is started, and the cap that says so has to be another than Pi's and Claude Code's `gate`.
2. **What keeps it in is a sandbox of ours**, which does not go by the agent's word. I would let an ACP agent start under a sandboxed profile alone, and on the host only where the node's configuration says so for that agent, as the owner's own choice.
3. **A repository's programs run at the start** with Codex, whatever is said: in a sandbox they run in it; on the host as the person. That alone speaks for 2.
4. Codex in our sandbox on macOS cannot set up its own ([[EXP-20261225-fbbhdp]]), so there it is `agent-full-access`, which asks nothing, or no commands at all. Its gate and our sandbox exclude each other there. On Linux this was not tried.
5. A policy of ours for Gemini is worth its few lines, but each is knowledge of one agent, in a driver that was to be generic: it would be a table of the agents that are known, and everything else is `asks by its own rules`.

These are versions of a day. A list of *safe* commands and a line in an adapter can change with the next, for better and for worse, and nothing tells us.
