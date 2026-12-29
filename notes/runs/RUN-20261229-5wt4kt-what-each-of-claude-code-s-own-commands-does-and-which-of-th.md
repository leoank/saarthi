---
id: RUN-20261229-5wt4kt
type: run
schema_version: 1
kind: bench               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261229-3jbtdk
asks: "which commands are Claude Code 2.1.354's own, by its menu, by `initialize` and by its answers; what those that look harmless change; which its menu completes a beginning to; which of two by one name runs"   # what was tried; with found:, its line in lists
found: "141 names, 35 of which no list shows; the menu completes the beginning of any part of a name; a command of the person's own runs before the project's, and either before one of Claude Code's"   # what it showed
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-29
author: agent:claude
script: spikes/57-commands/own.sh           # executable that re-creates this run, relative to the repo root
---

## Notes
2026-12-29. The review had shown that `/logout`, `/export` and `/plugin` act as the person. No predictions were written before this one: it makes a list.

**An accident.** In a trial of which command a beginning becomes, `/slack` was completed to `/install-slack-app`, which **opened a page in the owner's browser** at 05:13. What confined the agents did not deny that; `spikes/35-pi/confine.sb` does since. After that no command was run that opens, signs in or out, installs or reports; such are classed by what the menu says of them. Before it, some 230 names were sent to a session without a terminal, where most answer that they are not there.

**The list**, by the menu at a terminal, `initialize` and, for the hidden ones, the answer *isn't available in this environment* to names that were guessed. A hidden one that nobody guessed is not in it.

- *Words* (39): `/agents`, `/batch`, `/btw`, `/checkup`, `/claude-api`, `/clear`, `/code-review`, `/color`, `/compact`, `/context`, `/cost`, `/dataviz`, `/deep-research`, `/doctor`, `/fewer-permission-prompts`, `/goal`, `/init`, `/loop`, `/name`, `/new`, `/plugin-authoring`, `/proactive`, `/recap`, `/reload-skills`, `/rename`, `/reset`, `/review`, `/routines`, `/run`, `/run-skill-generator`, `/schedule`, `/security-review`, `/simplify`, `/stats`, `/subtask`, `/update-config`, `/usage`, `/verify`, `/workflow-authoring`
- *Model* (4): `/advisor`, `/effort`, `/fast`, `/model`. *Plan*: `/plan`
- *Person* (97): `/__remote-workflow`, `/add-dir`, `/allowed-tools`, `/android`, `/app`, `/artifacts`, `/auto-mode-setup`, `/autocompact`, `/autofix-pr`, `/background`, `/bashes`, `/branch`, `/brief`, `/buddy`, `/bug`, `/cd`, `/changelog`, `/checkpoint`, `/chrome`, `/cloud-plugins`, `/config`, `/continue`, `/copy`, `/debug`, `/desktop`, `/diff`, `/exit`, `/export`, `/extra-usage`, `/feedback`, `/focus`, `/fork`, `/heapdump`, `/help`, `/hooks`, `/ide`, `/insights`, `/install-github-app`, `/install-slack-app`, `/ios`, `/keybindings`, `/list-agents`, `/login`, `/logout`, `/marketplace`, `/mcp`, `/memory`, `/mobile`, `/output-style`, `/passes`, `/peers`, `/permissions`, `/plugin`, `/plugins`, `/powerup`, `/privacy-settings`, `/quit`, `/radio`, `/rate-limit-options`, `/rc`, `/release-notes`, `/reload-plugins`, `/remote`, `/remote-control`, `/remote-env`, `/resume`, `/rewind`, `/sandbox`, `/scroll-speed`, `/session`, `/settings`, `/setup-bedrock`, `/setup-vertex`, `/share`, `/skills`, `/status`, `/statusline`, `/stickers`, `/stop`, `/tasks`, `/team-onboarding`, `/teleport`, `/terminal-setup`, `/theme`, `/toggle-memory`, `/tp`, `/tui`, `/ultrareview`, `/undo`, `/update`, `/upgrade`, `/usage-credits`, `/vim`, `/voice`, `/web-setup`, `/workflow-launch-exec`, `/workflows`

**What was tried of them**, headless unless said:

| | What came |
|---|---|
| `/autocompact 200k` | `modelSettings` in the person's settings |
| `/output-style Concise` | `.claude/settings.local.json` in the project |
| `/heapdump` | a file on the person's Desktop |
| `/debug` | a log in the person's folder, then words to the model |
| `/insights` | data of the person's other sessions to the model |
| `/team-onboarding` | the same, and a line in `~/.config/git/ignore` |
| `/list-agents` | the names of the person's other sessions |
| `/reload-plugins` | loads what is new of the plugins, their hooks too |
| `/mcp disable all` | not in a session without a terminal |
| `/goal`, `/recap`, `/rename`, `/color`, `/reload-skills`, `/context`, `/usage` | no file but Claude Code's own logs |
| `/subtask`, `/btw`, `/recap`, `/goal`, `/clear`, `/reload-skills`, at a terminal | the same; `/btw` and `/usage` leave a panel open there |
| the texts for the model, `/review` to `/verify` | a turn, and nothing before it |
| `CronCreate` with `/config verbose=true` | a minute later words to the model, and no setting |

**After the last review.** The 97 are two kinds now: 11 that do something of the person's without a terminal too, and the rest, which do so at a terminal alone; `/btw`, `/cost`, `/stats`, `/usage`, which leave a panel open there, and `/agents`, whose menu there was not looked at, went to those. `/restart` was put to the list from the program's texts, and was not run. `/color` and `/rename x` were tried at a terminal: a line, and no panel. `/auto-mode-setup` was read: it saves rules of a file into the settings.

**The menu.** `/dir` is `/add-dir`, `/style` is `/output-style`, `/slack` as above; `/bindings`, `/lout`, `/gout` have lines in it and are unknown on Enter. A command of the person's or the project's named `/log`, `/expo`, `/them`, `/des` is first in it and runs.

**Two by one name.** `/compact`, `/tasks`, `/review`, `/context`, `/export` of a project or of the person's ran before Claude Code's own, at a terminal and headless, and the person's before the project's. `initialize` lists the one that runs.

## Reproduce
`CLAUDE=<claude-code>/bin/claude spikes/57-commands/own.sh`, in the dev shell on a Mac with `tmux`: the list against ours. It runs none of the commands.
