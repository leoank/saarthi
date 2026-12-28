# ADR-0093: The model pickers follow each account's Models API list

Status: accepted (ank, 2026-12-24); amended by ADR-0108
Date: 2026-12-22

## Context
The app's and the TUI's model pickers offered Claude Code's aliases (`fable`, `opus`,
`sonnet`, `haiku`) from lists built into each release, and the efforts from another. An alias
resolves to the newest model the session's Claude Code version knows, so a new model (Opus 5.6
and Sonnet 5.6 on 2026-12-21) could not be named from saarthi, and a machine with an older
Claude Code silently got the older one. [[EXP-20261222-e14df0]] found that the Models API
(`GET /v1/models`) answers to each of the hub's accounts through its relay (ADR-0051), at no
cost in tokens, with every model the account can use: its id, display name, line, lifecycle
and the effort levels it takes. Claude Code takes a full id everywhere (`--model`,
`set_model`, `/model`). The same experiment found that a `/model` typed at a terminal asks to
confirm after the first turn and saves the choice as the user's default.

## Decision
- **The hub serves each account's models** (`ListModels`, by account; the first the client
  may see when none is named): the account's `GET /v1/models` through the relay's client,
  active models only, newest first, each with its id, display name, line and efforts. It
  keeps each account's list for an hour and answers from the stale one when the API cannot
  be reached.
- **The pickers offer** Claude Code's default, the aliases ("Opus (latest)" and so on, the
  model each now names shown beside it), then every active model of the session's account,
  newest first. The efforts offered are the picked model's; an alias's are those of its
  line's newest model. Without the list (an old hub, no account) they fall back to the
  aliases and the five efforts, as before.
- **A wrapped session's switch** is still typed (ADR-0027), as `/model <value>`, an Enter
  after a pause, then `/effort <value>`: the Enter confirms Claude Code's "Switch model?"
  when it opens and does nothing when it does not. The node puts back the `model` and
  `effortLevel` it found in `~/.claude/settings.json`, so a switch from saarthi changes that
  session only, not the user's default for new sessions.

**Amended 2026-12-28, for agents whose models are not an account's.** The owner started Pi from the phone without naming a model, had no reply, and was shown Claude's list: "the models selection sheet is wrong". Pi had taken the first of its own, at a server where nobody listens.
- **A list is of one start or one session**, by machine, agent and account, or by session (`Accounts.Models`), and **never another's**: where nobody can say, the answer says why, and a name can be typed.
- **Under the machine's own login the node asks the agent** as a list is opened (`Harness::lists`): Pi by its RPC, in 0.2 s, with no session and nobody asked ([[EXP-20261228-23xen5]]). Kept for 20 s, as a person's `models.json` may change any day. The provider's address stays on the machine. Whoever may start a session there may ask.
- **The one that is taken when none is named is said beside the choice**, as *Pi's own: lmstudio/google/gemma-4-e4b*. Whether its server is there Pi does not know, and nor does the list.
- Claude Code under its own login has no list, and its aliases as ever. Codex is not asked yet.

## Alternatives considered
- **Claude Code's `list_models`**: one entry per line, no older models, and only what the
  version on each machine knows; it needs a running headless session to ask.
- **A list in each release**: what we had; every model release needs a saarthi release.
- **Newest model per line only**: shorter, but an older version cannot be picked again.
- **Leaving the default as Claude Code saves it**: a switch made for one session from the
  phone would change what every new session on that machine starts on.

## Consequences
- A new model is offered as soon as the API lists it, within the hour, with no release.
- The hub makes one small API call per account and hour while pickers are opened.
- The node edits two keys of the user's Claude Code settings after a switch it typed; a
  change the person makes to them in the same few seconds can be overwritten.
