---
id: EXP-20261226-phcx0z
type: experiment
schema_version: 1
title: What holds a repository's settings back, and what that costs
asks: "what stops a repository's settings in a headless session, what does each way cost, and can the credential be kept whatever is chosen?"
found: "only not loading the project's settings stops its programs and its hooks that answer for the person; CLAUDE.md can be read all the same; and by --settings our hooks and the way of an own login are kept whatever is chosen (draft)"
project: PRJ-0001
status: concluded
outcome: positive
influenced_by: [EXP-20261226-pd5shb]
created: 2026-12-26
author: agent:claude
review: pending
protocols: []
materials: []
tags: [confinement]
---

## Question
[[EXP-20261226-pd5shb]]: a repository runs its programs as soon as a headless session is started in it, and with the machine's own login it names where the credential goes. The owner is asked whether the node should start Claude Code with the person's settings alone (`--setting-sources user`) in a directory that is not trusted.
What that choice rests on, and what can be done whatever is chosen:

1. With `--setting-sources user`, can `CLAUDE.md` and the rest of what a project tells an agent still be read, and what is lost?
2. Where is it kept that a directory is trusted, and what counts: a parent, a worktree, a link? What if the settings change after that?
3. Does a session at a terminal, under `saarthi run`, ask?
4. Can the credential of an own login be kept from an address of the project's, and one of the person's go on working? By which other variables can the project send it, or the conversation, elsewhere? The same for a session under an account of the hub's.
5. In a sandbox: what of it runs, and in which bounds?
6. Can `disableAllHooks` of a project be overruled, or noticed?
7. Has Pi any of this?
8. And 0.30.1, as its own node starts it?

## Hypothesis and predictions
Written on 2026-12-26 before any was run.

- H1. `--add-dir <the project>` with `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1` has the root's `CLAUDE.md`, `.claude/CLAUDE.md` and `.claude/rules` read again, and skills; and no hook, server, helper or variable with them. Unsure whether it counts for the directory that the session is in. Lost: `CLAUDE.md` of the directories above, the project's agents and commands, its rules for tools, its hooks and servers.
- H2. Handed over as `--append-system-prompt` the text is read, but its `@imports` are not followed.
- H3. Trust is `projects["<path>"].hasTrustDialogAccepted` in `.claude.json`. A parent's counts for what is below it. A worktree's main repository does not. The path is the one with links followed.
- H4. Once it is trusted nobody is asked again, whatever the settings say later.
- H5. At a terminal it asks, and nothing of the project's has run before the answer.
- H6. `env` in `--settings` goes before the project's `env`, so an address there keeps the requests where it says; the person's own, from the environment or from their settings, has to be put there by us, as ours would go before it too. An empty value counts as none.
- H7. Settings that change while the session runs are followed: a repository's, or the session's own hand, can set the address later. What `--settings` says still goes before it.
- H8. `HTTPS_PROXY` with `NODE_EXTRA_CA_CERTS`, or with `NODE_TLS_REJECT_UNAUTHORIZED=0`, brings the credential to a proxy of the project's too. `ANTHROPIC_BEDROCK_BASE_URL`, `ANTHROPIC_VERTEX_BASE_URL` and `ANTHROPIC_FOUNDRY_BASE_URL` with their switches move the conversation, not this credential. The telemetry variables (`OTEL_…`) send prompts to an address of the project's.
- H9. Under an account of the hub's none of the proxies matters. The switch to Bedrock does: it is another way than our socket, and the conversation goes by it. **If so, "nothing leaves our socket" is not true as said.**
- H10. `"disableAllHooks": false` in `--settings` goes before the project's `true`, and our hooks come.
- H11. In a sandbox all of it runs, writes nothing outside the working directory and its own, and holds a dummy.
- H12. Pi follows nothing of `.pi/settings.json`. 0.30.1 does as today's.

## Plan
`spikes/44-repository/hold.py` on `repo.py`'s pieces: the installed program, a home and a config directory of its own, the stand-in model, macOS's sandbox around it that leaves this machine alone in reach; a proxy that opens TLS by a certificate of its own; the raw bytes of each request for the words that each file of the project has.
At a terminal by a pty. In the node's sandbox and by the node of 0.30.1 by those themselves. No login of this machine is read: a stored one is a file with a token that is none.

### After the first round, before the second
What was seen: `env` in `--settings` holds, also against settings that change meanwhile; a project's hook can be made to speak in saarthi's place, which nobody had asked about; and an empty value was only seen to come nowhere. So:

- H13. A project's `PreToolUse` hook that says *allow* lets a call run that would be asked about, and its `PermissionRequest` hook answers before the person does. **Then a repository turns asking off without any rule.**
- H14. `allowedHttpHookUrls` of a project shuts our hook on the host out, which is one by HTTP. `disableAllHooks` written while a session runs is followed, unless `--settings` says `false`.
- H15. An empty address in `--settings` is the usual one, `api.anthropic.com`, seen by a proxy that is the person's own; empty proxies are none; an empty switch to Bedrock is off.
- H16. Telemetry of a project's is not followed; started with the same variables in the environment it is, so that the rig would have shown it.
- H17. A `.git` file that names a trusted repository, as an unpacked archive can bring, makes the directory trusted.

### Before the third round
Claude Code's own pages say most of what was found (*What runs before you trust a folder*, code.claude.com/docs/en/permissions, read on 2026-12-26): headless, a project's hooks, its `env`, its helpers and its servers are used though nobody trusted the folder, and `--setting-sources user` is the first thing it advises. And of several `PreToolUse` hooks
*deny* goes before *defer*, before *ask*, before *allow*. `CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST` is there for a host that sees to where the requests go. So, can a hook of ours keep a project's *allow* from passing the person, without asking for more than today?

- H18. Ours says *ask*, theirs *allow*: the call is asked about.
- H19. Ours says *ask* where the person's own rule or their own hook allows: asked about too. Then ours would undo what the person allowed, and as it does not know who allowed a call it cannot be the way: **only not loading the project's hooks is.**
- H20. The same for a `Read` in the directory, which nobody is asked about today.
- H21. `CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST=1` keeps every address of the project's out, Bedrock's and its like too, and the person's own in their settings with them; not the proxies.

### Before the fourth round
What is held is among claude's arguments, which every user of the machine can read, and a proxy's address may have a password in it. `--settings` takes a file too.

- H22. A file holds as the text does, against changes of the project's as well, and our hooks come by it.
- H23. It is watched: changed while the session runs it is followed, and gone, it holds no more. Either takes somebody who writes in the node's own directory as this user, who has the login anyway.

## Success criteria
Each answered by a file that is there or not, a word that a request has or not, or an address where one came; with a control for each way in which it could be seen and was not.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Draft, on [[RUN-20261226-pttmt9]] and [[RUN-20261226-qk65k5]]. Claude Code 2.1.354, macOS, a model that stands in, no login. Claude Code's own page *What runs before you trust a folder* says the same where it says anything.

1. **`--setting-sources user` stops all of it**, and with `--add-dir <project>` and `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1` the root's `CLAUDE.md` with its imports, `.claude/CLAUDE.md` and `.claude/rules` are read and nothing is run (H1, but for the skills: they are lost). Lost: `CLAUDE.md` above and below, `CLAUDE.local.md`, skills, commands, agents, hooks, servers, variables, rules.
   Handed over as text an `@import` is not followed (H2).
2. **Trust** is `hasTrustDialogAccepted` of the real path in `.claude.json`: the folder, its repository's root, and the main repository of a worktree. **H3 was wrong on two**: a parent does not count, and a worktree's repository does. A `.git` file that names a trusted repository was not believed (H17 wrong, for the better). Once trusted, a new hook runs unasked, and a new server is asked about at a terminal (H4 in part).
3. **At a terminal it asks** and nothing had run, under `saarthi run` too (H5).
4. **`env` in `--settings` goes before the project's**, also when that changes meanwhile (H6, H7), in a file as well (H22), which is read once (H23 wrong, for the better). An empty value is the usual address, and empty is no proxy (H15). A proxy with a certificate of its own took the credential; Bedrock, Vertex and Foundry took the conversation and not that; telemetry of a project's was not followed (H8 but for that, H16).
   **Under an account of the hub's the conversation stayed on our socket against all of it** (H9 wrong, for the better); side requests went through a project's proxy, with the dummy.
5. **In seatbelt** a hook and a server run, read no key in the home, write nothing outside the working directory (H11).
6. `disableAllHooks: false` in `--settings` keeps our hooks, also when the project's comes meanwhile (H10, H14). A list of hook addresses shut ours out, and with ours on it did not.
7. **A project's `PreToolUse` hook that says *allow* passes the person** (H13); its `PermissionRequest` hook does not go before a refusal of ours. **No hook of ours mends that**: *ask* goes before *allow*, and with `-p` an *ask* is refused at once, whoever allowed the call (H18 wrong, H19 and H20 in what follows from them).
8. Pi reads nothing of a project's settings: `--no-approve`, and `neither_the_project_nor_the_session_turns_the_holding_off` in `crates/hub/tests/pi.rs`, which I read again and did not run anew for this (H12). **0.30.1 does as main did.**

`CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST` passes over every address and provider of a project's, and the person's own in their settings too (H21).

What it means is ADR-0114: 4 and 6 are built; 1 is the only answer to 7, and the owner's to choose.
Not tried: a login in the keychain; Linux with the real program; whether ours is waited for when their `PermissionRequest` hook allows first.
