# ADR-0088: Labels are the tags, rules give them by directory, and statistics come from the hub's record

Status: accepted (ank, 2026-12-24); amended by ADR-0101, ADR-0104, ADR-0117
Date: 2026-12-14

## Context
The owner asked (2026-12-14, phase [[PHS-20261214-rk9bm8]] item 3) for a general tagging of
sessions, used to show statistics per project: tokens used, split by Claude account; the
time spent in sessions; turn lengths, how long the agent worked on its own with how many
tokens, which agent and at what settings; and other statistics worth having.

Sessions already carry labels: an app sets `key=value` pairs on a spawn, a resume keeps
them, a fork takes them, and every list filters by them (phase PHS-20261126-f3e51h item 5).
But only a spawn could set them, so the sessions started at a terminal, most of them, had
none.

[[EXP-20261214-rkr6pb]] read 30 days of one machine's transcripts, the lines the hub keeps:
an assistant message is spread over several lines that each repeat its usage (counting
lines about doubles it); subagents run in files of their own, 2.5 % of the tokens overall
but all of one project's; a turn takes 2 minutes at the median and 21 at the 90th
percentile; first-to-last time is 26 times the turns' own, so it is idle time; and under a
hub token no line names the account. The hub's record of accounts over time
(`session_accounts`, ADR-0086) is the only source for that.

## Decision
- **Labels are the tags.** `SetLabels` sets and removes labels on any session, live or
  ended, wherever it started (`SetLabels` in `operate`), at most 16 as on a spawn; a change
  is published to every watcher. `project` is the label statistics group by when asked for
  nothing else, but any key can be used.
- **Rules by directory.** A rule (`id`, a directory, labels) gives every session in that
  directory or under it the rule's labels for the keys it has none of: when the hub first
  stores the session, and, when the rule is set, the sessions it already holds there. A
  longer directory wins a key over a shorter one; a label set by hand or by an app wins over
  a rule. Rules are read by anyone who reads and set by an admin (`ViewLabelRules`,
  `ManageLabelRules`), as they label everyone's sessions.
- **Two small tables, kept by triggers.** As each transcript line is stored, the hub keeps
  one row per API message (`usage_messages`: its time, model, effort, whether a subagent's,
  its tokens by kind, and its tool calls added up over its lines) and one per prompt a
  person typed (`session_prompts`); the migration fills both from the lines already held.
  Statistics read these rows, not the lines' JSON; they outlive dropped transcripts
  (ADR-0065) and go with a deleted session.
- **`Stats`**: over a period, of the sessions the caller may see (and with given labels, on
  a given node), grouped by a label (`label:project` by default), the node, the account,
  the model, the directory or the launcher. Each group: sessions, API messages, tokens by
  kind, the subagents' part, splits by account (each message under the account its session
  ran under then), model and effort, tool calls; turns, from a prompt to the last answer
  before the next, with the time they took together (time spent), first to last answer,
  and the median, 90th percentile and longest turn, and at the 90th percentile a turn's API
  calls, tool calls and output (how far the agent went on its own).
- **Clients.** `saarthi ctl label`, `label-rules`, `label-rule`, `delete-label-rule` and
  `stats`; in the TUI a *Stats* tab (`g` grouping, `t` period) and `L` to label a session;
  in the app *Statistics* in Settings and *Labels* on *About this session*.

## Alternatives considered
- A tags table of its own beside labels: two ways to say the same thing, and the lists'
  label filters would not see tags.
- Statistics computed from the lines' JSON at each query: every assistant line of the
  period parsed every time, and none left once old transcripts are dropped.
- Counting at the node: the node does not know accounts (the hub does) nor the other
  nodes' sessions of the same project.
- First to last answer as "time spent": the experiment showed it is idle time.

## Consequences
- A session's statistics appear only for what its node sent the hub; the hub's own
  backfill covers what it already held.
- The permission mode in force is known per session, not per turn, so statistics do not
  split by it.
- Rules apply to sessions as they arrive and once when set; moving a directory or editing a
  rule later does not relabel sessions that already have the key.
