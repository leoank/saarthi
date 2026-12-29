---
id: EXP-20261229-7p3mmd
type: experiment
schema_version: 1
title: Whether a second Claude Code, started for a moment beside one at a terminal, says its commands and leaves nothing
asks: Whether a second Claude Code, started for a moment beside one at a terminal, says its commands and leaves nothing                # what it asks; with found:, its line in lists
found: "yes, in about 0.1 s: with hooks, servers and helpers switched off and a login that is none it runs nothing of anybody's, asks nothing of the network and leaves nothing; it lacks what the terminal alone has and the servers' prompts (draft)"               # what came of it, written when it is concluded
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261229-3jbtdk]
created: 2026-12-29
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness]
---

## Question
A session of Claude Code at a terminal says to nobody which commands it takes, so it has no menu (ADR-0119, 4). A headless one says it to `initialize`, before any prompt ([[EXP-20261229-3jbtdk]]). Can a second one be started for a moment beside the first, in its directory and with its configuration, be asked, and be ended, so that nobody and nothing notices?

- (a) How long from the start to the list, the first time and after, with few skills and with 100; the memory; on a busy machine.
- (b) What it does and leaves: a session's record, `.claude.json`, history, statistics, `/resume`, the registry `sessions/` that our node reads, hooks, MCP servers, helpers that settings name, plugins, a login that is refreshed, requests. Which flags keep it from each, and what each takes from the list.
- (c) Whether its list is that of the menu at the terminal.
- (d) A folder that nobody trusts: whether anything of it runs. A headless one does not ask for trust.
- (e) What the second must have of the first one's arguments and environment, and that no token goes anywhere new.

## Hypothesis and predictions
Written on 2026-12-29 before any was tried; of the program only `--help` was read, and the pages named.

- H1. Warm it takes under 1.5 s from the start of the process to the list, with 100 skills under 2 s; the first time under 5 s. On a machine with a load of three times its cores it may be 3 s.
- H2. It has some 250 to 350 MB at the peak, for as long as it lives.
- H3. As it is, with no flag, it runs the hooks of `SessionStart` (and of `SessionEnd` if its input is closed, not if it is killed), starts the servers of the person, the plugin and the project, and is in `sessions/` while it lives, where our node would show it as a session for a moment.
- H4. `{"disableAllHooks": true}` by `--settings` keeps all hooks away, also where the project's settings say `false`; it takes nothing from the list.
- H5. `--strict-mcp-config` keeps all servers away, the plugin's too; of the list the servers' prompts are missing and nothing else.
- H6. `--no-session-persistence` keeps the record away. It does **not** keep it out of `sessions/`.
- H7. `--bare` keeps hooks and servers of plugins away, but the person's own commands and skills are not in its list, or the project's are not. So it is of no use for this.
- H8. `.claude.json` is written (a count of starts, tips, the project's entry) with any of the flags. Nothing is in `/resume` or `history.jsonl`.
- H9. Helpers named in settings (`apiKeyHelper`, `statusLine`, `otelHeadersHelper`, `awsAuthRefresh`) of a project: `statusLine` does not run; `apiKeyHelper` may, as it is started to warm it up. With a token in the environment it does not.
- H10. Its requests before a prompt are few: none with `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC`. A login that has run out is refreshed at the start without it, which would be harm: the refresh token is used up by whoever asks first. With a token that is none in its environment the login is not read at all, and the list is the same.
- H11. The list has every command of the person's, the project's and the plugin's that the terminal's menu has, by the same names. Of Claude Code's own the terminal has some 40 more (`/clear`, `/model`, `/config`, `/resume`), and the list has two or three that the terminal has not.
- H12. In a folder that nobody trusts the headless one takes the project's commands and settings and, without the flags, its hooks and servers. With the flags of H4 and H5 nothing of the folder's runs. A session at a terminal is in `sessions/` only after its person has said yes to the folder, so there is none to ask beside before that.
- H13. `--add-dir` and `--plugin-dir` add to the list and have to be given again. Of two `--settings` the last counts alone, so the first one's cannot be given beside ours: they must be made one. `CLAUDE_CONFIG_DIR` comes with the environment.

Added after the first run and before the second, as a name that is picked far away is typed at the terminal, where some open a menu that nobody there closes.
- H14. Alone, `/config`, `/model`, `/mcp`, `/effort`, `/output-style` and `/fast` open one, and the registry says `waiting`; `/usage`, `/btw` and `/list-agents` a panel, and the registry says `idle`. `/context`, `/autocompact`, `/reload-plugins`, `/reload-skills`, `/rename`, `/goal`, `/recap`, `/plan`, `/color` open nothing.
- H15. A prompt that is typed while such a panel is open is taken all the same, as the panel closes with the first key; at a menu it is not. Escape, which is our interrupt, closes both.

**What the building rests on**: H1 (3 s warm at most), and that with some set of flags no hook, no server and no helper of anybody's runs (H4, H5, H9), it is not taken for a session by our node, or can be told from one (H6), and the login is let alone (H10). If one of these fails, stop and tell; beside it the folders are read by a script of ours, and its time and its list are measured too.

## Plan
`spikes/58-beside`: Claude Code 2.1.354 confined by `spikes/35-pi/confine.sb` with a home and a configuration of its own. Hooks, servers and helpers of the person, the project and a plugin are traps: each writes its name to a file. All requests go to a listener on loopback, by its address for the API and as its proxy for all else. The whole scratch folder is compared before and after, and `sessions/` is looked at every 5 ms while it lives.
`beside.py` asks (a), (b), (d) and (e), `menu.py` has the same configuration at a terminal in tmux and reads its menu from the top to the end, without Enter.

## Success criteria
For each set of flags a row: time, which traps ran, what is left, what was requested, what is missing in the list. The menu of the terminal and the list side by side by name.

## Runs
- [[RUN-20261229-7vyhqd]]

## Conclusion
Draft, for the owner to approve. It holds, with more to switch off than was thought.

- H1 was far too much: 0.1 s, and 1.3 s with Apple's git in this confinement.
- H3 to H7, H11 and H13 held. H2 was too much: 120 to 135 MB.
- H8 held in part: `.claude.json` was changed now and then, not each time.
- **H9 was wrong in what matters**: `apiKeyHelper` runs though there is a token, and with Bedrock or telemetry three more helpers do. An empty `apiKeyHelper` and four variables at `0` in our settings keep them all away.
- H10 held: without a token of its own it would use up a refresh token.
- H12 held.
- H14 held for `/config`, `/model`, `/mcp`, `/effort` and `/fast`; `/usage`, `/autocompact` and `/goal` open one as well and are `waiting` too, `/output-style`, `/btw` and `/list-agents` none.
- H15: there was no panel in which the session was `idle`, so its first half was not met. An interrupt closes all but `/config`, which wants two.

A review found this too weak, and the second Claude Code has since been held from starting any process ([[EXP-20261229-92dmrt]]).

What can go wrong with it: Claude Code drops all of `--settings` without a word when it does not take one of them. A version that no longer takes an empty `apiKeyHelper` would run everybody's hooks at each opening of the menu. The hooks announce themselves on its stream before the answer, so the node can see it, and a test with the real program must look for it at each new version.
