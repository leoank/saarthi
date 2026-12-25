# Node health and rate limits

Every node samples its machine every 30 seconds and the hub keeps the samples. Open a
machine's page with a tap on it under *machines*, or with *this machine* in a session's
sheet. A node that [lives in an app](../building/embedded-node.md) is no machine: it stands under *apps*, below them, by the
app's name. Under *load* a machine's page has a chart per metric over the last hour, 6 hours or 24 hours, refreshed
every minute, the first three at once and the rest behind *and … more*:

- **CPU**, **Memory** and **Disk** (the disk holding your home directory), in percent;
- **GPU** utilisation, on macOS;
- **Battery** charge, with whether it is charging, plugged in or on battery, and
  **Battery health**, what a full charge holds against what it held new, with the cycle
  count; only for a machine with a battery;
- **Load**, the one-minute load average;
- **Network in** and **Network out**, in MB/s across all interfaces;
- your Claude rate limits: **Claude 5-hour limit**, **Claude 7-day limit** and
  **Claude 7-day Fable limit**, in percent used.

Each chart shows the latest value, in pink when a disk, a battery or a limit is running out; tap one
for the peak and the times it spans. The full list of what a
node reports, including what is not charted, is in [Health metrics](../reference/metrics.md).

Beside the machine's seal stand whether it is up and the tailnet its link came over, and its node's
version at the top.

**awake**, under *runs with*, turns keep-awake on and off while the node runs
(on macOS, and on Linux where polkit allows the lock: a node that cannot hold the machine does not show it; `--keep-awake` sets it at start). On, the node keeps the machine out of idle
sleep while any session, or an agent in one, is busy, so a turn started from the phone finishes when the
screen turns off; lid-close sleep still happens. A session that only waits for you, for a permission, an answer or
a choice at its terminal, does so for an hour: then the machine may sleep, and the question stays open for when it
wakes. Its sheet says whether it holds the machine awake now. It shows the state the node
last reported; the node reports a change at once, and the page reads it back a few
seconds after you change it.

## Rate limits

Claude subscriptions have usage windows: a rolling 5-hour window, a 7-day window, and
weekly limits for some models. saarthi can chart how much of each you have used and
[alert you](../setup/notifications.md#rate-limit-alerts) when one is running out early.

Turn it on per node with `saarthi-node serve --claude-usage`. The daemon then reads the
OAuth access token Claude Code stored when you logged in (on macOS the login keychain
item *Claude Code-credentials*, elsewhere `~/.claude/.credentials.json`) and asks
Anthropic's usage endpoint every five minutes, the same numbers `/usage` shows in Claude
Code.

What this does and does not do with your credential:

- It **only reads** the token. It never writes, refreshes or copies it; Claude Code keeps
  refreshing it as usual, and the daemon picks up the new one on its next poll. A copy
  would be dangerous: a refresh in one place revokes the token everywhere else, which
  would log your own Claude Code out.
- It never logs the token or sends it to the hub; only the percentages and reset times
  leave the machine.
- If the endpoint answers *429 Too Many Requests*, the daemon waits as long as it is
  asked to, or doubles its wait up to 30 minutes, and goes back to five minutes after an
  answer. Polling every minute drew 429s for half an hour in testing, so the interval is
  deliberately slow. `--claude-usage-secs` changes it.

On macOS the first read may make the keychain ask whether `security` may read the item;
in testing the item allowed it without a prompt.

Without `--claude-usage`, the node reports the copy Claude Code itself keeps in
`~/.claude.json`, which only changes when you run `/usage`, so it can be hours or days
old. The `usage.age_s` metric says how old.

All the machines logged in to the same Claude account show the same numbers; turning it
on for one of them is enough.

The accounts the hub holds as [named tokens](../setup/hub.md#claude-accounts) have their
own figures, under *Claude* in the app's settings (*agents*), or by a tap on the wheel at the top of the home screen, and in `saarthi ctl accounts`. The
usage endpoint refuses those tokens, so they come from the sessions themselves: every API
answer the hub relays for a session under a token carries its account's windows (ADR-0051),
and the hub keeps the latest per account, with its time. With
[usage probes](../setup/hub.md#claude-accounts) on, the hub also runs a tiny turn under
each account about every half hour, so none is more than that old. The alerts go out for those accounts too, titled with
the account's name.
