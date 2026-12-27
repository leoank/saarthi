---
id: EXP-20261227-cyfak7
type: experiment
schema_version: 1
title: Does the change from 0.30.3 to 0.31 go on NixOS as it did on the Mac, by the modules, with the hub as a system service and the nodes as home-manager's user services
asks: Do hub and nodes that run by the modules, as systemd's services on NixOS, go from 0.30.3 to 0.31 in either order, back and there again, with nothing lost or twice, no step by hand but the guide's, and files and sockets that only their user can open
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261226-qc8ea6]
created: 2026-12-27
author: agent:claude
protocols: []
materials: []
tags: [cutover, record, nixos]
---

## Question
[[EXP-20261226-qc8ea6]] rehearsed the change on a Mac, with programs that a script started and stopped. The owner's hub is a NixOS service on ghost001 with `/srv/saarthi` as its place, and the nodes of the Linux machines are user services that home-manager writes. There a unit is stopped by its whole control group, a hub runs in systemd's
sandbox, and what is restarted at a switch is decided by the units' text. Does the change go there as it did on the Mac?

## Hypothesis and predictions
Written before anything was run, from the modules, the two releases' code and rebelfleet as it is read.
- P1. The hub's service starts on 0.30.3's record at the switch, with no step by hand; it is away for less than 5 s, most of it systemd's. Its unit's sandbox needs nothing new. `hub.sock` is the hub user's alone (0600) in a directory that others cannot enter.
- P2. A request that is held as the hub is switched is open afterwards and can be allowed, for a headless session and for one under `saarthi run`. A turn that waits at the API goes on.
- P3. The switch of a home restarts `saarthi-node` and not `saarthi-shells`, whose unit's text is the same in both releases: an open shell goes on with what was set in it. The node's headless sessions end with its control group and are resumed; one under `saarthi run`, in a session of its own, goes on.
- P4. The machines first and the hub a day later goes as well. What is new is refused in words meanwhile.
- P5. The guide's way back works as the hub's user from a shell: one line with the hub stopped, and the four tables dropped before the way there again. The files keep their owner. Without the line 0.30.3 does not start and says why, and systemd starts it over and over, every 5 s, without harm.
- P6. `owner = "ank"` renames the first person once; a later restart changes nothing; `owner = "owner"` takes it back, and 0.30.3 knows them then.
- P7. A folder that `~/.claude.json` of the user has as trusted goes with its settings from the first session on 0.31; one that it has not goes without, and says so. `trusted.json` is the user's alone.
- P8. The command line of 0.30.3 lists, prompts, allows and resumes at the hub of 0.31.
- P9. No line of any service's log says ERROR, but for what the test does by force.
- P10. If something fails, it is a path or a permission of a service, and not the record: that was tried with more on the Mac.

## Plan
`spikes/47-to-0.31-nixos`: two virtual machines on a Linux builder, as `checks.boxes` runs its. `ghost001` is as rebelfleet has it: the hub by `nixosModules.saarthi-hub` with files of tokens and accounts, a key for sealed accounts, the admin page with a certificate, ntfy beside it, `/srv/saarthi`; and its own node by the home-manager module within NixOS. `oppy` has a
home of its own, switched by home-manager alone. Their first state is built from 0.30.3's own flake, its modules and packages, and the second from this tree's. Two things differ from the owner's: the Claude API is a stand-in within the test, as the hub is built with its address in place of Anthropic's, and there is no tailnet. Claude Code is the stand-in of [[EXP-20261226-qc8ea6]].

On each machine a live headless session, on `oppy` one under `saarthi run`, a held request, an open shell. After each step: nothing lost or twice in the record against the transcripts and against a copy of the rows from before; each session prompted; a request held and allowed; units, files, permissions, logs.
1. `hub-first`: the hub, then `ghost001`'s node, then `oppy`; the owner's name; back by the guide, and there again.
2. `nodes-first`: `oppy`, then `ghost001`'s node, the hub at last.
3. `together`: `ghost001`'s hub and node in one switch, as its deploy does; back in one switch with the guide's line; what a hub of 0.30.3 does without that line.
Each part is a test of its own and they can run at the same time.

## Success criteria
As in [[EXP-20261226-qc8ea6]]: any row, line, session or request that is lost, there twice, or somebody else's stops the change. So does a step by hand that the guide does not name, a service that does not come up by itself, a file with a secret or the record that another user can read, and a hub away for more than a minute.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
