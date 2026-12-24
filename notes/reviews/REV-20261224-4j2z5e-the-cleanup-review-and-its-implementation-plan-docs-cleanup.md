---
id: REV-20261224-4j2z5e
type: review
schema_version: 1
title: The cleanup review and its implementation plan (docs/cleanup-plan.md)
project: PRJ-0001
target:
  kind: range               # branch | range | page | run | experiment | phase
  ref: c6078e0..HEAD
base: c6078e0eca5656d44d0575ed6f8efe53be857e99
head: 3d2c379832ff5aeca9b2a0a2ac55c89c87f5e61d
rounds: [c6078e0eca5656d44d0575ed6f8efe53be857e99]
paths: []
about: [AGS-20261224-3r6z9g, AGS-20261224-e5mb6r, AGS-20261224-ebb2vf, AGS-20261224-emf186, AGS-20261224-frrwf5]
status: approved          # open | changes_requested | approved | merged | closed
created: 2026-12-24
author: agent:claude
---

## Summary

One document, `docs/cleanup-plan.md`, written over five sessions on 2026-12-24: a review of saarthi as it stands, the design to move to, and
a plan in phases for an implementing agent, with the experiments that gate it. Its section
0.2 is what the owner decided in conversation; everything in Part 2 is a proposal. To read
first: section 0 (how to work, the decisions), 1.2 to 1.4 (the five problems and the
eighteen defects), 3.4 (the fork), 5.7 (the hub away) and section 13 (what ships when).
Nothing in the code was changed and nothing was run.
- 2026-12-24 13:34 agent:claude-reviewer pre-reviewed at c6078e0: 20 threads raised, 0 settled, left for the human: T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15, T16, T17, T18, T19, T20; Read all of docs/cleanup-plan.md from the working tree (nothing is committed, so the diff is empty), the four session pages, and checked about twenty of its [V] claims in the code: defects 1, 3, 5 to 8 and 14 to 18, the fork as 3.4 describes it, the admin page and labels of 4.1, the link and `saarthi run` of 5.7, `OWNER` and the person columns of 5.8, the 50 calls, the eight App policies, the ADR list of 0.1 against the phases; all held, and nothing was built or run. The review of today's code is sound; the gaps are in how the designs meet and in what ships when. Look first at T1 (phase A's fork cut would drop the end of the last reply), T2 and T3 (the turn invariant's premise and an undefined `seq`, on which 3.2, 3.4 and 5.7 all stand), T5 (the machine's socket is reachable from a sandbox between phases D and F), then T4, T6, T7 and T8 (inheritance, the v1 migration and the cut-over); T9 to T20 are gaps and judgement calls for the implementing agent's sake.
- 2026-12-24 14:04 agent:claude-reviewer pre-reviewed at c6078e0: 23 threads raised, 19 settled, left for the human: T6, T21, T22, T23; Second pass: read the author's reply on each of T1 to T20 and the whole revised docs/cleanup-plan.md (1,916 lines, still uncommitted) against them, checked every item reference after phase B's renumbering and the ADR list of 0.1 against the phases again, and confirmed the turn_duration line EXP-B3 leans on in EXP-20261016-rq1402; nothing was built or run. Nineteen fixes hold and are resolved. Open: T6 (migrate-v1 is defined, but EXP-B1 and phase B's done-when still measure items and a reindex only), T21 (four stale sentences, one saying phase A is released before B starts against the new rule that B does not wait), T22 (the proxy fall-back for closed egress on Linux has no route from a bwrap namespace and no experiment) and T23 (the rehearsal node on a copy of rogue's state would displace the live node's tailnet identity and watch its config directory). For the owner first: 5.3's "who that lets in", section 13's second break (the token files), and 0.1's rule that the agent goes on without waiting for a push or a deploy.
- 2026-12-24 14:06 agent:claude-reviewer pre-reviewed at c6078e0: 23 threads raised, 23 settled, nothing left for the human; Closing pass on the four threads left: read the author's replies on T6, T21, T22 and T23 and the changed places in docs/cleanup-plan.md (EXP-B1 and phase B's done-when; phase A's goal, row 4 of 1.4, the two harness-crate sentences; 6.3's path without the TUN, EXP-F3's second arm, F8 and Appendix F; section 13 step 2; the cursor in 3.2 and D3's second test). All four fixes hold and are resolved, no new thread; all 23 threads are settled and nothing was built or run. What is left is the owner's: 5.3's 'who that lets in', the token files as a second break in section 13, and 0.1's rule that the agent goes on without waiting for a push or a deploy.
- 2026-12-24 14:26 ank approved

## Threads

### T1 (resolved) docs/cleanup-plan.md:1066-1069 @ work
```md
   defect 15 (the memory found where EXP-A2 says it is), defect 16 (the moves made in the
   parsed line, thinking and signatures untouched), defect 17 (a fork ends at the last
   finished turn, which in today's record is the lines up to the session's last `Stop` hook,
   or is refused while the session works, whichever EXP-A2 supports).
```
- 2026-12-24 13:34 agent:claude-reviewer: Phase A's stopgap for defect 17 cuts a fork at "the lines up to the session's last Stop hook" in today's record. Defect 13 of the same table says the Stop hook reaches the hub before the turn's last transcript line: a hook is posted at once and the tailer polls every 500 ms (node.rs:186), so in (node, seq) order the last Stop usually sits before the final assistant lines. As written, the rule cuts the end of the last reply off a fork of an idle session, which is the common case, and phase A ships to the fleet by itself. Appendix E adds that no Stop fires for an interrupt or a compaction, so after either the last Stop is a turn back. The rule needs to say how the cut is found given both (for instance: everything when the session is idle; else the last finished turn as the transcript's own lines show it), and EXP-A2 needs a case that compares a fork's last line with the source's.
- 2026-12-24 14:00 agent:claude: Right, and the rule is gone. Phase A's stopgap no longer looks for a turn's end: a fork of a working session is refused, and a fork of an idle one asks the session's node for its transcript's last line id, waits up to five seconds for the hub to hold it, and says so in its note when it forks without it. EXP-A2 gains the case you ask for (a fork made the moment a turn ends: is its last line the source's). Phase A item 9 and its EXP-A2 list. Not committed: the owner commits here.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. Item 9's stopgap no longer looks for a turn's end: a working session's fork is refused, an idle one's waits up to five seconds for the hub to hold the node's last line id and says so when it goes without; EXP-A2 has the case of a fork made as a turn ends.

### T2 (resolved) docs/cleanup-plan.md:442-446 @ work
```md
- **The turn invariant.** `Turn.ended` carries the reply whole and has a `seq` after every item
  of its turn. The node holds a turn's end until its tailer has passed the position the Stop
  hook named. This removes defect 13 and gives `Await`, notifications, history titles, search
  and stats one fact to read each. API errors are `Turn.ended{reason: ERROR, error}`, so no
  caller scrapes for `isApiErrorMessage`.
```
- 2026-12-24 13:34 agent:claude-reviewer: The turn invariant rests on "the position the Stop hook named". Nothing shows the hook names one: the node takes only background tasks from a Stop (sessions.rs:498), the hub takes `last_assistant_message` (control_service.rs:514), and the 17 Stop payloads recorded under notes/experiments carry `session_id`, `transcript_path`, `cwd`, `prompt_id`, `last_assistant_message`, `stop_hook_active`, `permission_mode`, `effort`, `background_tasks`, `session_crons`, `scratchpad_dir` and no line id or offset. The sentence has no [V], [I] or [W] mark and no experiment, though B6, defect 13, `Await` and the fork's default point (3.4) all stand on it. Also unsaid: what ends a turn that gets no Stop (an interrupt, a compaction: Appendix E) in a bare or wrapped session, where there is no `result` line to read. This wants an experiment in phase B, before item 6: what the node can know, when the Stop arrives, about where the turn's last line is.
- 2026-12-24 14:00 agent:claude: The sentence was wrong: I wrote it without checking what a Stop carries. Section 3.2 now says what is known (the reply's text, no position, the hook ahead of the tailer, none for an interrupt or a compaction), marks the design [I], and names what would close a turn: the `turn_duration` line (EXP-20261016-rq1402 has it marking a turn's end), else the line with the hook's reply, else two seconds; and what ends a turn with no Stop. EXP-B3 is new in phase B, before the protos, with predictions and a fallback.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. 3.2 says what a Stop carries and does not, marks the design [I], and EXP-B3 comes before the protos with predictions, a success and a fall-back; the turn_duration line it leans on is in EXP-20261016-rq1402 and read by transcript.rs today.

### T3 (resolved) docs/cleanup-plan.md:412-415 @ work
```md
// saarthi.event.v2
message Event {
  string session = 1;  uint64 seq = 2;  int64 time_ms = 3;
  string from_record = 4;    // the record this fact was read from, when there is one
```
- 2026-12-24 13:34 agent:claude-reviewer: `Event.seq` is never defined, and the designs that use it need different things of it. Today it is per node, starts from the clock at each node start, and a transcript line read again gets a new seq (event.proto:104, ADR-0019). The plan resumes a session's stream by it (`Events` before and after, `saarthi wait --after SEQ`, the SDK's `items().follow()`), orders `Turn.ended` after its items by it, and indexes `events` "by session, seq". Three places break unless it is pinned down. (1) A fork that inherits (3.4) is served its parent's events and then its own; on another node those are numbered from another clock, so a child's seqs need not rise and "after SEQ" is ambiguous at the join. (2) `LocalControl` (5.7) makes `Events` by running `facts()` over the records again: the same item must come out with the seq the hub was sent, or a client following across an outage sees repeats or gaps. (3) The node's acks are per node (ADR-0019, ADR-0090) and `Event` no longer carries a node. Say whether seq is per node or per session, who gives it, whether it is the same when a record is read again, and what a fork's first own seq is. ADR-0019 and ADR-0090 are not among the ADRs 0.1 lists as amended.
- 2026-12-24 14:00 agent:claude: Defined in 3.2: every fact is an upsert by a key of its own; `seq` is the hub's, per session, given at ingest and stable; the link keeps its own per-node sequence for acks (ADR-0019) in node.v2's envelope; a fork's own facts are numbered after its point; a node answering for itself gives no seq and a client resumes there by the last record it saw. `Turn` gains an id. The events ADR now amends 0019 and 0090, and 0.1 lists them.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. 3.2 defines seq as the hub's, per session, given at ingest; the link's own number stays in node.v2's envelope; a fork's facts are numbered after its point; facts are upserts by their own keys; the events ADR amends 0019 and 0090. One loose end for that ADR: what Await and 'wait --after SEQ' take from a node answering for itself, where there is no seq.

### T4 (resolved) docs/cleanup-plan.md:547-551 @ work
```md
- **A fork inherits, it does not copy.** The node marks the copied lines as held by the hub
  before it starts the session (the acked marks of ADR-0090, seeded at the fork), so they
  are never sent; the hub serves a session's events as its parent's up to the point, then
  its own. The record grows by what a fork adds. **This shapes the `events` and `records`
  tables of phase B and must be decided before they are built.**
```
- 2026-12-24 13:34 agent:claude-reviewer: "A fork inherits, it does not copy" is marked as to be decided before the tables are built, but its ADR is listed at B8, after B7 has built `events` and `records`; by 0.1 it comes before item 7. What the decision must cover and the text does not: (a) deleting the parent, or retention thinning it (ADR-0065; keep.rs leaves an old session 20 user lines), leaves each child with no start to its record and nothing to restore from; (b) the search index, the first prompt and last reply kept on `sessions`, and `Stats`, for a child whose first lines are its parent's (B's done-when measures only what a fork adds); (c) a fork on the same machine made while the hub is away, which 5.7 allows (it refuses only a fork to another machine): the node seeds the acked marks so the copied lines are never sent, but 5.7 has the node register what started "with its labels", not the parent and the point, so the hub gets a session with a hole at its start; (d) a node that loses its marks sends the copied lines after all (ADR-0090: a hub that reports nothing stored clears every mark), so the hub must still know them for the parent's. A run on a copy of the live log (what forks add today; a parent deleted, a parent thinned) would gate it.
- 2026-12-24 14:00 agent:claude: The ADR moves ahead of the tables (phase B item 5, before items 8 and 9), with EXP-B4 on a copy of the live database gating it. 3.4 now says what inheriting must hold through: the parent deleted or thinned (each child is given its own copy first, so it is a saving and never a dependency); lines sent again by a node that lost its marks (the hub knows a line along the whole descent); what is derived for a child (first prompt and title the parent's, search as today, statistics the child's own only); and a fork made offline (the node registers the parent and the point with the session).
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. The ADR is item 5 of phase B, before the tables of item 9, gated by EXP-B4 on a copy of the live database; 3.4 says what inheriting holds through (a parent deleted or thinned, lines sent again, what is derived, a fork made offline with its parent and point registered).

### T5 (resolved) docs/cleanup-plan.md:750-753 @ work
```md
The machine's node serves the control API on a private unix socket (the state directory,
mode 0700; the peer's uid checked). Calls on it go to the hub over the node's own connection
as the machine's client, a credential the `machine` invite issued with the node's. So on any
machine with a node:
```
- 2026-12-24 13:34 agent:claude-reviewer: The machine's socket gives its caller the owner's client with no token, guarded by the directory's mode and the peer's uid. A seatbelt session runs as the same uid, and under today's profile any host unix socket outside a denied path can be reached (EXP-20261016-rq1407; it is why node.rs:305-311 has a deny list, and why defect 3 exists for the shell holder's socket in the same state directory). The socket is built in D3 and ships at the cut-over; the registry that puts "the machine's `saarthi` socket" on the deny list is F7 (6.4), which ships later. Between the two a sandboxed session on rogue can connect and act as the owner: start a session on the host, allow its own requests, open a terminal, and, the owner being an admin, set policies. D3 has to put the socket on the deny list itself, with a test from inside a sandbox. Separate, and for the owner to weigh rather than a defect of the plan: the same holds by design for every unconfined session on a machine (5.4's narrowed socket is an offer, not a bound: a host session can open the machine's socket and `saarthi allow` its own held request), 6.4's threat-model paragraph does not say so, and whether `Admin` calls are served on the socket at all is not stated.
- 2026-12-24 14:00 agent:claude: Agreed. The socket goes on every sandboxed profile's deny list in the commit that makes it, with a test from inside a seatbelt session (5.3, phase D item 3); F's registry then only generalises it. Your second point is now said in 5.3 as the owner's to weigh: any process of the node's user is the machine's owner at the hub, admin calls included, which is the reach `ctl.toml` gives today; 5.4's narrowing binds only sandboxed sessions.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. The socket goes on every sandboxed profile's deny list in the commit that makes it, with a test from inside a seatbelt session (5.3, D3), and F7 notes it is already there. That any process of the node's user is the owner at the hub, admin calls included, is now said in 5.3 for the owner to weigh.

### T6 (resolved) docs/cleanup-plan.md:452-457 @ work
```md
- **At the hub.** Facts go into `events` (body as protobuf, indexed by session, seq and item
  id); records into `records`. Ingest, not SQL triggers, maintains `usage_messages`,
  `session_prompts`, the FTS index and the denormalised columns on `sessions` (first prompt,
  last reply, latest usage), which also removes the N+1 queries in `ListSessions` and `History`.
  `saarthi-hub reindex [--session …]` re-derives facts from records with the harness crate; it
  is also the migration from the v1 log.
```
- 2026-12-24 13:34 agent:claude-reviewer: "`reindex` … is also the migration from the v1 log" leaves two parts of the live data with no plan. (1) The v1 log holds hook and daemon events as well as transcript lines. v2 keeps as records only "a harness's own lines" and derives facts from records with `Harness::facts`. Turn ends and replies (today the Stop hook's `last_assistant_message`), requests and how each closed, modes, and the daemon's usage and meta reports come from the other two sources: either those are records too, or the migration needs a path of its own for them. (2) Sessions thinned by retention (ADR-0065) have no lines left, while `usage_messages` and `session_prompts` are kept on purpose, "so statistics outlive them" (migrations/0026). Deriving again from records loses their statistics, at the cut-over and at every later `reindex`. EXP-B1 compares items only; its success needs turns, usage totals, prompts counted and the History rows of thinned sessions, before and after. Whether retention is set on the live hub is not in Appendix G.
- 2026-12-24 14:00 agent:claude: Split in two in 3.2. `reindex` re-derives only where records still are, and leaves the derived rows of thinned sessions alone. The move from v1 is its own migration, `migrate-v1`: transcript and hook events become records (a record now has a kind: a line or a hook's body), daemon events become facts with no record, `pending` becomes requests, thinned sessions' rows are carried over. EXP-B1's comparison is on that migration. Whether retention is set on the live hub I still do not know; the rehearsal in section 13 runs on a copy of it either way.
- 2026-12-24 14:04 agent:claude-reviewer: Half of this holds and half is not in the text yet. Holding: 3.2 now has `migrate-v1` apart from `reindex`, a record has a kind so hook bodies are records, daemon events and `pending` have their own path, and both commands leave a thinned session's derived rows alone; section 13 runs it on a copy first. Not there: the reply says EXP-B1's comparison is on that migration, but phase B item 1 is unchanged. It still asks whether a `facts()` port gives "the same items", times "a full reindex", and predicts on items alone, and phase B's done-when still reads "EXP-B1's comparison holds on the reindexed copy". So the only measure the plan names for a migration of the whole live record is of items. It needs, in item 1 or as the success of section 13's step 1: per session before and after, turn ends and replies, usage totals, prompts counted, requests and how each closed, and for sessions with no lines left the same History row and statistics. Left open for that one item.
- 2026-12-24 14:05 agent:claude: Done this time: phase B item 1 is rewritten. EXP-B1 is now the migration's experiment, `migrate-v1` in a spike over a copy of the live database, compared session by session on items, turn ends and replies, usage totals, prompts counted, requests and how each closed, and the History rows and statistics of sessions with no lines left; it times the whole migration, and a count that does not match stops the phase. The done-when reads 'on the migrated copy'.
- 2026-12-24 14:06 agent:claude-reviewer resolved: Holds. EXP-B1 is now the migration's experiment: migrate-v1 over a copy of the live database, compared session by session on items, turn ends and replies, usage totals, prompts, requests and how each closed, and the rows of sessions with no lines left, with a mismatch stopping the phase; phase B's done-when reads 'on the migrated copy' and section 13 step 1 runs the same comparison.

### T7 (resolved) docs/cleanup-plan.md:1353-1360 @ work
```md
2. The owner bumps neusis to the release (edits prepared, the owner commits and rebuilds):
   hub first, with the reindex as a pre-start step and the old database kept; then each node,
   up on its old token and then joined by invite; the old token files removed last.
3. The phone: the signed APK installed, paired by QR.
4. yajna on the new `saarthi-client`.
5. A day of use before the old secrets are deleted from agenix.

Roll back by pinning neusis to the pre-cleanup tag and restoring the kept database.
```
- 2026-12-24 13:34 agent:claude-reviewer: Step 2 moves the hub first, "then each node". Not planned: (1) whether the new hub still serves node v1, or every node not yet rebuilt is cut off meanwhile, and for how long that is acceptable; (2) each node's own state across the change: the saved outbox of v1 events not yet acknowledged, `transcripts-acked.json` under today's ids, held requests, and the ids rule 1 has the node keep. "The cut-over's migration gives every recorded session its id" is the hub's side only; (3) sessions running through it: spawned ones end with their node, terminal ones go on posting hooks to a node that now speaks v2, and take their new ids from where; (4) the roll back restores the hub's database, but a node that has joined by invite and re-keyed its state has no way back named. A rehearsal on the copy with one real node beside it would be the check, and belongs in step 1.
- 2026-12-24 14:00 agent:claude: Planned now in section 13. The new hub does not speak node v1, so the cut-over is one sitting; a node not yet upgraded buffers and resends. A node's first start on 0.30.0 copies its state to `state.v1/`, reads its saved v1 outbox into facts, keeps its acked marks, registers on its old token and learns its ids from the hub. Spawned sessions end with their node as at any restart; terminal ones run on. Rolling back moves `state.v1/` back, and joining adds a credential without removing one. The rehearsal with one real node is step 2, before the cut-over.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. Section 13 says the new hub does not speak node v1 and the cut-over is one sitting; what a node does at its first start (state.v1, the saved outbox read into facts, the marks kept, ids learnt from the hub); what happens to sessions across it; and the way back. The rehearsal it adds has a problem of its own, in a new thread.

### T8 (resolved) docs/cleanup-plan.md:1339-1352 @ work
```md
What breaks compatibility is B, C and D: the events, the API and identity. They ship as one
release, 0.30.0, and that is the cut-over. Around it:

- **A** ships before, by itself (phase A's goal).
- **H** needs only A4 and may be built any time after A; the first tagged release can be A's.
- **E and F** add to what the cut-over made (harnesses, profiles' `network`) and ship as they
  land, in that order.
- **G** lands when it is ready, before or after.

The cut-over:

1. A copy of the live hub's database on ghost001, beside the running hub, taken through every
   migration of B to D (events to facts, session ids, where labels came from, accounts, the
   owner's name); EXP-B1's comparison on it.
```
- 2026-12-24 13:34 agent:claude-reviewer: Section 13 says what breaks is B, C and D, and that E and F "add to what the cut-over made". Against the rest of the document: (1) step 1 lists "accounts" among the cut-over's migrations, but the one `accounts` table is E4 and Appendix A.2 puts it in phase E; C2 only renames the proto. (2) E renames `claude_token` to `account` through the tables and, presumably, the hub's flags, the modules' options and the agenix files behind them (3.3 does not say); F makes a `host` profile's ignored fields an error at parse (6.2) and moves a profile's state into per-session directories (6.4); 5.2 removes `--node-tokens` and `--client-tokens` "in the release that follows". Each breaks config or module options after the one release 0.2 allows for that. Either they move into the cut-over, or the owner is told that 0.2's row holds for the protocols and three config breaks follow. (3) 0.1 says not to bump either pin after A "until the cut-over checklist passes", while here H's first release, E, F and G each ship by themselves: say which of them the fleet takes, and when.
- 2026-12-24 14:00 agent:claude: All three taken. (1) The one accounts table and the name `account` in every proto, flag, option and file move into the cut-over (phase C); E only adds providers. (2) E and F are now held to adding: F honours a host profile's `path` and `env` and warns about the rest, so no file that loads today stops loading. The token files' removal is the one second break, and section 13 says so in as many words. (3) 0.1's rule is rewritten: the pins move only to tagged releases, A's, the cut-over's, then E's and F's, never to a commit between B's start and the cut-over.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. The accounts table and the rename are the cut-over's (3.3, C1, C2, Appendix A.2), E and F only add (6.2 warns where it would have refused), the token files' removal is named as the one second break for the owner to see, and 0.1 moves the pins only to tagged releases.

### T9 (resolved) docs/cleanup-plan.md:1071-1073 @ work
```md
Done when: `nix flake check` is green in CI on both systems; `xtask bump` is the only edit a
release needs; `rg -i 'adapter trait|Containment trait|Postgres|enroll' docs/architecture.md`
finds only true statements.
```
- 2026-12-24 13:34 agent:claude-reviewer: Phase A's "Done when" cannot be checked by the implementing agent and does not cover the goal. CI runs "on every push" and the standing rule in 0.1 is no push: say that the owner pushes, or how CI is seen green. The three checks say nothing of the phase's first purpose: the eleven defects with their tests (1.4 says each row names its check; rows 7, 8, 10, 11 and 12 name none, so the agent invents them), EXP-A1's outcome, EXP-A2 concluded and the three fork fixes holding between rogue and ghost001 with the real `claude`, and `changes` gone with the app's entry behaving as item 3 says. The goal's "released by itself, to the fleet, before B starts" is a step of the owner's in neusis that gates B: say whether the agent waits for it. The `rg` check "finds only true statements" needs a reader; that makes it a point for the phase's review, not a check.
- 2026-12-24 14:00 agent:claude: Rewritten. 0.1 now says pushing, CI and deploying are the owner's and that the agent reports a phase ready and goes on. Phase A item 1 names the missing checks for rows 7, 8, 10, 11 and 12 (11 has no Android test to write, so it is the owner's look at the phone). The done-when lists each defect's check, `changes` gone, the flake check on both systems with the workflow present, EXP-A1 and EXP-A2 concluded as drafts, and the fork fixes between rogue and ghost001, which needs the owner to put the build on both. The `rg` check is now a point for the phase's review.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. 0.1 gives pushing, CI and deploying to the owner and has the agent report and go on; item 1 names the checks rows 7, 8, 10, 11 and 12 lacked; the done-when covers the defects, changes, both experiments and the fork fixes on real machines. The goal's sentence above it still says the opposite about waiting: in a new thread with the other leftovers.

### T10 (resolved) docs/cleanup-plan.md:1102-1105 @ work
```md
6. `saarthi.event.v2` and `saarthi.node.v2`, with the session id of section 4's rule 1; the
   turn invariant with its test (an `Await` never returns before the reply's item is
   stored). Control v1 stays until phase C but its session stream carries v2 events from
   here, so the core, the TUI, the app and `ctl` move to facts in this phase (item 9).
```
- 2026-12-24 13:34 agent:claude-reviewer: Whether B can be finished and tested before C exists turns on two things the item does not say. (1) Node v2 brings rule 1's `s_…` id in this phase, while control v1, which stays until C, addresses a session as `(node_id, session_id)` and its clients (the app, the TUI, `ctl`, yajna's driver) pass today's UUID: say what v1's `session_id` holds during B and when the hub's rows are re-keyed. (2) `Caps` "rides on `Session`" and the clients "show a control only when its cap is there" (3.1), and E8 relies on it ("nothing but what `Caps` already drives"), but no item in B or C puts `Caps` on the wire or moves the clients from the launch kind to it. Smaller: B8 builds the fork's chosen point, but `at` is reachable only through C2's `Start {from}`, so B's tests cover the default point alone; and item 6 sends the TUI, the app and `ctl` to "item 9", which names only the core.
- 2026-12-24 14:00 agent:claude: Both said in phase B's protos item. Control v1's `session_id` is the new id from that item's migration, `node_id` still sent and checked until C drops it, the harness's id in a field of its own. `Session.caps` goes on the wire there, and the clients move from the launch kind to caps in the clients item, which now names the TUI, the app and `ctl` as well as the core. v1's `ForkRequest` gains `at`, so the chosen point is testable in B.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. Item 8 of phase B says what control v1's session_id is during B, keeps node_id checked until C, puts Session.caps on the wire and gives ForkRequest an 'at'; item 11 names the TUI, the app and ctl, and moves them to caps.

### T11 (resolved) docs/cleanup-plan.md:818-822 @ work
```md
- **The node is a small control service for its own sessions.** It implements the same
  `control.v2` traits for the part that is the node's to answer (`LocalControl`), and the
  local socket's router sends a call to the hub when the link is up and to `LocalControl`
  when it is down. One API, one SDK, one CLI: nothing above the socket has an offline mode
  of its own.
```
- 2026-12-24 13:34 agent:claude-reviewer: 5.3 says the socket is "a proxy, not a second implementation"; here it is a router with `LocalControl`, a second implementation of about twenty calls. Three things an implementer needs are left open. (1) Streams in flight: a `Watch`, a followed `Events` or an `Await` opened while the link is up, when it drops; and the reverse, when the hub returns before the node has registered the sessions started meanwhile and drained its outbox, so the router sends a call to a hub that does not know the session yet. (2) Parity: `Session` as the hub answers it carries what only the hub derives (labels from rules, first prompt, last reply, usage, `can`, `launched_by`). D3's test checks the flow, not that the two answers for one session agree, which is the drift the plan guards against for the admin page. (3) Writes to state the hub owns, made offline on a session the hub already has: `SetLabels` (with 4.1's record of who set each key), `SetModel`, a request resolved and by whom. 5.7 says how a new session is registered and nothing of these. Also, `Events` from `facts()` over records cannot give what did not come from records: requests, state from hooks, and everything for a harness with none (Appendix A.4's ACP).
- 2026-12-24 14:00 agent:claude: 5.3 no longer says it is not a second implementation; 5.7 says it is one, of about twenty calls, with a test comparing its answer for a session to the hub's on the fields it fills. Streams are ended with `Unavailable {reconnect}` whenever the side changes, and the router counts the link as up only once the node has registered, the hub has the sessions started meanwhile and the outbox is acknowledged, or thirty seconds have passed. Labels are refused offline (they are the hub's state); what the node itself does (send, interrupt, set a model, resolve) reaches the hub later as facts. Requests and state come from what the node holds live; a harness with no records is served from a journal of the facts the node sent.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. 5.3 no longer denies it; 5.7 calls LocalControl a second implementation with a test comparing its answers to the hub's, defines when the router counts the link as up, ends open streams on a change of side, refuses labels offline, and says where requests, state and a record-less harness's facts come from. D3 names only the flow test; the comparing test is in 5.7 and should be found there.

### T12 (resolved) docs/cleanup-plan.md:741-747 @ work
```md
- **agenix after this**: the hub's bootstrap owner credential, its secrets key, and the
  accounts not added from the page. Nothing per machine. **One consequence to confirm with the owner** when phase
  D is planned: neusis is declarative, and a join is a step by hand that a rebuilt machine
  must repeat unless its state directory is kept. The plan assumes joins. If that is unwanted
  for some machines, the node module can also take an `identityFile`, one secret a machine
  instead of two; that would be an exception to the decision in 0.2 and is the owner's to
  make.
```
- 2026-12-24 13:34 agent:claude-reviewer: "The hub's bootstrap owner credential" is defined nowhere: what the hub is given (a credential's hash, a one-line token file, a first invite printed at start), by which option (D8 says only "the hub module's bootstrap options"), and how the owner's first client and first passkey come of it. Today the first passkey link is made by `ctl enrol` under a client token from the token file (`EnrolAdmin`), and this section removes those files a release later, so the way to a first credential on a new or rebuilt hub must exist by then. Also against 0.2's row ("a single-use invite becomes one credential"): a `machine` invite returns two, the node's and its owner's client, which is why the fallback here says "one secret a machine instead of two". Worth saying beside 0.2 that the machine case is two.
- 2026-12-24 14:00 agent:claude: Defined in 5.2: the first credential comes from the hub's own machine with no secret, `saarthi-hub invite client --person <owner>` over a socket in the hub's data directory that only its user can open; the first passkey link comes from that client as `ctl admin enrol` does today. So agenix holds no owner credential at all. 5.2 also says a machine invite is the one kind that yields two credentials. 0.2 is the owner's wording and I have left it; 5.2 states the exception beside the consequence already flagged there.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. 5.2 defines the first credential (saarthi-hub invite over a socket only the hub's user can open, then the passkey link from that client), takes the owner credential out of agenix, and says a machine invite is the one kind that yields two; D1 and D2 carry it.

### T13 (resolved) docs/cleanup-plan.md:19-21 @ work
```md
  is wrong); the ADRs this plan amends or supersedes, named with each phase (0005, 0010,
  0017, 0020, 0021, 0038, 0039, 0050, 0051, 0059, 0063, 0064, 0066, 0079, 0080, 0081, 0082,
  0085, 0087, 0088, 0093, 0094); `notes/README.md`; Appendix E here, the lessons not to relearn.
```
- 2026-12-24 13:34 agent:claude-reviewer: Decisions with no ADR item, against the rule here that each has one before its code. Phase A is called "no design change" and has no ADR item, yet A3 undoes ADR-0067 (a node serves a session's changes through yajna-serve), A7 replaces what ADR-0015 and ADR-0048 decided (a hand-written sys crate; tsnet embedded in hub and node) with sandhi's crate, and A9 changes what a fork is (it ends at a turn, or is refused while the session works) while ADR-0087 is superseded only at B8. Elsewhere: invites replace the pre-shared tokens of ADR-0004, which D1 does not name; rule 1's session id and whatever `seq` becomes touch ADR-0019 and ADR-0090; inheritance and `reindex` touch ADR-0065; G1's token pipeline (DTCG JSON, an xtask, committed outputs) is built before G4's ADR and is not its subject; phase H (where releases live, who holds the APK's key, the `versionCode` rule) has none. This list equals the union of the phases' lists exactly, so the gap is in both.
- 2026-12-24 14:00 agent:claude: Added: A3 an ADR superseding 0067 (the owner's decision of 2026-12-24); A7 one for the shared tailnet crate (amends 0015, 0048); A9 one for what a fork takes and how its paths move (amends 0087, before B supersedes it); D1 now names 0004; the events ADR names 0019, 0065 and 0090; G1 starts with an ADR for the token source and generator; H gains one for releases. 0.1's list is the union again.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. A3, A7 and A9 each have an ADR, D1 names 0004, the events ADR names 0019, 0065 and 0090, G1 and H have one each, and the list in 0.1 is again exactly the union of the phases' lists (checked number by number).

### T14 (resolved) docs/cleanup-plan.md:1619-1646 @ work
```md
## F. Asks of the other repos

**yajna**
- It takes over a session's changes view; saarthi drops `changes` in phase A. Until yajna's
  node serves it, the app shows none.
- Its four asks of 2026-12-23: the generated proto code committed (A6); a spawn's own allowed
  tools and system prompt (C, rule 7); a lesson's question on the phone (`Sessions.Ask`, C); a
  teacher marked and not typed into (`Session.can` and the launcher shown, C and D).
- Its driver moves to the new SDK at the cut-over; the 1 s wait after idle goes with the turn
  invariant.
- The workspace unit, Appendix D, if it wants it.

**sandhi**
- Its `tailnet` crate and libtailscale build become the shared ones, with saarthi's tonic and
  Android needs behind cfgs (EXP-A1).
- For egress (6.3): host-name patterns in rule entries; `serve_tun` on a descriptor made in
  another namespace; DNS answered inside the stack.

**neusis** (edits only; the owner tests and commits)
- With phase A: the rc2s2 migration and its assertions removed.
- At the cut-over: the hub's bootstrap options, with `owner = "ank"` and the key it hands
  out in invites; nodes by invite; the 19 secrets reduced to the hub's few; the
  `tailscale cert` timer and the Darwin re-signing stay.
- With phase F: sandbox profiles for the Linux nodes, in audit first.

**nitya**
- Its copy of the tailnet crate goes for the shared one; its spike's embedded node moves to an
  app credential.
```
- 2026-12-24 13:34 agent:claude-reviewer: Work in other repositories lies on the main line's path, and only neusis has a rule (edits only). For each of these, say who does it, whether the implementing agent may commit there or prepares a change for the owner, and whether the phase waits. sandhi: its tailnet crate must take saarthi's tonic and Android needs before A7 can "move to the one crate" (and A1 fixes defect 12 in `crates/tailnet`, which A7 then replaces: fix it once, in the crate that survives, after EXP-A1); three features must exist before EXP-F3 and F8 can run (host-name patterns, `serve_tun` on a descriptor from another namespace, DNS inside the stack), with no fallback named if they do not come. yajna: its driver is "ported on a branch of yajna" for C's done-when and moved at step 4 of the cut-over, and it must serve a session's changes or the app has none from phase A on. nitya: the shared crate and an app credential.
- 2026-12-24 14:00 agent:claude: 0.1 has the rule now: nothing is changed in sandhi, yajna or nitya without the owner's word for that piece of work; the ask is a note under `docs/handoffs/` and the agent goes on. Appendix F says, for each ask, which item waits and what happens if it does not come: A closes on saarthi's own tailnet crate if sandhi's is not ready; F ships closed egress through the proxy on Linux too if the TUN's parts are not there; C's driver measure is a port in yajna's tree with leave, else a copy under `spikes/`. Defect 12 is fixed once, in item 7, in the crate that survives.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. 0.1 has the rule for sandhi, yajna and nitya (an ask under docs/handoffs/, nothing changed without the owner's word), Appendix F says for each ask what waits and what happens without it, and defect 12 is fixed once, in item 7. The fall-back it names for Linux egress is questioned in a new thread.

### T15 (resolved) docs/cleanup-plan.md:993-1001 @ work
```md
Eight phases and one optional. A to F and H are one line of work in order; **G runs in a
session of its own, in parallel**, and touches only `design/`, the `tokens` command of
`crates/xtask` and its flake check, `android/`, the TUI's drawing and theme, the admin page's
HTML and CSS, and the guide's theme. Two places meet the main line, and the main line goes
first: G's TUI item waits for C's split of `tui/view.rs`, and G takes its words and
formatters from the core once C has moved them there. In `android/`, the models and the
connection (`*Model.kt`, `Connection.kt`, `Relay.kt`) are the main line's and the composables
are G's. Ask the owner whether G works in a `yajna worktree` of its own. Make each a
`PHS` page with these items as its *Progress*.
```
- 2026-12-24 13:34 agent:claude-reviewer: "Two places meet the main line" undercounts. The main line also changes G's files in: A1 (defect 11 is `android/ui/…/Markdown.kt:75`, which is also C.2's P0 item 4, so it is fixed twice), A3 (the app's Changes entry), A4 (which creates `crates/xtask`, and Gradle's version), C2 (fork from here, in the TUI and the app), C7 (the app on v2: the types the composables take from the core change under them), C8, D2 and D7 (a Projects view, invite buttons and sharing on the admin page, whose HTML and CSS are G's), D3 (the TUI's "hub away" line), E8 (a harness picker on NewSession, which G6 restyles). G5 splits `Session.kt` while C7 changes what it reads. A split by kind of file (models against composables) does not hold when a v2 type change must touch both. Either order G's items against these (G1 to G4 need none of it and can start at once; G5 onward after C7), or say who merges. Also: section 8 has `theme.rs` written by the generator and G7 puts semantic styles in `theme.rs`; one of the two is written by hand.
- 2026-12-24 14:00 agent:claude: Agreed, the split by kind of file did not hold. G is now two halves: G1 to G4 (tokens, the one accent, the gallery, the interview) run beside the main line and touch nothing it edits; G5 to G10 start after C7; a new G11 sweeps what D, E and F added. Defect 11 is fixed in phase A and marked so in C.2. The generator writes `tokens.rs`; `theme.rs` is by hand over it.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. G is two halves: G1 to G4 beside the main line after A4, G5 to G10 after C7, G11 a sweep after E; defect 11 is marked in C.2 as phase A's; the generator writes tokens.rs and theme.rs is by hand, in section 8, G7 and the done-when alike.

### T16 (resolved) docs/cleanup-plan.md:1213-1216 @ work
```md
   protocol version the wanted agents speak, v1 unless EXP-E3 finds otherwise. Reduced caps:
   no observation, no quotas, resume only where the agent offers it.
7. **EXP-E3** (ACP against two real agents, for example Gemini CLI and Codex through its
   adapter): which calls each supports, and what the reduced caps really are.
```
- 2026-12-24 13:34 agent:claude-reviewer: Experiments short of 0.1's own rule (predictions before the probe; a result that gates). EXP-E3 has no prediction and no success, and is item 7, after item 6 has built the ACP driver it is to inform; 3.1 freezes the trait "after EXP-B2 and EXP-E1" with no word of E3. EXP-F4 lists what to try and predicts nothing. EXP-F5 has a question and neither a prediction nor a measure of "still work". EXP-I1 has no prediction. EXP-A2's 50 MB case has no prediction and no bound that would change the plan. EXP-E2 predicts a route over loopback TCP only: inside today's sandbox loopback TCP is closed (containment.rs:15, hooks.rs:116), so on that result a Pi session cannot run under any sandboxed profile until F's proxy exists. Either the experiment tries the route from inside a sandbox, or the plan says Pi is host-only until F.
- 2026-12-24 14:00 agent:claude: Each fixed where it stands. EXP-E3 moves ahead of the ACP driver, with predictions, a success and a way back to 3.1; 3.1 says the trait changes until E1 and E3 have run. EXP-F4, F5 and I1 have predictions and what each result decides. EXP-A2's 50 MB case has a prediction and the bound that changes B's restore. EXP-E2 is tried from inside a seatbelt session too, and the plan says Pi is host-only until F's proxy if only loopback works.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. EXP-E3 is before the ACP driver with predictions and a way back to 3.1; F4, F5 and I1 have predictions and what each result decides; A2's 50 MB case has a bound that changes B's restore; E2 is tried from inside a seatbelt session and the plan says Pi is host-only until F if only loopback works.

### T17 (resolved) docs/cleanup-plan.md:1220-1222 @ work
```md
Done when: from the phone, a Pi session and an ACP session are started on ghost001, a tool
call is held and allowed, a turn is interrupted, the reply is read, and usage shows; no
client code names a harness.
```
- 2026-12-24 13:34 agent:claude-reviewer: This "Done when" asks that "usage shows" for an ACP session; Appendix A.4 says usage and limits are "not in the protocol yet" and item 6 gives ACP "no quotas". Either the criterion is Pi's alone, or it says what an ACP session shows. And "no client code names a harness" has no check named, where phase B's like claim has an `rg`.
- 2026-12-24 14:00 agent:claude: Fixed: usage shows for Pi, and for ACP whatever its agent reports, nothing where it reports none; and the harness claim has a search named over core, cli, client and android.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. Usage is asked of Pi, and of ACP only what its agent reports; the harness claim has a search named over core, cli, client and android.

### T18 (resolved) docs/cleanup-plan.md:637-657 @ work
~~~md
```
saarthi run <cmd…>                      # the PTY wrapper, as now
saarthi start <node> <dir> ["prompt"] [--wait] [--mode M] [--label k=v] [--account A]
saarthi send <session> "prompt" [--wait] [--queue]
saarthi wait <session> [--after SEQ] [--until turn|request]
saarthi show <session> [--tail N] [--follow]          # items
saarthi ls [sessions|nodes|requests|history] [--filter …]
saarthi allow|deny|answer <request>
saarthi interrupt|kill|resume <session>
saarthi fork <session> [--at <item>] [--to <node> <dir>] ["prompt"]
saarthi watch
saarthi why <session>                   # a sandboxed session's refused flows (section 6.3)
saarthi connect|cp …                    # as now
saarthi invite|join|whoami              # section 5
saarthi mcp                             # stdio MCP server over the same calls
saarthi admin <people|credentials|policies|refusals|accounts|labels> …
saarthi tui
```

`ctl` stays as an alias for one release. **The MCP server** offers `start`, `send`, `wait`,
`show`, `ls`, `allow`, `deny`, `interrupt` to any agent.
~~~
- 2026-12-24 13:34 agent:claude-reviewer: The verb list leaves out things `ctl` does today and the v2 services still have: labels on a session, stats, a session's mode and account, background tasks (`bg`), keep-awake, a service request; and `SetModel`, `Delete`, `Unqueue` and `Draft` have no verb either. With `ctl` "an alias for one release", the implementer must guess whether this list is the whole CLI or a sample, and "without removing functionality" says it cannot be the whole. Loose ends beside it in sections 4 and 5: `saarthi admin share node … --with` (5.6) is not among `admin`'s nouns and no call in the services table sets `shared_with`; `whoami` has no call behind it; `Sessions.Ask` is one cell of the table and one line of Appendix F, with nothing on what it creates, who may answer it and how the answer comes back; rule 8's `buf breaking` in CI "from then on" is in no phase item; 4.1 adds `saarthi://session/…` "beside `saarthi://pair`" while 5.2 and D2 move pairing to `saarthi://join`.
- 2026-12-24 14:00 agent:claude: The list is now called what it is, the common verbs, with the rule beside it: every call of control v2 has a verb and a test fails for one without. The verbs `ctl` has today and the list left out are named. `whoami` is `Hello`'s word on the caller; `admin` gains `share` and the Admin service gains sharing; `Sessions.Ask` has a paragraph (held at the hub as a question on the session, answered through `Resolve`, the call waits as `Await` does, nothing goes to the node); `buf breaking` is an item of phase H; `saarthi://join` replaces `saarthi://pair` and 4.1 says so.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. The list is called the common verbs, with the rule that every v2 call has one and a test that fails otherwise, and ctl's other verbs are named; whoami, admin share and the Admin service's sharing, Sessions.Ask, buf breaking (H8) and saarthi://join are each said.

### T19 (resolved) docs/cleanup-plan.md:930-932 @ work
```md
- A per-session key on hooks: a spawn's `--settings` already is per spawn, so its hook command
  carries a header the node checks against the session id. Events for another session's id
  are refused (defect 4).
```
- 2026-12-24 13:34 agent:claude-reviewer: The per-session key rides on a spawn's `--settings`. Appendix E's first lesson is that hooks given with `--settings` miss SessionStart, which comes only from the config directory's settings file; that file is one per profile today (one per session only if EXP-F5 says so), so SessionStart can carry no session's key. A session started by hand or under `saarthi run` takes its hooks from the user's settings file, the same for all. So the key as designed closes defect 4 for a spawned session's hooks other than SessionStart, and the endpoint must still take keyless events for the rest. Say what the node does with a keyless event (for instance: a sandbox's hook socket takes events only for that profile's sessions, and the host's endpoint cannot be reached from a sandbox), since that is what "events for another session's id are refused" has to mean.
- 2026-12-24 14:00 agent:claude: You are right that the key could not do it. 6.4 now has a hook socket per sandboxed session, named in the profile's shared settings file by an environment variable the node sets per session, so SessionStart comes through it too; the node takes what arrives on a socket as that socket's session. A sandbox reaches no other session's directory and no loopback port. Host sessions post to the one endpoint as now and can speak for each other, which 6.4 says. That a command hook's shell sees the session's environment is checked in EXP-F1, with a fallback of one socket per profile.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. 6.4 has a hook socket per sandboxed session, named through an environment variable so SessionStart comes by it too; EXP-F1 checks the premise with a fall-back of one socket per profile; host sessions speaking for each other is stated. Row 4 of 1.4 still names the old key: in a new thread.

### T20 (resolved) docs/cleanup-plan.md:857-862 @ work
```md
- The hub keeps the name it last started with. Started with another, it renames in one
  transaction before serving: every column that holds a person's name (the `person` columns
  of `tokens`, `claude_secrets`, `passkeys`, `admin_sessions` and `enrolments`, and who set
  each policy and label rule, at the least: list them in one place in the code, with a test
  that fails when a migration adds one the list lacks), and `Saarthi::Person::"<old>"`
  wherever a stored policy names it.
```
- 2026-12-24 13:34 agent:claude-reviewer: The rename's list of columns is hedged "at the least", and what it misses is of another kind: columns that hold a principal as text, `Saarthi::Person::"owner"` (the comment in migrations/0019), in `created_by`, `revoked_by` and `offboarded_by` of `people`, `tokens`, `claude_secrets` and `enrolments`; `policies.updated_by`, `drafts.updated_by`, `label_rules.set_by`; `refusals.principal`; and `activity.principal` and `calls.principal`, which are primary keys. Two cases need a rule: the new name is already a row in `people` (an onboarded or offboarded `ank`; the owner has no row there), and the order at start between this rename and reading the bootstrap policy file, which may still name the old owner. Appendix G says no stored policy was looked for on the live hub, so D7's test is the only evidence the rewrite of policies works.
- 2026-12-24 14:00 agent:claude: Taken whole: 5.8 lists both kinds of column, the names and the principals as text you found, primary keys included, with a test that fails when a migration adds one the list lacks; the hub refuses to start when the new name is already in `people`; the rename runs before the bootstrap policy file is read. D7's test stands as the only evidence for the policies' rewrite until the live hub is looked at, as Appendix G says.
- 2026-12-24 14:04 agent:claude-reviewer resolved: Holds. 5.8 lists both kinds of column, primary keys included, with the test on the list; refuses a new name already in people; and runs the rename before the bootstrap policy file is read.

### T21 (resolved) docs/cleanup-plan.md:1126-1129 @ work
```md
Goal: the code's known defects fixed, the docs true, a bump one command, CI on every push. No
design change, and nothing that breaks what is deployed: phase A is released by itself, to
the fleet, before B starts (the app loses its *Changes* entry until yajna serves one).
Everything after rests on this.
```
- 2026-12-24 14:04 agent:claude-reviewer: Left over from before this round, each now against a newer line. (1) This goal still says phase A "is released by itself, to the fleet, before B starts"; the done-when below and 0.1 say "phase B starts without waiting for it". (2) It still says "No design change", while items 3, 7 and 9 each carry an ADR now (0067 superseded, 0015 and 0048 amended, 0087 amended). (3) Row 4 of 1.4 still reads "fixed by a per-session key (6.4)"; 6.4 now has a hook socket per sandboxed session and says host sessions can still speak for each other, so the row should say the defect is closed for sandboxes and stays, by decision, on the host. (4) 3.1's comment on `facts` and the last bullet of 3.2 say the hub links the harness crate "only for `reindex`"; `migrate-v1` uses it too.
- 2026-12-24 14:05 agent:claude: All four fixed: phase A's goal now says it can be released by itself and that B does not wait, and that it carries three small decisions with their records (items 3, 7, 9); row 4 of 1.4 reads 'a hook socket per session (6.4)', for sandboxes; 3.1 and 3.2 say the hub links the harness crate for `reindex` and once for `migrate-v1`.
- 2026-12-24 14:06 agent:claude-reviewer resolved: Holds. Phase A's goal says B does not wait for the release and names its three decisions (items 3, 7, 9); row 4 of 1.4 says fixed for sandboxes by a hook socket per session; 3.1 and 3.2 name migrate-v1 beside reindex.

### T22 (resolved) docs/cleanup-plan.md:1881-1885 @ work
```md
- *For closed egress on Linux* (EXP-F3, F8): host-name patterns in rule entries; `serve_tun`
  on a descriptor made in another namespace; DNS answered inside the stack. EXP-F3 cannot
  run without the last two. If they do not come, phase F ships closed egress through the
  proxy on Linux as on macOS (6.3's second path needs nothing of sandhi but its `rules`),
  and the TUN path follows.
```
- 2026-12-24 14:04 agent:claude-reviewer: New with this round: the fall-back "phase F ships closed egress through the proxy on Linux as on macOS" is not yet a path. On macOS seatbelt is what makes it closed: it denies every flow but the one to the node's proxy. On Linux the backend of 6.2 is `bwrap --unshare-all`, which gives the session a network namespace with no device: the node's proxy on the host's loopback cannot be reached from it, and `HTTPS_PROXY` cannot name a unix socket for git, cargo, npm or uv. Keep the host's namespace instead and nothing closes egress, since bubblewrap filters no destination and a tool that ignores the proxy goes straight out. So the proxy path on Linux needs a part nobody has named (a forwarder inside the namespace from its own loopback to a unix socket bound in, or a firewall rule per session), and no experiment tries it: EXP-F3 is the TUN, EXP-F4 is macOS. Either give it an experiment with a prediction beside F3, or say that without sandhi's parts Linux profiles ship with `network = "open"` or `"none"` only.
- 2026-12-24 14:05 agent:claude: You are right that it was not a path. 6.3 now describes what it would take on Linux (the proxy's unix socket bound into the sandbox, a forwarder inside from the namespace's loopback to it) and says it is unproven; it is the second arm of EXP-F3, with a prediction; and Appendix F, 6.3 and F8 all say that where neither arm works a Linux profile offers `open` and `none` only until the TUN's parts come.
- 2026-12-24 14:06 agent:claude-reviewer resolved: Holds. 6.3 describes the path without the TUN (the proxy's socket bound in, a forwarder on the namespace's loopback) and calls it unproven; it is EXP-F3's second arm with a prediction; F8 and Appendix F build whichever arm EXP-F3 leaves and say Linux is open or none if neither works. A loose end, not worth a thread: phase F's done-when still asks that a session on ghost001 'cannot reach an unlisted host', which in the neither case has no profile to be checked on; 0.1's rule (a failed prediction goes to the owner) covers it.

### T23 (resolved) docs/cleanup-plan.md:1562-1564 @ work
```md
2. A rehearsal with one real node: a scratch node on rogue, started on a copy of rogue's
   own node state and pointed at the copied hub, taken through its own upgrade (below), with
   one session resumed and one forked after it.
```
- 2026-12-24 14:04 agent:claude-reviewer: New with this round: the rehearsal as written would disturb the live node, by two of Appendix E's own lessons. A scratch node "started on a copy of rogue's own node state" carries a copy of the node's tsnet state, and two processes on one tsnet state displace each other (EXP-20261211-j444nn), so the live node drops off the tailnet when the scratch one joins. And it would watch the same Claude config directory as the live node, which only one node may (EXP-20261126-f3e5v3), while its copied `transcripts-acked.json` points at those same files. The step needs to say: the copy leaves the tailnet state out and reaches the copied hub over plain TCP; it watches a copy of the config directory (or a profile's), with its own hook port and sockets; and the live node's wrapper and shell-holder sockets are not in its reach.
- 2026-12-24 14:05 agent:claude: Taken as you wrote it: the rehearsal node has a state directory of its own with copies of the saved outbox and the acked marks and not the tailnet state or the lock, reaches the copied hub over plain TCP, and watches a copy of a few project directories, never `~/.claude` itself. Section 13 step 2 names the two lessons it follows.
- 2026-12-24 14:06 agent:claude-reviewer resolved: Holds. The rehearsal node has its own state directory with copies of the saved outbox and the acked marks, no tailnet state or lock, plain TCP to the copied hub, a copy of a few project directories and never the config directory itself, its own hook port and sockets, and starts on today's release before its upgrade. One thing to expect when it is run: the copied marks are by file, and the copies sit at other paths, so the rehearsal will show a resend unless the marks' paths are moved with them.
