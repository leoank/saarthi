# Labels and statistics

The hub can tell you what a project cost and how its agents worked: tokens by Claude account
and model, the time spent, how long the agent ran on its own. It groups sessions by their
**labels**, so the first step is labelling them.

## Labels

A label is a `key=value` pair on a session, such as `project=saarthi` or `job=1234`. A
session can have up to 16. They come from three places:

- **An app** sets them when it starts a session (see [Apps](../building/apps.md)).
- **A rule** gives them by folder: every session in a folder, or anywhere under it, gets
  the rule's labels for the keys it does not have yet. A rule labels the sessions already
  recorded there when it is set, and each new one as it arrives, wherever it was started:
  the app, `ctl`, a terminal, `saarthi run`.
- **You**, on any session, live or ended: *Labels* on *About this session* in the app, `L`
  on a session in the terminal app, or `saarthi ctl label`. A label you set wins over a
  rule's. The terminal app asks for the `project` of a session that has none
  ([Projects](tui.md#projects)).

```console
$ saarthi ctl label-rule saarthi ~/workspace/repos/leoank/saarthi project=saarthi
labelled 212 sessions already there
saarthi  /Users/ank/workspace/repos/leoank/saarthi  project=saarthi
$ saarthi ctl label-rule saarthi-linux /home/ank/workspace/saarthi project=saarthi
$ saarthi ctl label laptop <session id> project=yajna -job    # set one, take one off
$ saarthi ctl label-rules                                     # the rules
$ saarthi ctl delete-label-rule saarthi-linux                 # its labels stay
```

A rule's folder is a path on the machine the session ran on, so one project checked out
in different places needs a rule for each. Setting rules is for the hub's admins, since
they label everyone's sessions. Labels show in a session's About sheet, and the sessions
list filters by them.

## Statistics

*Statistics* in Settings (the Agents workspace), the *Stats* tab of `saarthi tui`, and
`saarthi ctl stats` show usage over a period, one line per project by default:

```console
$ saarthi ctl stats --since 30d
by label:project, since 30d
                              sess  turns    active turn p50/90  output      in  cached  accounts · models
saarthi                         41    905  148h 20m    2m/22m   12.1M    55.2M    4.1G  mrclmb 81% · bodygram 19% · opus-5-5 96% · haiku-5-5 4%
(none)                          12    160   20h 05m    1m/18m    1.9M     8.0M  610.4M  mrclmb 100% · opus-5-5 100%
total                           53   1065  168h 25m    2m/21m   14.0M    63.2M    4.7G  mrclmb 84% · bodygram 16% · opus-5-5 96% · haiku-5-5 4%
```

- **sess**: sessions with an answer in the period; **(none)** holds those without the
  label.
- **turns**: from a prompt you typed to the last answer before your next one, how long
  Claude worked on its own; **active** is their time together, the time spent. The time
  from a session's first answer to its last is mostly idle, so it is shown apart. Neither the
  summary a compaction writes nor the conversation a fork brings along counts as a prompt of
  yours. A turn that began with the report of one of its agents, or with another session's message, is
  in *active* and is no turn of yours; a prompt you send from a client is yours, whatever kind of
  session it goes to. One you typed while Claude worked is part of the turn it joined.
- **turn p50/90**: the median turn, and the length nine turns in ten stay under.
- **output**, **in**, **cached**: tokens Claude wrote, tokens sent to it (new and written
  to the cache), and tokens read from the cache. Each answer counts once, its subagents'
  included.
- **accounts**: each answer counts under the account that served it, as the hub saw it pass;
  an answer from before 0.28.7, or under a machine's own login, under the account its session
  was on at the time. **models**: the model of each answer.

`--by` groups by `account`, `model`, `node`, `directory`, `launcher`, or another label
(`--by label:job`); `--since` takes `7d`, `12h`, a date or `all`; `--label key=value` and
`--node` narrow it, and `--session <id>` with `--node` to one session (`--by account
--since all` splits it by the accounts that served it, a switch midway showing as two).
The app and the terminal app show the same, and for the group you
pick: its accounts, models and effort levels, its longest turn, and how far the agent went
on its own: at the 90th percentile, how many API calls and tool calls a turn made and how
much it wrote.

The statistics come from what each node sent the hub, so they cover sessions on machines
with a node. A hub updated to this version counts what it already held too.
