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
`dataDir`), with room for a second file of about the same size:

```console
$ cat hub.db > /dev/null                  # while the old hub still runs: what follows is then twice as fast
# systemctl stop saarthi-hub
$ mkdir v1 && mv hub.db* v1/              # with hub.db-wal, which can hold the last of it
$ saarthi-hub migrate-v1 v1/hub.db hub.db
```

Then start the new hub, and the new nodes. Sessions may run on and end meanwhile: a new node reads the
transcripts of those that ended in the hour before the old hub was last heard, and since, and sends what the
hub lacks. The command prints what it moved, in counts. A record of
3.3 GB took about two minutes. Until it is whole the new file is `hub.db.part`; when a run fails, run it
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

## The way back

Stop the new hub and nodes. Everything of the new record goes out of the way first: a `hub.db-wal` of it
beside the old file would spoil that. The old hub gets a copy, so that the file you moved from stays as
it was.

```console
# systemctl stop saarthi-hub
$ mkdir v2 && mv hub.db* v2/
$ cp v1/hub.db* .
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
