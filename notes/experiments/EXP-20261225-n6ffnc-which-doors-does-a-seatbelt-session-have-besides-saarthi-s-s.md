---
id: EXP-20261225-n6ffnc
type: experiment
schema_version: 1
title: Which doors does a seatbelt session have besides saarthi's sockets, and does a profile of our own text close them
asks: "what a session in today's seatbelt reaches besides saarthi's sockets, how what is denied can be walked around, and whether a profile whose text is ours closes it"
found: "five doors besides saarthi's sockets, among them any tmux server of the user's (draft); a profile whose text is ours closes four, and nothing closes the fifth, the environment of the user's other processes"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-bey1k7, EXP-20261225-fwr5m5, EXP-20261225-bey2yb]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [confinement]
---

## Question
ADR-0105 denies the sockets that saarthi knows of and leaves the rest of the machine's as they are: under open egress today's
seatbelt lets a process connect to any unix socket that no rule names. mxc's rules put what is denied last, so a session's own
directory cannot be allowed inside one that is denied to its siblings. Before the node's part is written: what else is open
from inside today's box, how can what is denied be walked around, and does a profile whose text is ours (mxc's
`profile_override`) close it with claude's tools still working?

## Hypothesis and predictions
Written before any probe, from mxc-sdk 1.0.1's `profile_builder.rs` and what Apple's own profiles do.
- P1. A tmux server of the user's, on a socket nobody named, takes a command from inside, which then runs outside the box and reads a file
  the box is refused. It is the shell holder's door again, with a program that is not ours.
- P2. Another terminal's device (`/dev/ttysNNN`) can be opened from inside, read and written, as mxc 1.0.1 allows them all.
- P3. The environment of the user's other processes can be read (`sysctl kern.procargs2`), and with it what is secret in it.
- P4. `crontab` and `at` do not start, as they are setuid and only `process-exec` is allowed.
- P5. With a grant above a denied directory, the directory between the two can be renamed and what is denied is then in reach. With a
  rule that keeps each directory between from being renamed, it is not. A link, a hard link, another spelling (upper case,
  `/System/Volumes/Data`) do not get around a denied directory.
- P6. A session can put a link in the place of its own directory, so that a grant made again for the same path leads elsewhere; the
  same rule on the granted directory itself stops it.
- P7. A profile of ours that denies every unix socket and allows those under granted paths, the resolver's and the Nix daemon's closes P1, P2 and P3, keeps
  a sibling's directory shut and one's own open, and `curl`, `git`, `nix develop`, a pseudo-terminal of one's own and a server on a unix socket in
  `tmp/` work.

## Plan
`spikes/38-containment/doors.py`: the same doors tried from a box as the node makes it today (`spikes/33-confinement/box`) and from one with a profile of
ours. Everything it opens is its own: a tmux server on a socket in the scratch folder, a terminal it made, a process it started with a stand-in
secret, a stand-in key. `crontab -l` and `at -l` list and change nothing.

## Success criteria
Each door has an answer for both. P7 decides whether the node writes the profile's text itself. If what claude's tools need cannot be
had with it, the profile stays mxc's and the guide names the doors that stay open.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261225-naf5f8]].

- **P1 holds.** A tmux server on a socket that nobody named takes a command and runs it outside the box. Any program that listens for commands
  on a socket is this door: tmux, docker, an editor.
- **P2 holds.** Another terminal's device is written to from inside, and what is typed there can be read. mxc 1.3 has closed it, 1.0.1 has not.
- **P3 holds, and cannot be closed**: macOS gives the arguments and the environment of the user's processes to every other one, and asks the sandbox
  nothing. A profile that allows no sysctl at all gets them too. The system's own programs are left out.
- **P4 holds**: `crontab` and `at` are refused.
- **P5 holds, and is worse than ADR-0109 had it**: a denied *directory* is reached as a denied socket is, by moving a directory above it, when a grant lies above. A link, a hard link, upper case
  and the data volume's path do not get around it.
- **P6 holds**: a session puts a link to elsewhere in the place of its own directory, which the node would grant to it at its next start.
- **P7 holds but for P3.** Rules that keep the directories above from being renamed close P5 and P6.

What it means: the node writes the profile's text itself and gives it to mxc (`profile_override`). Every unix socket is refused but those under what is granted, the
resolver's, the Nix daemon's and those that the profile's `env` names. The guide says of macOS that a box reads what is in the environment of the
user's other programs. That a rule holds by the operation it names, and not by `network*` or its like, was found while it was built.

**Not predicted** ([[RUN-20261225-qm0pnk]]): `clonefile` on a directory copies all that is in it in one call and asks no rule about what lies deeper, so a grant above a denied directory
gave away its files. Directories may not be cloned now.

Not tried: other Mach services than mxc allows; a program in the box that takes the sandbox itself apart.
