# Labels and statistics

The hub can tell you what a project cost and how its agents worked: tokens by Claude account
and model, the time spent, how long the agent ran on its own. It groups sessions by their
**labels**, so the first step is labelling them.

## Labels

A label is a `key=value` pair on a session, such as `project=saarthi` or `job=1234`. A
session can have up to 16. They come from three places:

- **An app** sets them when it starts a session (see [Apps](../building/apps.md)).
- **A rule** gives them by where a session began: in a folder or anywhere below it, or in a checkout of a repository. It labels the sessions
  already recorded there when it is set, and each new one as it arrives, wherever it was started: the app, a terminal, `saarthi run`.
- **You**, on any session, live or ended: *Labels* on *About this session* in the app, `L`
  on a session in the terminal app, or `saarthi label`. The terminal app asks for the `project` of a session that has none
  ([Projects](tui.md#projects)).

```console
$ saarthi label s_4f1c2a project=yajna --remove job          # set one, take one off
s_4f1c2a  project=yajna (client:ctl)
$ saarthi rule app project=app --remote github.com/me/app --dry-run
app: 212 sessions gain or change a label, 3 lose one (it is not set)
$ saarthi rule app project=app --remote github.com/me/app
$ saarthi rule work project=misc --dir '~/work'               # in quotes, or your shell writes this machine's home
$ saarthi rules
work  ~/work  project=misc  ana's
app  github.com/me/app  project=app  ana's
$ saarthi rule work --remove                                  # and the labels that it gave
```

### Rules

- **A folder** is a whole path, on each machine that has it, or begins with `~`, which is the home of the user on each machine. **A repository** is the host and the
  path of its address, without `https://` and `.git`: `github.com/me/app`, or `github.com/me` for all that are below. With `--node` a rule is for one machine.
- **Where a session began counts**, and no `cd` after that. Which repository that was, its machine reads in git's own files (the address of `origin`, or of the only remote that there is), and
  tells the name alone: a password in the address stays where it is. A machine whose node is older than 0.32 does not tell it, and a rule by repository does not reach its sessions.
- **What somebody set by hand stays**, whatever a rule says, and what they took off is not given again. Change a rule or remove it, and exactly
  what it gave changes with it. `--dry-run` says before how many sessions that is.
- **When several fit**, one's own go before everybody's; then a folder within the checkout, the repository, and a folder above it; then the longer. So a repository is filed as itself though all of `~/work` is `misc`.
- **A rule is for your own sessions.** Nobody else sees it or is labelled by it. An admin can make one for everybody (`--everyone`), or for somebody (`--person ana`), which they see and cannot change, and sees all. Where such a rule
  labels a session of yours you see the label, and that a rule gave it. A hub with a [policy file of its own](../setup/hub.md#policies-of-your-own) from before 0.32 lets nobody but an admin make one, until
  `own-label-rules` is copied into it from `saarthi ctl policies --full`.

The hub's page has them under [projects](../setup/hub.md#the-admin-page): with the sessions of no project beside them, by where they began.

`saarthi about <session>` and `--json` say of each label who set it. `saarthi ctl label-rule` and `label-rules` stay as they were: an admin's, for everybody, by a whole path.
Labels show in a session's About sheet, and the sessions list filters by them.
A [quota](../setup/hub.md#quotas) can go by a label: what you set on your own sessions brings them under one, and out of none that is another's.

## Statistics

*usage*, in the app's settings under *agents*, the *Stats* tab of `saarthi tui`, and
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
