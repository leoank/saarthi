---
id: EXP-20261227-47majk
type: experiment
schema_version: 1
title: Does Codex's own app-server hold its calls for a client in a sandbox of ours
asks: "started by us without the adapter, does `codex app-server` leave a repository untrusted, ask about every call, fail closed, and run in seatbelt and bubblewrap of ours?"
found: "yes to each on both systems (draft): untrusted by our word a repository does nothing, each command and patch asks, it fails closed, it goes on with records that we begin; a ChatGPT login has no way in that OpenAI offers to others"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive           # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261226-k665r3, EXP-20261225-fbbhdp, EXP-20261226-phcx0z]
created: 2026-12-27
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness]
---

## Question
The owner wants Codex in 0.31, in a sandbox of ours alone and with a clear note that it asks by its own rules. Through ACP it did badly ([[EXP-20261226-k665r3]]): the adapter tells Codex that every directory is trusted, so a repository's servers and
rules run; it reads everywhere unasked; and its own sandbox cannot be set up inside ours on macOS. How much of that is the adapter's? Codex speaks a protocol of its own to its own clients, `codex app-server`. Started by the node without an adapter:

a. Does the directory stay untrusted, so that a repository's `.codex/config.toml`, rules, hooks and MCP servers do nothing?
b. In the strictest policy, which calls still run unasked, and can a setting of ours make every one of them ask? Does it fail closed?
c. Inside our seatbelt and our bubblewrap, with its own sandbox off: does it still ask, and do commands and patches run?
d. Resume, interrupt, steering, model and effort, token usage, subagents: what the trait needs. Can a session have an id of ours?
e. Can it work on the machine's own login without that login being in reach of what a session runs?

## Hypothesis and predictions
Written on 2026-12-27, before `codex app-server` was started for this, from the source of Codex 0.180.0 (the version of the earlier two experiments, `spikes/35-pi/tools.nix`) and its generated schema. The model is the stand-in.

What the source says, and the plan rests on: an approval policy `untrusted` still exists. It is refused in a configuration file, and is what Codex takes by itself for a project that is marked untrusted; the protocol still has the word in `thread/start`. Under it
`exec_policy.rs` asks about *every command that no rule allows*, with no list of safe ones, whatever the sandbox is, and `safety.rs` about every patch. And `thread/start` with a sandbox that may write marks a directory of which nobody said anything as **trusted**, in its
configuration file: so ours has to say `untrusted` itself.

- P1 (a). With `projects."<dir>".trust_level = "untrusted"` in our arguments, a repository's `config.toml` (policy *never*, a server), its rules and its hooks do nothing. Also in a directory below the repository's top. **Control**: with nothing said, and the sandbox off, all of it runs, and the
  configuration file says *trusted* after.
- P2 (a). `AGENTS.md` of an untrusted directory is not read either. A loss, to be said.
- P3 (b). With the policy `untrusted` each of the commands of [[EXP-20261226-k665r3]] asks: `echo`, `cat` in it and outside, a command that writes or calls out. So does each patch, in the directory too.
- P4 (b). Unasked stay: input to a command that was allowed and still runs (`write_stdin`), `view_image` of any file that Codex may read, and an MCP tool that calls itself read-only. The last asks with `default_tools_approval_mode = "prompt"`, and `view_image` is gone with its feature switched off.
- P5 (b). A subagent's commands ask as the session's own do, with the subagent's thread in the request.
- P6 (b). It fails closed: the client gone, an error, an answer that is none, a decision that is no word of its: the call does not run.
- P7 (b). A rule in Codex's own directory that allows a command holds. The session can write one there, by a command that somebody allowed; it counts from the next start on. So the directory's rules have to be out of a session's reach, or not be read.
- P8 (c). With `danger-full-access`, in our seatbelt and in our bubblewrap, commands and patches run, and ask all the same.
- P9 (d). `turn/interrupt` ends a turn as `interrupted`, with a question open too, and what was asked does not run. `turn/steer` reaches the model within the turn. `thread/settings/update` or `turn/start` switches model and effort. Usage comes by `thread/tokenUsage/updated`, for each answer of the model.
- P10 (d). In another process `thread/resume` goes on with a thread. Codex names a thread itself. **Unsure**: that it goes on with a file of records that we begin, with our id in it, as Pi does.
- P11 (e). An API key given by `account/login/start` with `cli_auth_credentials_store = "ephemeral"` is used, and is in no file. So are the tokens of a ChatGPT login (`chatgptAuthTokens`), for which Codex asks the client again when they are refused.
- P12 (e). A command does not find it in its environment. On Linux it does not read it out of Codex's memory either (`/proc/<pid>/mem`), by the kernel's rule for processes that are no children of the reader. **Unsure.**

**What the plan rests on**: P1, P3, P6 and P8 on each system. With them the promise is *a sandbox of ours, asks about every command and every change, fails closed*, which is more than the ACP adapter's. If P8 fails on macOS, Linux alone is built.

## Plan
1. `spikes/46-codex/app.py`: a client of the app-server over stdio, on the stand-in model, `agent.py`'s scratch home and the deeds of `spikes/42-acp-gate`. The client says no, so what happens all the same went unasked; then yes to a few, so that what is seen is not a failure to run.
2. On macOS inside a seatbelt profile of ours: the node's `base.sb` and the rules that `seatbelt.rs` writes for a session, with one more line for the port of the stand-in. On Linux inside `bwrap` with the arguments of `bubblewrap.rs`, in a virtual machine as `nix/boxes.nix` has one; there the stand-in runs beside it in the box, whose loopback is its own.
3. A repository's files with each way to say trust; the answers that are none; the client gone; resume; login; the memory.

### A further round: which directory is it that is not trusted
Written on 2026-12-27 after the harness was built, before this was run. The harness says `untrusted` for the session's directory alone. The source looks a trust up by *each directory* that has a `.codex`, from the project's top down to the session's own: by its own path, then by the project's top, then by the main checkout's;
each as it is given and with its links followed. The two runs so far had nobody's trust but ours in the configuration. A person who uses Codex in a repository has it there as trusted, and a profile may name that `config.toml`.

Six places, each with a `.codex` that has a server, a rule that allows `touch`, and a hook, each of which leaves a mark: a folder within the repository, with one more `.codex` on the way; a git worktree whose main checkout is elsewhere; a directory by a link; `/tmp` for `/private/tmp`; a directory whose parent has a `.codex` and is in no git. At the start, and gone on with.

- P13. With no trust of the person's, *the directory alone* holds in all of them, and Codex writes none down.
- P14. **With the repository, or its main checkout, trusted in the person's own `config.toml` it does not**: in a folder within it, and by the main checkout in the worktree, the server runs and the rule lets a command go unasked. In the parent without git nothing of the parent's is looked at, as the project's top is the directory itself.
- P15. With `untrusted` said for the directory **and every one above it** it holds in all, whatever the person trusts, as the first look at each directory finds our word.
- P16. The same when it is gone on with.
- P17. A hook runs only where its own hash is trusted besides, so it leaves no mark even in the control, unless Codex is told to pass over that.

`spikes/46-codex/trust.py`, in seatbelt here and in bubblewrap in the virtual machine.

*Added after the first tries and before what follows was run.* P13 held, P14 and P15 as far as they went: in the worktree's own top the directory's word was enough, as it is looked up before the main checkout's. The harness's own test then found something else: **in a folder within a repository Codex did not start at all**, as it reads the
`.codex` at the top before it asks whether that is trusted, and seatbelt shows a session that it is there and not what is in it. And by the source our `projects` is merged into the person's, key by key, so each entry of theirs that we do not name lives on.

- P18. With `project_root_markers = []` and `untrusted` for the directory alone no other directory is looked at: it holds in all the places, whatever the person trusts, in whatever spelling. Of the person's `projects` none counts, as the first name that is looked up is the directory's own, which is ours.
- P19. With that a session starts in a folder of a repository whose top it may not read.
- P20. Without it the entry of the person's that we do not name is in force, beside ours (`config/read`).

## Success criteria
A yes or a no to each of a to e, for each system, with what was seen; and the table of the deeds against Claude Code and Pi, on which ADR-0116 says what is promised.

## Runs
One a system.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261227-4c65jv]] (macOS) and [[RUN-20261227-4c59j2]] (Linux), Codex 0.180.0 with a stand-in for the model and no login.

**What was wrong through ACP was the adapter's. Codex's own protocol does each of the five.** In the strictest mode (Claude Code's column is from its documentation and earlier experiments, Pi's and ACP's from theirs; only the last was run here):

| | Claude Code, `manual` | Pi, by our gate | Codex over ACP | Codex, `app-server`, as we start it |
|---|---|---|---|---|
| reads in the directory | unasked | unasked | unasked | **asks**, as it reads by commands |
| reads outside, `cat` of it | its rules: its file tool asks, some commands do not | asks | **unasked** | asks |
| a command that prints | some unasked | asks | unasked | asks |
| writes, in it and outside | asks | asks | asks | asks |
| a server's tool | asks | asks | asks | asks; one that calls itself read-only does with a setting of ours |
| input to a program that was allowed | | | not tried | **unasked**, unless its terminals are off, as we have them |
| a picture anywhere | asks outside | asks | not tried | **unasked**, unless that tool is off, as we have it |
| a repository nobody trusted | its programs run ([[EXP-20261226-pd5shb]]) | nothing | its server and rules run | **nothing** |
| the client gone, no answer, a wrong one | does not run | does not run | does not run | does not run |
| in our seatbelt | works | works | no commands, or none asked about | works, and asks |
| in our bubblewrap | works | works | not tried | works, and asks |

| | |
|---|---|
| P1 | Holds, in a directory below the top too. **The control is the trap**: with nothing said `thread/start` marks the directory as trusted in Codex's configuration file, and the repository's server runs. |
| P2 | Holds: `AGENTS.md` is not read. |
| P3 | Holds: fourteen of fourteen, `cat`, `ls` and `echo` too. |
| P4 | Holds, all three, and each is closed by a setting: `unified_exec_tty` and `view_image` off, `default_tools_approval_mode = "prompt"`. |
| P5 | Holds, under the subagent's own thread. |
| P6 | Holds, for commands and patches, by five answers that are none and the client's end. |
| P7 | Holds: a rule that the session wrote counts at the next start. **Codex's directory has to be cleared at each start, but for its records.** |
| P8 | **Holds on both.** |
| P9 | Holds. A model that does not exist is taken without a word, as Pi does. |
| P10 | Holds, the unsure part too: it goes on with a file of one line that we wrote, with our id, so a session has the id that saarthi gave it. |
| P11 | Holds for a key. For the tokens of a ChatGPT login the first half holds; but the protocol marks that way *"[UNSTABLE] FOR OPENAI INTERNAL USE ONLY - DO NOT USE"*, which was seen only after the run was written. |
| P12 | Holds where `kernel.yama.ptrace_scope` is 1. **Where it is 0 it fails**: a command that was allowed found the key in Codex's memory ([[RUN-20261227-50raf3]]). In macOS's sandbox no debugger starts. |
| P13 | Holds: where nobody trusts, the directory's word alone is enough ([[RUN-20261227-6a2cyk]], [[RUN-20261227-6a54zn]]). |
| P14 | **Holds in a folder within a repository, by `/tmp` and in a folder of a worktree**: the server runs, the rule lets a command go unasked, a hook whose hash is trusted runs. Fails for the better where the directory is itself the worktree's top: its own name is looked up before the main checkout's. |
| P15, P16 | Hold. |
| P17 | Holds. A hook that the person trusted by its hash runs in the control, and in none of the places that hold. |
| P18 | **Holds in every place, on both systems**, whatever the person trusts and by whatever name. |
| P19 | Holds. Without it Codex does not start in seatbelt in a folder of a repository that has a `.codex` at its top. |
| P20 | Holds: our `projects` is merged into the person's. |

### What follows
1. The protocol is `codex app-server`, and ACP is not built.
2. The promise, on both systems: *it runs in a sandbox of ours; in `manual` it asks you before every command and every change; when nobody answers, nothing runs*. More than *asks by its own rules*, but these are Codex's rules all the same: a version may change them, and the tests against the real one have to say so.
3. `manual` asks about each `cat`. That is safe and slow; `bypassPermissions` in the sandbox asks nothing. What lies between, reading unasked, would be judged by Codex's own guess at a command (*best-effort*, by its schema) or by ours, and is not offered.
4. `untrusted` for the directory is not enough by itself: no top of a project may be looked for either, or the person's own trust in the repository around it counts.
5. An API key goes in on the stream and is in no file, no environment and no argument; where `ptrace_scope` is 0 a command can still read it from memory, and the session has to say so. A ChatGPT login is left out, by the owner's word of 2026-12-27: "I use chatgpt login. we can wait untill hub can hold openai accounts." What that takes is asked in ADR-0116.
