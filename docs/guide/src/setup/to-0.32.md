# Changing to 0.32

From 0.31 to 0.32 nothing has to be moved by hand. A hub and a node of the two releases work together, whichever is the newer, and so do the app and the command line of 0.31 with a hub of 0.32. The order is the same as [before](to-0.31.md#the-change): the hub,
then the machines one by one, then the command line and the app.

## Why soon

- **The Android app of 0.31.0 ends whenever a session is started from it.** That is mended in 0.32.
- **On Linux, a command that you allowed could change what its session asks about.** Up to 0.31 a program that a session left running could reach the session's own streams through `/proc`, and for one switched Claude Code to *accept edits*. In a session that a node of 0.32 starts there is nothing to open. It holds from a session's next start or resume on, so resume those that go on. What a command did before is not undone by that, nor by a stricter mode.
- **A hub of 0.31 takes any text for an id**, which matters once somebody else has a machine at it: see below.

## 0.32.2

Take this one in place of 0.32.0, on every Mac first of all. There is no 0.32.1 but for the app.

- **On macOS 27 Claude Code's hooks are heard again.** That system tells some programs of their own connections alone, and a node of 0.31 or 0.32.0 then refuses every hook: sessions of Claude Code ask you nothing there and have no question tool, though they answer. Sessions that go on need nothing but the node's restart.
- **An agent that you install is offered within five minutes**, and Claude Code only on a machine that has it.
- **The Android app of 0.32.0 ends when the phone is folded or unfolded with a menu open.** That is mended.

## What you will notice

- **A label says who set it**, and a [rule](../using/statistics.md#rules) that is changed or deleted takes back what it gave. A label that you have today counts as the rule's where that still gives it, and as set by hand where not.
- **A rule by repository needs the machine to be of 0.32**, as its node reads which repository a folder is of. Until then its sessions are filed by folder alone.
- **Members make rules** for their own sessions. If your hub has a `--policies` file of its own, copy `own-label-rules` into it from `saarthi ctl policies --full`; without it only admins make them.
- **A session can count for two [quotas](hub.md#quotas)**: a label that a member sets no longer takes it out of one.
- **An id is one word.** What a machine calls its sessions, requests and shells is taken as an id only when it is letters, digits, `_` and `-`, since people paste ids into a terminal. A hub of 0.31 takes any text, so until yours is on 0.32 look at an id before you paste it when the machine is somebody else's. A session that was taken under such a name is shown to nobody any more.
- **A fork or a resume is asked about with the mode that it goes on in**, so a policy that forbids starting in `bypassPermissions` holds for those too.
- **Sessions of Pi and Codex say their mode** from the start, and it can be changed: Pi's while it works, Codex's between two turns. A machine says which models Pi has there, and which it takes when none is named.
- **A model of your own** can be an [account at the hub](hub.md#a-model-of-your-own), for sessions of Pi. A machine's usual account is now each agent's own: the one that you had set is Claude Code's.

## Back to 0.31

A node goes back by its old program alone. The hub needs one line, and no copy of its record, as 0.32 only added tables. With the hub stopped, as the user it runs as:

```console
$ sqlite3 hub.db 'DELETE FROM _sqlx_migrations WHERE version > 8'
```

[On NixOS](to-0.31.md#back-to-030) it is the same line with `sudo -u saarthi-hub`, on the record's whole path. Without it 0.31 does not start, and says that the record *was last written by a newer hub*. Nothing is harmed: stop the service, run the line, start it.

With an account at [a server of your own](hub.md#a-model-of-your-own), take its line out of the accounts file and `--model-servers` off the command: 0.31 reads neither, and would leave out all accounts of the file. One that was added on the page it leaves out by itself.

Then start 0.31. It keeps every label as it stands, and the rules that it knows: those for everybody, on every machine, by a whole folder. The others do nothing there and are not listed. **A quota goes by the labels as they stand there**, so a member's label takes a session
out of one again.

When 0.32 starts again nothing has to be taken out first. The rules that 0.31 did not know are there, and file what began meanwhile. What was set or deleted there is taken as it is, and a label that a rule gave which is gone counts as set by hand.
<!-- tried with the released 0.31.0 on one record, there and back -->
