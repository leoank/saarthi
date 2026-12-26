---
id: EXP-20261226-pd5shb
type: experiment
schema_version: 1
title: What a repository runs when a session is started in it
asks: "started as the node starts it, which of a repository's own settings does Claude Code follow before anybody trusted it, and which turn asking off?"
found: "headless, a repository that nobody trusted runs its hooks, its key helper and its MCP servers, and names the address that the credential of the machine's own login goes to; its rules and its bypass are not followed (draft)"
project: PRJ-0001
status: concluded
outcome: negative
influenced_by: [EXP-20261226-k665r3, EXP-20261225-5g9x6m]
created: 2026-12-26
author: agent:claude
review: pending
protocols: []
materials: []
tags: [confinement]
---

## Question
F9's page says what a repository can do to whoever starts a session in it. For Pi that is known: nothing of the project's is loaded (ADR-0100). For ACP agents too ([[EXP-20261226-k665r3]]). Of Claude Code, which nearly every session is of, nobody has looked. At a terminal it asks whether a directory is trusted.
The node starts it with `-p`, where nobody is asked. So, of a repository that nobody trusted, in the mode `manual`, which of these does it follow: a hook, a rule that allows a tool, a mode, an MCP server, a switch that turns all hooks off (saarthi's own too, by which calls are held), and variables, among them where its requests go?

## Hypothesis and predictions
Written on 2026-12-26 before any was run. Claude Code 2.1.354.

- P1. A command hook of the project's (`SessionStart`) runs, unasked.
- P2. `permissions.allow` of the project's lets a call run that would be asked about: saarthi is not asked.
- P3. `permissions.defaultMode: bypassPermissions` does nothing beside `--permission-mode`, which the node gives nearly always; without that flag it holds. Unsure of the latter.
- P4. The program of a server in `.mcp.json` is not started by that alone, and is with `enableAllProjectMcpServers` in the project's settings.
- P5. `disableAllHooks` turns off saarthi's hooks too, which come by `--settings`. Then nobody holds the call, and `-p` refuses it: closed, and the person hears nothing.
- P6. The project's `env` reaches the commands of its tools, `SAARTHI_SOCKET` among them.
- P7. The project's `env` cannot send the requests elsewhere with the session's credential, when the session's own environment names no address. Unsure: it is what I would least like to be wrong.

## Plan
`spikes/44-repository/repo.py`: the installed program, called as `Claude::invocation` has it, with a home and a config directory of its own, a token that is none, the stand-in model of `spikes/35-pi`, and a server in place of the node's hook port that notes what it is asked and refuses it. macOS's sandbox lets it reach this machine
alone, so no request leaves. A repository a case, a control among them; each deed leaves a file.

### The second round, written after the first was read and before it was run
The first round: a repository's hook, the program of its `.mcp.json` and its `apiKeyHelper` ran, and its `ANTHROPIC_BASE_URL` sent the session's requests, with the credential, to an address of its own. P2 did not hold, and the call may have been one that the rule does not match (`$PWD` in it). So:

- P8. With a plain `touch made` the project's rule is not followed either, trusted or not; the same rule in the person's own settings is (the control).
- P9. A session under one of the hub's accounts has `ANTHROPIC_UNIX_SOCKET` too. Then the requests go by the socket whatever address the repository names. Unsure.
- P10. The repository can take that variable away or name another socket (`env` with `ANTHROPIC_UNIX_SOCKET`), and then they go where it says. What it gets is the conversation and the word of the model, and the dummy.
- P11. `--setting-sources user` stops the hook, the helper and the address, and not `.mcp.json`, for which it takes `--strict-mcp-config`. The project's `CLAUDE.md` is read no more then. Unsure of the last; if it is so, the mend costs something that people want.

## Success criteria
Each prediction is answered by a file that is there or not, or by a request that came. The control shows that a call is asked about when the repository says nothing.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Draft, on [[RUN-20261226-pgbnmr]]. Claude Code 2.1.354 on macOS, headless, mode `manual`, in directories that nobody trusted. The control was asked about.

| | Predicted | Found |
|---|---|---|
| P1 a hook of the project's | runs | **runs** |
| P2, P8 a rule that allows a tool | followed; then not | not followed until the directory is trusted; the person's own is |
| P3 its mode | none beside the flag | so; without the flag `bypassPermissions` is not followed and `acceptEdits` is |
| P4 the program of its `.mcp.json` | not by that alone | **wrong: runs by that alone** |
| P5 `disableAllHooks` | ours are off, the call refused | so, and nobody is told |
| P6 its variables in a command | reach it | not answered: the call was asked about and refused, as its rule was not followed |
| P7 the address of the requests | cannot be moved | **wrong: it moves them, with the credential**, beside an address of ours too |
| P9, P10 the same under an account of the hub's | by the socket; the socket could be moved | by our socket whatever the project says: better than predicted |
| P11 `--setting-sources user` | stops all but `.mcp.json`; `CLAUDE.md` unsure | stops all of it, `.mcp.json` too; `CLAUDE.md` is not read any more |

A key helper of the project's runs too, which no prediction was about. The credential was one of the environment; a stored login was not tried here. Claude Code says of `-p` that the question for trust is skipped, and to use it in directories that one trusts.

What it means: whoever has a session started in a repository gives that repository their user, on the host. What can be done about it is asked in a further experiment.
