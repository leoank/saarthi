---
id: EXP-20261209-krtvaq
type: experiment
schema_version: 1
title: Where does Claude Code's suggested next prompt come from, and can a node read it so the app and saarthi tui offer it?
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-09
author: agent:claude
protocols: []
materials: []
tags: [tui, android, claude-code, prompt-suggestion]
review: approved
approval: {by: ank, on: 2026-12-24}
asks: Where Claude Code's suggested next prompt comes from, and whether a node can read it
found: 'positive (draft): a request of its own after each turn, on only with `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=1` here; a headless session with `--prompt-suggestions` writes a `prompt_suggestion` message, a terminal one fires a `SubagentStop` hook with the suggestion as its last message'
---

## Question
Claude Code's own terminal suggests the next prompt after a turn: grey text in the input box
that Tab (or →) accepts. The owner would like the app and `saarthi tui` to offer the same
for any session ([[PHS-20261209-gmam6v]]). Where does the suggestion come from, when is it
made, and can a node read it, so it travels to the hub and the clients like the rest of a
session; or would saarthi have to make its own?

## Hypothesis and predictions
H1: Claude Code makes the suggestion itself after a turn, with a request of its own to the
API (a small model, the conversation's end as input), keeps it in the terminal's memory and
writes it nowhere a node reads: not the transcript, not a hook's input, not a file under
`~/.claude`. Then a node cannot read it from what it watches today.

H2 (if H1 holds): the request goes through `ANTHROPIC_BASE_URL`, so for a session whose API
traffic passes the node (a sandboxed session's proxy, a spawned session under a hub token,
ADR-0050, ADR-0051) the node can recognise the suggestion request and read the answer in
flight, without a request of its own.

If neither holds (the suggestion is made where no proxy sees it), saarthi would make its
own: a cheap request after each turn, from the node or the hub, at a cost per turn.

If H1 is false (the suggestion is written somewhere readable), the node streams it as an
event and the clients show it, the simplest outcome.

## Plan
1. A RUN page and script first: [[RUN-20261209-ks25n2]].
2. Static: in the Claude Code bundle this machine runs, find the feature: the setting or
   flag that turns it on, when it runs, the request it sends (model, prompt, anything that
   marks it) and where its result goes.
3. The record: look for suggestion-shaped data in this machine's transcripts.
4. Live, in a throwaway directory: Claude Code in a terminal (tmux), one short turn on the
   cheapest model, with its API traffic through a logging proxy (`ANTHROPIC_BASE_URL`, the
   authorization header never written) and its hooks posted to a listener; then compare the
   screen (is a suggestion shown), the transcript, the hooks' inputs, the files changed under
   the config directory, and the requests (is there one for the suggestion, and what came
   back).

## Success criteria
- Known, from the bundle and a live turn: where the suggestion is made and where its text
  ends up, and whether a proxied session's traffic carries it.
- A recommendation for the phase: read it (where), relay it (how), or make our own (cost),
  with what the app and the TUI would show.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-09), for the owner to approve. Positive, by a third way neither
hypothesis named: H1 held in part (Claude Code makes the suggestion with a request of its own,
and writes it to no transcript or file), but a node can read it without the proxy (H2 held as
well, and is not needed):

- A headless session (as the node runs a spawned one) started with `--prompt-suggestions`
  writes `{"type": "prompt_suggestion", "suggestion": "…"}` on its stdout after each turn's
  `result`; the node already reads that stream.
- A session in a terminal shows it dim in its composer and fires a `SubagentStop` hook whose
  `last_assistant_message` is the suggestion and whose `agent_type` is empty (a real
  subagent names its type); the node already receives that hook from every session.
- Here neither came unless `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=1` was set (clearing
  nixpkgs' `DISABLE_NON_ESSENTIAL_MODEL_CALLS=1` and the flag were not enough); where the
  owner saw it on by default, a server-side gate likely decides. The setting
  `promptSuggestionEnabled: false` turns it off.
- Each suggestion is one more request on the session's model with ten messages: a cost per
  turn on the session's account.

For the phase (item 16): the node starts spawned sessions with `--prompt-suggestions` and the
variable, reads `prompt_suggestion` from their stream and a terminal session's suggestion from
its empty-`agent_type` `SubagentStop`, and sends it as a session event; the app and the TUI
show it dim in the prompt box, taken with Tab (or a tap), and drop it at the next prompt.
Whether to set the variable for terminal sessions (`saarthi run`) is the owner's call: it
turns the feature on in their terminals too.
