---
id: AGS-20261226-gznfza
type: agent_session
schema_version: 1
title: "E5: Pi as a second harness, its driver, gate, records and sandbox"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-26T15:27+00:00
active: null              # last activity; `yajna log` moves it
finished: null
created_entities: []
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-26
author: agent:claude
---

## Task
From the coordinator ([[PHS-20261224-fy1g33]], E5): `harness/pi`. First T29, that a call which a harness asked about in its stream is over with its session; then the driver, the facts, the gate, usage, resume and fork from Pi's
tree, and Pi in a sandbox on both systems, against the stand-in model of [[EXP-20261225-eza01j]], as there is no key yet. Three things have to hold and be shown: it fails closed and says why; neither the session nor the project turns it off; `manual` asks
for what reaches out of the directory by reading too.

## What happened
- T29: the holds of a stream are let go with their turn and with the process.
- The gate is an extension that the node writes for each start. What each part rests on was tried against the real Pi 1.11.0 before it was built, and the tests run the real one: `crates/hub/tests/pi.rs` (through a hub, a node and a client) and `crates/node/tests/boxes_pi.rs`.
- Fails closed: six ways in which our extension can be missing, broken, mute or another's, each refused at the start with its reason, and no prompt reached the model; one that throws at a call refuses the call; and a held call is not run when whoever held it is gone.
- Neither project nor session turns it off: extensions, packages and settings in `.pi` and in the person's own directory are not loaded, with a control that they load without our flags. What the session writes over our extension's file changes nothing in that session, and the next start writes it anew. In a sandbox it can neither write it nor remove it.
- **Surprises.** A server that a session is lent was out of its reach: Pi keeps a server's tools for scripts unless told `exposure: direct`. Pi takes a model id that it does not know at a start, and at a resume takes its default in its place without a word. Its executed calls wait for all the gates of one answer.
- With 0.30.0, by hand: its hub carries sessions of Pi (gates, steering, resume, usage), has no fork of one ("the hub reads no records of pi"), and does not list its modes. Its command line and terminal UI show and steer them against either hub. The phone's app was not run; it has the same core.

## To repeat with a real key
Nothing here says that a real model goes well with it. With a key at hand, on a machine whose node is this version and whose `pi` has the key (`pi`, then `/login`, or `ANTHROPIC_API_KEY` in the login shell's profile), and with `<node>` its name:

```
s=$(saarthi start <node> ~/scratch/pi "Read a file here and tell me what it is" --create --harness pi --own-login --model anthropic/claude-haiku-5-5)
saarthi wait $s; saarthi show $s                          # 1. a turn, with thinking; `read` asks nobody
saarthi send $s "Run: echo hi > made.txt" --until request # 2. held: exit code 7
saarthi deny $(saarthi ls requests --json | jq -r .id) "write hi2 instead"; saarthi wait $s   # 3. what it makes of a no
saarthi kill $s; saarthi resume $s "What did I ask first?" --wait   # 4. the thinking's signature after a resume
saarthi fork $s "And what was the last thing?" --wait     # 5. and after a cut
saarthi stats --group model --since 1h                    # 6. the tokens beside the provider's own page of its use
```

Then the same with `openai/<a model>`; once with a key that is not valid and once over the provider's limit, for the words that come back; and in a sandbox with the key in `env` and the provider on the list, `api.anthropic.com:443`. What each should show is in *What is left to repeat with a key* of [[EXP-20261225-eza01j]].

## What E4 has to give (ADR-0108)
- `Harness::takes` in place of `takes_accounts`, so that a start under an account of Pi's providers is not refused.
- The default account by harness at a node: today a node whose default is an account of the hub's needs `--own-login` for each start of Pi.
- The relay for the providers, and the proxy's address for `gate.js`, which then writes the credential's header; with it the key leaves the sandbox.
- The model by the provider's id, which Pi is given as `<provider>/<id>`.
- A cost in the `Usage` fact, which Pi says for each answer and nobody keeps yet.
