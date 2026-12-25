# Moving a hub to the new record

A hub of 0.30 or later keeps its record in another shape than one of 0.29 or earlier, and does not
start on an older database: it says so and names the command below. The move is made once, by hand, and
the old file is only read, so it is also the way back.

It has to be the very file that the old hub was stopped on, with its `hub.db-wal`, and never a copy from before, such
as a backup or one you tried the command on: the nodes know what they sent the old hub and do not send it
again, so what the copy lacks would be missing for good, and nothing would say so.

Nodes and hub move together: a node of one side cannot link to a hub of the other. It is refused, says so in its
log, tries again, and sends what it kept once the two are of one side.

## The move

On the hub's machine, as the user the hub runs as (`saarthi-hub` with the NixOS module, its files in
`dataDir`). The hub makes no copy of its own: the old file, kept in `v1/`, is the only way back. Have room for two and a half
times the old file beside it: the new one is about two thirds of it, and the way back puts a second copy of the old one there.

```console
$ cat hub.db > /dev/null                  # while the old hub still runs: what follows is then twice as fast
# systemctl stop saarthi-hub
$ mkdir v1 && mv hub.db* v1/              # with hub.db-wal, which can hold the last of it
$ saarthi-hub migrate-v1 v1/hub.db hub.db
```

Then start the new hub, and the new nodes. [On NixOS](#on-nixos) the steps have another order. Sessions may run on and end meanwhile: a new node reads the
transcripts of those that ended in the hour before the old hub was last heard, and since, and sends what the
hub lacks. The command prints what it moved, in counts. A record of
4.9 GB took two to three minutes on a small server. Until it is whole the new file is `hub.db.part`; when a run fails, run it
again. It refuses a new file that is there already, and notices a hub that still writes to the old one.

What is different afterwards:

- Every session has a [new id](../using/ctl.md#steering), `s_…`. Policies that name one are rewritten; an app that
  kept ids finds its sessions by their labels, or by `harness_session`, which is the old id.
- Turns that the API refused, or that were interrupted at a terminal, have an end of their own, where
  before the next turn's was given for theirs.
- In the statistics, prompts are what was asked: a compaction's summary is none any more, and a
  message from another session is counted apart. Prompts sent from a client to a session started by
  hand, before the move, are among those, as nothing had recorded who sent them.
- Health older than seven days is left behind.

### Names that changed

What was called a *Claude token* is an **account** everywhere, as other providers will have them too. What you have
written by the old names goes on working:

| Until 0.29 | Now | The old name |
|---|---|---|
| `saarthi-hub --claude-tokens` | `--accounts` | works; the file is the same, `<name> <token>` lines |
| the NixOS option `claudeTokensFile` | `accountsFile` | works, with a warning when the system is built |
| `saarthi run --claude-token`, and on `ctl`'s `spawn`, `resume` and `fork` | `--account` | works |
| `ctl tokens`, `token-expiry`, `token-model`, `default-token` | `accounts`, `account-expiry`, `account-model`, `default-account` | works |
| in policies: `ClaudeAccount`; `SetClaudeTokenExpiry`, `SetClaudeTokenModel`, `SetDefaultClaudeToken`; `GetClaudeToken`, `UseClaudeApi` | `Account`; `SetAccountExpiry`, `SetAccountModel`, `SetDefaultAccount`; `GetAccount`, `UseAccount` | works, in the policies file and in those stored; the move writes the stored ones by today's names |
| an account called `local` | | refused: a machine's own login is called that. One line of it in the accounts file leaves out **all** of the file's accounts, and the log says so. One that the old record knows stops the move. Rename it before, as below |

To rename an account called `local`, to `mine` here, give it that name in the accounts file, and in the old record with
`sqlite3 hub.db`, once the old hub is stopped and its file is kept beside:

```sql
UPDATE claude_tokens SET name = 'mine' WHERE name = 'local';
UPDATE sessions SET claude_token = 'mine' WHERE claude_token = 'local';
UPDATE session_accounts SET claude_token = 'mine' WHERE claude_token = 'local';
UPDATE answer_accounts SET claude_token = 'mine' WHERE claude_token = 'local';
UPDATE nodes SET default_claude_token = 'mine' WHERE default_claude_token = 'local';
DELETE FROM claude_secrets WHERE name = 'local';
```

One that was added on the admin page has to be added there again, under its new name: its token was sealed under the old.

`saarthi.control.v1`, which the app and your own programs speak, keeps its names. A push for an account carries it as
`account`, and as `claude_token` as before.

## On NixOS

Make the new system first and switch to it last. The new hub is found by its path, and none starts in between: a new hub
that finds no `hub.db` begins an empty one, which the command then refuses to write over.

```console
$ nixos-rebuild build --flake .#hub
$ new=$(sed -n 's/^ExecStart=\([^ ]*\) .*/\1/p' result/etc/systemd/system/saarthi-hub.service)
# systemctl stop saarthi-hub
# cd /var/lib/saarthi-hub                             # dataDir
# sudo -u saarthi-hub sh -c 'mkdir v1 && mv hub.db* v1/'
# sudo -u saarthi-hub $new migrate-v1 v1/hub.db hub.db
```

Whatever upgrades that machine by itself stays off until then. Should the new system start first after all, its hub names the
command, stops, and is started again every few seconds: stop it before you move the file.

`nixos-rebuild switch` then starts the new hub on it.

## The way back

Stop the new hub and nodes. Everything of the new record goes out of the way first: a `hub.db-wal` of it
beside the old file would spoil that. The old hub gets a copy, so that the file you moved from stays as
it was.

```console
# systemctl stop saarthi-hub
$ mkdir v2 && mv hub.db* v2/
$ cp v1/hub.db* . && sync                 # until it is on the disk: the old hub gives up when its first write waits for half a minute
```

Then start the old hub and nodes. The old nodes send the transcripts of the sessions that run then, whole,
and the old hub keeps the lines it lacks. A session that ended in between it never hears of: that one is in the
new file, and in its transcript on its machine.

## Moving again

As the first time, from the file the old hub was stopped on; and what you had deleted on the new record is deleted
again, before a node that still has its transcript sends it:

```console
# systemctl stop saarthi-hub
$ mkdir v3 && mv hub.db* v3/
$ saarthi-hub migrate-v1 v3/hub.db hub.db
$ saarthi-hub delete-again v2/hub.db hub.db
```

Nothing is to be deleted at the nodes: a new node sees that an old one has run since it did, and sends every
transcript again that is still on its machine, of the sessions that ended too (Claude Code deletes them after a
month, unless its `cleanupPeriodDays` says otherwise). So the new record has every conversation then. What is in
no transcript stays in `v2/hub.db`: a name, a label or a draft given in between, who allowed a request, and
which account a session ran under. Those sessions have other ids than they had there.
