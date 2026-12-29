# ADR-0119: A session says which commands it takes, and is asked for them as the menu opens

Status: proposed
Date: 2026-12-29
Builds on: ADR-0100, ADR-0103

## Context
The owner asked for a menu: somebody who types `/` in the box of the terminal or the app sees the commands that this session's agent takes. What each command does there was mended before ([[EXP-20261229-26appq]]).

[[EXP-20261229-3jbtdk]] asked the real agents for the list. A headless Claude Code answers `initialize`, the first request of its SDK, with each command's name, a description, a hint for its words and whose it is. It does so at any time, in a turn too, at once, and nothing in the session changes. Pi answers
`get_commands` as readily, with no hints and without its own commands. In both the list is what the session takes at that moment: what is added to Claude Code's folders comes in while it runs, a server's prompts come when it has connected, and Pi has nothing new before it is started again. At a terminal under `saarthi run` nothing tells it.

Names and descriptions are written by whoever wrote the file, which may be a repository's author.

## Decision
**1. The list is asked for when somebody opens the menu, and kept nowhere.** `Sessions.Commands` in control v2 goes to the node (`ListCommands`), which asks the running process. It is not on the `Session`, which everybody who watches would be sent at each change: a hundred skills are 130 kB. An answer takes some milliseconds, so there is no copy that could be old.

**2. A command** (`SlashCommand`) has its name without the slash, a description, a hint for the words after it (empty where it takes none or nobody says), and whose it is: the agent's own, the person's, the project's, an extension's or a server's (MCP). Whether one is a skill or a file with a prompt Claude Code does not say, so nobody is told.

**3. What does not work is not in it, and of two by one name the one that runs is.** Claude Code runs a command of the person's before the project's, and either before its own of that name, and lists that one alone. Of Pi's three the driver does its own.
The driver leaves out what it refuses itself, and of Claude Code's own a few by name that only answer that they are for elsewhere. Pi's own three that work are put to its list by the driver. The name of a server's prompt is written as it is called (`mcp__notes__recall`), which Claude Code's list does not always do.

**4. A session without a list says why** (`unlisted`) and has no commands, and a client then shows no menu: one at a terminal (but see 8), one that has ended, one of Codex, one on a node or behind a hub that is too old to know the call. That is no error, as nobody did anything wrong. An older app does not ask. We do not read folders of commands in the agent's place: what it takes of them is its own to say.

**5. All of it is text to show, and never anything that is run.** Hub and node bring it to one form (`saarthi_proto::commands::plain`): a name is one word of at most 100 letters in which everything shows, without a slash, or the command is left out; a description is one line of at most 200 letters and a hint of 100, without signs that do not show; 500 commands at most, the agent's own first. Picking one puts its name in the box and sends nothing.

**6. Whoever may read the session may read its list** (`ViewSession`). It tells names of files of the person's and the project's, which its conversation does as well.

**7. When the menu is there, what it shows and what picking puts in the box is one piece of code**, in the core for the terminal and the app: it opens for a `/` at the very beginning with no blank and no second slash after it. First comes the one that is typed whole, then names that begin so, then those of which a part does (`/mine` finds `skill:mine`), then those that have it anywhere; among equals what is the project's and the person's before the rest. A name that takes words is followed by a blank. **Enter puts in one that is meant**: its name begins so, or a part of it, or somebody went to it; where what was typed is only somewhere in the middle, Enter sends what is in the box, as without a menu (`command_begins`). Tab always puts in.

### Amendment of 2026-12-29: a session at a terminal under `saarthi run` has a list
Most sessions of the owner's are of that kind, and there was no menu in them. It was tried whether a second Claude Code can be asked in the place of the first ([[EXP-20261229-7p3mmd]]). It can, in 0.1 s, and nothing of anybody's runs by it.

**8. As the menu opens, `saarthi run` starts a second Claude Code for a moment**, headless, sends it `initialize`, hands the answer to the node and ends it. No prompt is sent and no request goes to a model. The wrapper starts it and not the node: it has the directory, the environment and the arguments of the first,
which would otherwise have to be told to the node, with whatever secret is in them. One that was started by an older `saarthi run`, or runs another program than Claude Code, has no list and says so; one that was started by hand has none, as before.

**9. The second cannot start a process, whatever the settings say.** A list of what to switch off is never whole: a review found three clouds more whose helpers ran, and one wrong value of the person's by which all of ours were dropped. So the wrapper takes that from it between fork and exec (`node/alone.rs`, [[EXP-20261229-92dmrt]]):
on macOS by a limit of one process, on Linux, where that limit counts threads, by a seccomp filter that refuses `fork`, `vfork`, `clone` but for a thread, and `clone3`, whose flags a filter cannot read and without which libc takes `clone`. No hook, server or helper runs under it, with none of our settings, and the list comes all the same.
It may still become another program, as the script does by which nix starts it; one that has to start Claude Code as a child has no list. **Where it cannot be set nothing is started, and there is no menu**: for root on macOS, and on another processor than x86_64 and aarch64 on Linux.

**Our settings stay beside it**, as a hook that is a web request needs no process: `disableAllHooks`, an empty `apiKeyHelper`, telemetry and the six clouds off, no server by `--strict-mcp-config`, and no record by `--no-session-persistence`. Its login is a word that is none, so that it cannot use up a refresh token of the person's, and it is given no account of the hub's.
Claude Code drops all of them without a word if it does not take one. Its hooks tell of themselves on its stream before the answer: at the first such line it is killed at once, without the end at which hooks of `SessionEnd` run, and that `saarthi run` asks no more.
**What is left**: settings that an administrator put on the machine count before ours, and their hooks may be allowed to run in spite of `disableAllHooks`. They too can start nothing; one that is a web request may be made at each opening of the menu. That was not tried, as it takes root.
All of this is of 2.1.354. For a new version `spikes/58-beside/run.sh traps run` on a Mac and `spikes/58-beside/linux.nix` with `run` ask one through our own `saarthi run`, with every trap that is known.

Its passing files are in a folder of ours that goes with it, or at the next start of one if its wrapper was killed. While it lives it is in Claude Code's registry, by an id of ours (`00000000-5aa2-…`), and the node leaves that one out.

**10. Of the first one's arguments it has those that say which commands there are**: `--add-dir`, `--plugin-dir`, `--setting-sources`, `--disable-slash-commands`, `--bare`, `--safe-mode`, `--restricted`. Of its `--settings` it has `skillOverrides` and `enabledPlugins` alone, as that file may hold a key and arguments can be read by others,
and of these each value that has the form that Claude Code takes. The file is read if it is one, of a megabyte at most. If the person did not trust a folder of `--add-dir` at the terminal, its commands are in the list all the same, and nothing of it runs.

**11. Asked for outside of the session's line, once for all who ask meanwhile**, and eight seconds at most. Whoever may read a session may ask, so it must not hold up what the session's person sends; this holds for a session without a terminal too. It is asked anew at each opening, as in 1: that is a process of 120 MB for a tenth of a second,
and a list that was kept would lack a skill that was just added.

**12. The list differs from that of a session without a terminal.** The prompts of MCP servers are missing, as those are not started. `/color`, `/fast` and `/focus` work there and are in it. `/usage` is not: it only opens a panel at the terminal, which keeps prompts out until it is closed. `/plan` and `/subtask` are put to it by us.
What else the terminal alone has opens a menu, or is about the terminal, or was not tried from afar (`/btw` answers in a panel, `/add-dir`, `/branch`, `/export`): it can be typed as before.

## Alternatives considered
- **On the session**, told as it changes, by `init` and `commands_changed`: a menu without a wait, for a list that is sent to all and read by few. `init` has names alone.
- **Kept in the hub**, for the menu of a session whose machine is away: nobody can send it anything then.
- **`initialize` at each start**, as the SDK does. Not needed, as it is answered later as well, and what it is good for beside this is not known to us.
- **Read from the folders** for a session at a terminal: a second implementation of what each version of the agent takes, out of date with the next. It takes 5 ms where the second Claude Code takes 100, and does not know what is switched off, which of two by one name counts, nor the agent's own.
- **The second started by the node**, as it asks Pi for its models: it would need the first one's arguments and environment, by its wrapper or from the system, and its login shell need not be what the person's terminal is.
- **`--bare` for the second**: it runs nothing by itself, and leaves out all that is the person's, the project's and a plugin's.
- **All commands, those that do not work greyed out**: they are of no use to anybody there.

## Consequences
- `initialize` and `get_commands` are asked of a running session. Neither is documented for this by Anthropic; if a version stops answering, there is no menu and all else goes on.
- The few names that are left out are a list of ours, true for 2.1.354. One that is new and useless is in the menu until somebody adds it, and says itself that it does nothing.
- A menu opens a moment after the `/`, by the way to the machine.
- Descriptions of Claude Code's skills are written for the model and long. The first 200 letters are shown, or the short one where it has it.
