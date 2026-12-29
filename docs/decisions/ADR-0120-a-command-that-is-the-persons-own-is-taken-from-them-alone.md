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

**3. What is one**, of Claude Code: a prompt that begins with `!`, at a terminal; `/config` and its other name `/settings`, with whatever its menu completes to them. By the mailbox of a session that was started by hand, headless for `!`, and
over Pi's RPC these are words, and stay a prompt.

**4. No start and no fork begins with one**, whoever starts: there is no person's session yet, and nothing that it would be good for.

**5. A policy can widen it on purpose**, by naming the action. A permit for *every* action gives it as well, as it always gave what came later.

## Alternatives
- **An `if` in the hub.** It could not be widened, and nobody would find it among the policies.
- **A `forbid` for all but the person.** It holds against every permit, so no policy could give it to somebody.
- **Refusing both to everybody.** The person themselves uses them from the phone.

## Consequences
- A hub that is started with a policies file of its own has the admin's permit as that file has it. Until it is changed as the default was, its admins may do this on everybody's sessions, and its members not on their own.
- What stands in the queue was allowed when it was sent, and goes when its turn comes, though whoever sent it lost the right since. So it is with every prompt.
- On a machine that is shared, a session is the person's who started it and runs as the machine's user. Its person may send it `/config`, and the settings are the machine's user's, unless it runs in a sandbox.
- Other commands write something of the person's too: at a terminal `/model` and `/effort` save a default. They take the right to the model, as before.
- A program of the person's own that uses their device's credential is that device, here as everywhere.
