# Moving a hub to the new record

A hub of 0.30 or later keeps its record in another shape than one of 0.29 or earlier, and does not
start on an older database: it says so and names the command below. The move is made once, by hand, and
the old file is only read, so it is also the way back.

Nodes and hub move together: a node of one side cannot link to a hub of the other.

## The move

On the hub's machine, as the user the hub runs as (`saarthi-hub` with the NixOS module, its files in
`dataDir`), with room for a second file of about the same size:

```console
$ cat hub.db > /dev/null                  # while the old hub still runs: what follows is then twice as fast
# systemctl stop saarthi-hub
$ mkdir v1 && mv hub.db* v1/              # with hub.db-wal, which can hold the last of it
$ saarthi-hub migrate-v1 v1/hub.db hub.db
```

Then start the new hub, and the new nodes. The command prints what it moved, in counts. A record of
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

Then start the old hub and nodes. What happened in between is in the new file only; to have the
conversations of that time in the old one too, delete `transcripts-acked.json` in each node's state
directory (`~/.local/state/saarthi`) before starting it: it then sends every transcript again, and the hub
keeps the lines it lacks.

To move again later, do as the first time with another folder than `v1`. Nothing is to be deleted at the
nodes: a node sees that the hub has less than it had, and sends that again.
