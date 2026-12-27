# Notifications

Every notification the hub sends, with the kind `--no-notify` switches off. Setting
them up is in [Notifications](../setup/notifications.md).

| Kind | Sent when | On the phone |
|---|---|---|
| `permission` | a session has held a permission dialog for 10 seconds | "laptop: allow Bash?", or "allow Bash without its sandbox?", and the command, file, URL or pattern, with **Allow** and **Deny**. **Allow** is there only when the one line of the closed notification is all of the call; else, and before Android 12, it is **See all**, which opens the session. On a locked phone **Allow** asks you to unlock it first. When the text is not all of the call, it says so first, and what is not there: characters, inputs, what is written, or how it runs |
| `question` | a question has waited 10 seconds for an answer | "laptop: Claude asks" and the question; tapping opens the session to answer |
| `turn` | a session finishes what you asked for, when that took a minute or more: once for each prompt, and when the agents Claude started are done too, or have not been heard of for long | "laptop: turn finished" and the session's directory; "laptop: turn failed" with the error, when it stopped after its agents had worked |
| `ended` | a session exits or is killed | "laptop: session ended" and the session's directory |
| `usage` | a rate-limit window is used up, nearly used up or going fast, for a node's own login or a [Claude account](../setup/hub.md#claude-accounts) ("work account: ...") | the window and when it resets; tapping opens the node's health |
| `usage` | a [quota](../setup/hub.md#quotas) is four fifths used, or used up | "the project demo has used 25% of work's week, may use 30%"; "the project demo: a quota is used up", and what it was of |
| `sharing` | somebody shares an account with you; and when they share it no more, if a session of yours is under it | "maya shares work with you" and how much of it is yours; "work is not shared with you any more" and what stops |
| `token` | a Claude token expires within a month, once per expiry date | "Claude token work expires in 30 days" |

Push interrupts only when it should. A held request is alerted only if nobody answered
it in its first 10 seconds, at the terminal or in the app, and a turn only when it ran a
minute or more, timed from the earliest prompt you were not told the end of. After a time
in which the hub could not hear the node, one word stands for all that a session finished
meanwhile. The app shows nothing while it is in front, since it shows the
same thing itself, and gives the two kinds that matter most their own channels and
sounds: *Needs you* (a permission request or a question) with a rising chime, *Finished*
(a turn or a session) with a falling one. Android's notification settings for saarthi
list both, to silence or change separately.

To the ntfy topic (`--ntfy`), each is a plain message with a title, a body and a
priority: 5 (urgent) for a window used up; 4 (high) for a held request and the other
usage alerts; 3 (default) for a finished turn and an ended session.

To the app, through UnifiedPush, each is a JSON object the app turns into its own
notification. Its fields are `kind`, `node_id`, `node`, `title` and `body`, plus
`session_id` for anything about a session, `pending_id` and `tool` for a held request, for a permission also `whole`,
whether `body` has all of the call, and `sandbox_off`, whether it is made outside the agent's own sandbox,
and `window` and `key` for a usage alert, with `account` for an account's. One of a quota has `account`, `quota` (its id), `most`, `used` and `key`, and no node. One of `sharing` has `to`, `account` and `key`, and `node_id` and `session_id` when it is about one session. A `token`
reminder carries `account`, `expires_ms` and `key`.
