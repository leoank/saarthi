# ADR-0120: A prompt that acts as the person themselves is taken from the person whose session it is, and from nobody else

Status: proposed
Date: 2026-12-29
Amends: ADR-0081

## Context
A prompt is not always words for a model ([[RUN-20261229-393mam]], [[RUN-20261229-4d9kmr]]). At a terminal under `saarthi run` Claude Code runs `!make clean` in the shell at once, and asks nobody. `/config key=value` writes the settings
of whoever runs the session, at a terminal and headless. Neither goes past the permission mode, a rule or a held request. Until now the right to prompt a session was enough for both, and an admin has it on everybody's sessions, a
session on those that it started, and an app on its own.

The owner: such prompts are to be taken only from the person whose session it is.

## Decision
**1. An action of its own, `ActAsPerson`, on a session**, in no group. The harness says of a prompt whether it is one (`Harness::switches`, `Switch::Person`), and the hub asks for the right beside `Prompt`, wherever a prompt comes
in: sent, queued, after an interrupt, with a resume. The hub has no names of commands.

**2. By default it is the session's own person's**, at any device of theirs: *own-commands*. The admin's permit for everything leaves it out. An app and an agent are asked for themselves as well as for their person, and have it not.

**3. What is one**, of Claude Code. A prompt that begins with `!`, at a terminal. And **every command of its own but those that are known to be harmless**, as a list of the harmful ones would miss some: `/logout` signs the person out, `/export` writes a file
anywhere, `/plugin marketplace add` fetches a repository whose hooks then run. `crates/harness/src/claude/own.rs` has the 142 names of 2.1.354, each of one kind ([[RUN-20261229-5wt4kt]]):
- *words*, 34: they work on this conversation alone (`/compact`, `/context`, `/rename`, `/goal`), or are a text for the model, which has the session's mode and rules (`/review`, `/init`). The right to prompt is enough.
- *model*, 4, and *plan*: they take the right to the model or to the mode, as before.
- *the person's at a terminal*, 92: all the others there, also what only leaves a menu or a panel open, which is the person's to answer (`/help`, `/usage`, `/btw`), and what is in doubt. **Without a terminal these are prompts**: there each only says that it is not there, shows something or writes a log, and the name may as well be of a project's own command, as `/changelog for 1.2`.
- *the person's anywhere*, 11: `/config`, `/settings`, `/autocompact`, `/output-style` and `/auto-mode-setup` write settings, `/heapdump` a file on the person's desktop; `/reload-plugins` loads their plugins' hooks; `/insights`, `/team-onboarding`, `/list-agents` and `/peers` tell of their other sessions. A project's own command by one of these names runs in its place, which the hub cannot know, and is refused with them.

At a terminal its menu completes a name that stands alone, from its beginning or from the beginning of a part of it: `/logo` is `/logout`, `/slack` is `/install-slack-app`. Such a beginning is of all kinds that it may become, as the order in that menu changes with use.
A name that is none of its own is a prompt: a skill, a project's command, a path. One of the person's own named as such a beginning, `/log`, is what runs there, and is refused to others all the same, for want of a list of a terminal's commands; with a word behind it, it is not.
By the mailbox of a session that was started by hand, headless for `!`, and over Pi's RPC all of these are words, and stay a prompt.

**4. No start and no fork begins with one**, whoever starts: there is no person's session yet, and nothing that it would be good for. As a start has no terminal, that is of the 11, and of what switches the model or the mode; the refusal names the command and says which.

**5. A policy can widen it on purpose**, by naming the action. A permit for *every* action gives it as well, as it always gave what came later.

## Alternatives
- **An `if` in the hub.** It could not be widened, and nobody would find it among the policies.
- **A `forbid` for all but the person.** It holds against every permit, so no policy could give it to somebody.
- **Refusing both to everybody.** The person themselves uses them from the phone.

## Consequences
- **A new version of Claude Code can bring a command that we do not know**, which goes as a prompt until somebody looks at it. `spikes/57-commands/own.sh` lists what is new, from its menu and its own word, and runs none of them; an ignored test does so for what a session without a terminal lists.
- A hub that is started with a policies file of its own has the admin's permit as that file has it. Until it is changed as the default was, its admins may do this on everybody's sessions, and its members not on their own.
- What stands in the queue was allowed when it was sent, and goes when its turn comes, though whoever sent it lost the right since. So it is with every prompt.
- On a machine that is shared, a session is the person's who started it and runs as the machine's user. Its person may send it `/config`, and the settings are the machine's user's, unless it runs in a sandbox.
- Other commands write something of the person's too: at a terminal `/model` and `/effort` save a default. They take the right to the model, as before.
- A program of the person's own that uses their device's credential is that device, here as everywhere.
