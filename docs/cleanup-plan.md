# saarthi cleanup: the review and the plan

Written 2026-12-24 for [[PRJ-0001]], from the owner's brief in `docs/cleanup.md`
([[AGS-20261224-3r6z9g]], review [[REV-20261224-4j2z5e]]). Part 1 is the review: what saarthi
is today, what holds, what does not. Part 2 is the design to move to. Part 3 is the plan, in
phases, for an implementing agent. The appendices hold the per-file lists.

Nothing in this document is built. Every design in Part 2 is a proposal until its ADR is
accepted; the owner's decisions of 2026-12-24 are in section 0.2 and are settled.

How each claim was checked is marked: **[V]** read in the code or the record, by the reviewer
or by a sub-review whose citation the reviewer spot-checked; **[I]** inferred, not run;
**[W]** from a web page fetched on 2026-12-24, not tried on these machines.

## 0. For the implementing agent

### 0.1 How to work
- Read, in order: this document; `docs/architecture.md` (knowing section 1.6 lists where it
  is wrong); the ADRs this plan amends or supersedes, named with each phase (0004, 0005,
  0010, 0015, 0017, 0019, 0020, 0021, 0038, 0039, 0048, 0050, 0051, 0059, 0063, 0064, 0065,
  0066, 0067, 0079, 0080, 0081, 0082, 0085, 0087, 0088, 0090, 0093, 0094); `notes/README.md`; Appendix E here, the lessons not to relearn.
- The notebook's rules hold (`.claude/skills/yajna/SKILL.md`): a session page per task, a
  phase page per phase below (`yajna new phase … --project PRJ-0001`, then `yajna phase
  start`), an experiment with predictions written **before** each probe, an ADR
  `Status: proposed` for each decision in Part 2 before the code that rests on it, the work
  under the phase's review, a pre-review when a phase closes.
- The owner's standing rules: one commit per item as it lands and no push; hub, node and app
  versions bumped together; the guide and `docs/architecture.md` updated in the same commit as
  the feature.
- **Breaking changes are allowed, as one cut-over** (0.2). `main` may stop matching what is
  deployed: the fleet runs the revision neusis pins and yajna pins its own. Those pins move
  only to tagged releases, which are the owner's to make and to deploy: phase A's, then the
  cut-over's, then E's and F's (section 13). Never to a commit between B's start and the
  cut-over.
- **Pushing, CI and deploying are the owner's.** The agent runs `nix flake check` itself and
  says what passed; a phase's "done when" that names CI or the fleet is met when the owner
  has pushed or deployed, and the agent does not wait for it to start the next phase: it
  reports the phase ready and goes on.
- **Other repositories.** In neusis, make the edits and leave tests and commits to the owner.
  In sandhi, yajna and nitya, change nothing unless the owner says so for that piece of
  work: write the ask as a note under `docs/handoffs/` here (what is needed, why, the
  interface, the check), tell the owner, and carry on with what does not depend on it.
  Appendix F says which items wait on which ask and what to do if it does not come. Ask the owner to tag the last
  commit before this plan's first change, as the place to roll back to.
- "Without removing functionality" still holds, with two exceptions the owner made: the
  `changes` service leaves saarthi (0.2), and anything in section 1.5's *delete* list.
- Each phase names experiments. They gate the decision they are listed under: if a prediction
  fails, stop and bring the result to the owner, do not route around it.

### 0.2 What the owner decided (2026-12-24)

| Question | Decision |
|---|---|
| Compatibility | One cut-over: protos, config, module options and the app may all break and move together in one release. |
| Other people | Soon. People, roles, passkeys, the admin page and Cedar are first-class; finish what multi-person needs (phase PHS-20261126-f3e51h items 23 to 25). |
| Harnesses | A harness seam, then Pi for sessions saarthi starts, then a generic ACP adapter. |
| Confinement | Guard against accidents and stray access on macOS and Linux, **and** against exfiltration (closed egress with an allowlist), with room in the design for VM-grade isolation later. Reuse sandhi and the node's existing API proxy for the egress part. |
| Identity | Invites and a local socket: a single-use invite becomes one credential kept on the device; on a machine with a node, the CLI, apps and agents use the node's private socket with no token. Invites can also be made from the hub's admin page. agenix only bootstraps the hub (5.2 names one consequence to confirm). |
| sandhi | Use it **as a library only**, never relying on a sandhi daemon. Its router, DNS and TUN for sandbox egress; one tailnet crate and libtailscale build shared by saarthi, sandhi and nitya. Using sandhi as saarthi's whole network layer is welcome if it works as a library. |
| Licence | Not yet. No crates.io; every crate `publish = false`. |
| Releases | Binaries on GitHub Releases (macOS arm64, Linux x86_64 and arm64) and a release-signed APK there. No public Nix cache for now. |
| Design base | Not chosen. The owner wants to **see** candidates on real screens before deciding; text does not carry it. |
| Workspaces (worktree per task, checkpoints, merge view) | Not saarthi's. saarthi is the layer below: it must not assume a workflow. Written up in Appendix D for yajna or another project to build on top. |
| The `changes` service | Dropped from saarthi. A yajna node runs on every machine and will serve it. |
| The hub away | A machine with its own login must keep working, and stay steerable on that machine, while the hub is unreachable (asked after the first draft; section 5.7). |
| Fork | Reviewed at the owner's request, as it is about to be used heavily and has not been tried on real machines (section 3.4). |
| Projects | Sessions organised by project on the hub's admin page. A project stays a label with its rules, not a thing of its own (section 4.1). |
| The owner's name | The hub calls its first person `owner`; it is to be `ank`, a setting (section 5.8). |
| The machine's socket | Any process of the node's user acting as the owner over it is accepted for now, and is to be thought through properly later (5.3; an open question on the project page). **But for admin calls**, which it does not carry: said on 2026-12-25 (ADR-0109, 10). |
| The token files | Read by the cut-over's release and removed in the one after, as section 13 proposes. |
| One phase page | The whole plan is one `PHS` page with a section per phase, not a page each ([[PHS-20261224-fy1g33]]; said when the building started, 2026-12-24, as are the rows below). |
| Experiments with the real `claude` | May run on rogue and ghost001, in scratch directories. Neither machine has a working Claude login of its own: only a session under `saarthi run`, on an account the hub holds, reaches the API. |
| Design work | G1 to G4 beside the main line, in a yajna worktree. Candidates are shown and iterated in the Paper app on rogue, over its MCP server. |
| A token at the node | Kept, against 1.5's first proposal: sessions must have a way to run while the hub is down, on a manual `claude` login or on a `claude setup-token` token the machine holds and sessions saarthi starts reuse. |
| A machine's identity | Both ways: the owner's fleet, deployed by neusis, takes it from one agenix secret a machine (`identityFile`); `saarthi join` is for the people the owner onboards. |
| Turn ends of the old record | The migrated ones, which follow the transcript, over today's: 161 of 3,505 prompts were given a later turn's end ([[EXP-20261224-k2gsd2]]). |
| What a prompt is, in statistics | Only what was asked: not a compaction's summary nor a fork's copy; a message from another session is counted apart. Past totals move with it. |
| Health rows | Kept seven days, at full resolution. |
| Tool hooks' bodies | Not stored where the transcript has the same: PreToolUse and PostToolUse keep only what no line has, as fields of the call's item (duration, permission mode, context window) and the file before an edit where the line's `originalFile` is null. |
| Waiting on the owner | The agent reports a phase ready and goes on; it does not wait for a push, CI or a deploy (0.1). |
| Order | Ground truth first, then events and the harness seam, then the API and SDK, identity, harnesses, confinement, release. The design system runs as a parallel session. |

The brief says "consumers of neusis"; this plan reads it as the consumers of saarthi (neusis,
yajna, nitya, the phone) and saarthi's developers.

---

# Part 1: the review

## 1. Where saarthi stands

About 45,000 lines of Rust in eight crates, 11,700 of Kotlin, 94 ADRs, 61 experiments, 452
commits in ten weeks. The hub is 15.5k lines, the node 13k, the CLI 9.9k, the core 5.6k.

### 1.1 What is sound and stays
- **The record.** Events stored once by `(node, seq)` and once per session by line id, acks,
  the node's outbox and its acked marks (ADR-0019, 0020, 0090). A restart on either side
  neither loses nor repeats. [V]
- **The link.** One outbound stream per node, command correlation by oneshot
  (`Live::command`), subscribe-before-read in `StreamSession` and `AwaitTurn`. [V]
- **Held requests.** `Pending` with its drop guard; release on a keystroke at a wrapped
  terminal (ADR-0013, 0023). [V]
- **The relay.** No Claude token value leaves the hub; a session holds a dummy and the node's
  proxy names the account per request, which is what makes account switching free (ADR-0051,
  0086). This is the property of "confinement" that actually holds everywhere. [V]
- **The conversation view in the core.** `ConversationView`, `OpenedSession`, rows by range,
  the versioned cache; the pure TUI reducer `State::key(Key) -> Option<Action>`. [V]
- **The service, terminal and exec relays**, the shell holder as its own process, ssh-shaped
  `connect` and `cp`. [V]
- **The habits.** Comments that say why and cite their experiment; tests named by behaviour
  against a real hub and node with a stand-in `claude`; no TODO or `allow(dead_code)` debt in
  hub, CLI or core. [V]
- **The lessons** in Appendix E. Ten weeks of them is the project's real asset.

### 1.2 The five structural problems

**1. There is no harness seam, and raw Claude Code JSON is the wire format.**
`docs/architecture.md:534` says the daemon talks to the agent "through a trait with two
capability levels" and `:568` names a `Containment` trait. `crates/node/src` defines no trait
at all. [V] An event is `{source, kind, payload_json}` where the payload is the hook body or
transcript line as Claude Code wrote it (`event.proto:1-3`). It is then interpreted in five
places:
- the node (about 40% of its non-test lines are Claude-specific: flags, hook names, registry,
  messaging socket, stream-json control requests, Shift+Tab cycles, `/model` typing) [V];
- the hub, in 14 places, two of them SQL triggers reading `message.usage.*` and `requestId`
  (`migrations/0026`, `0028`), plus `LIKE '%"type":"text"%'` scans in `db.rs` [V];
- the core (`conversation.rs`, about 600 of 870 non-test lines) [V];
- `ctl` (a fourth small transcript parser, `ctl.rs:1004-1012`) [V];
- yajna (scraping `payload_json` for `isApiErrorMessage`) [V].

The core already has the right neutral model, `Item {seq, time_ms, role, tool, text, detail,
diff, error}`, but conversion happens in every client, which is why `ITEMS_VERSION` and the
client-side cache invalidation exist. A second harness today means a parallel path in all
five places.

**2. The API grew one RPC per feature.** The control service has 50 RPCs
(`architecture.md` still says 29). `(node_id, session_id)` repeats in about 20 requests;
`ListSessions`, `History` and `Search` are one query three times; `Session` has 23 fields;
`CommandResult` carries eight "only for X" fields; there are two error channels (gRPC status
and `ok`/`error` in the body, which the client crate's own doc example ignores); enums travel
as strings. The same request-building exists three times: `ctl.rs::run`, the TUI's
`mod.rs::call`, and the core's `Hub`. The claim at `architecture.md:296-297`, that the TUI
takes everything but list and watch from the core, is not what the code does. [V] There is no `--json` anywhere, `ctl watch`
prints Rust `{:?}`, and no MCP server exposes saarthi to agents. [V]

**3. Identity is half-built and costs the most to operate.**
- The hub never creates an `App` principal (`authz/mod.rs` builds `Role`, `Person`, `Client`,
  `Node`, `Profile`, `Session`, `ClaudeAccount`, `Shell`, `Hub` and nothing else). [V] Eight
  `App` policies in `default.cedar` and the `Grant` type are dead. An "app token" is a client
  token: a device of the owner, an admin. yajna's teacher can do everything the phone can.
- `shared_with` is always `[]`; schema actions `History` and `ReportSession` are never checked;
  `list_pending` filters with the logging check, so a restricted client's list would write
  refusal rows (`control_service.rs:304`). [V]
- Cedar is evaluated per row for every list, watch, search and stats call; every session ever
  recorded is loaded into the entity set at start and never removed. [V]
- Operating it: neusis holds 19 `saarthi*.age` files, two per machine, with two sources of
  truth (file lines and admin-page tokens). An app that embeds a node needs a client token, a
  node token whose file line says `app=<client>`, about seven config items, and a loop of up
  to 100 `ListNodes` calls to find its own node (`crates/node/examples/app.rs:58-72`). [V]
- The one real app consumer, yajna, tried the embedded node, met its build weight (ADR-0094
  came from that), moved to client-only, and still wrote a 642-line driver: reconnect, a watch
  cache, lost-spawn recovery through labels, turn-error scraping. [V]

**4. Confinement is narrower than its name.** One backend, seatbelt, on the one Mac. The
Linux fleet (ghost001, curiosity, karkinos, the sparks) runs unconfined. A `host` profile's
`path`, `env` and path lists are parsed and ignored. [V] As built, a sandbox is not a
boundary: egress is open; the SSH agent is in reach when the profile passes it; hook
endpoints are unauthenticated, so a sandbox can post events for any session id; sessions of
one profile share a state directory, each other's transcripts and each other's API sockets
(ADR-0038 said so). The shell holder's socket is not on the deny list (`node.rs:305-311`),
which under open egress probably lets a sandboxed session reach an unconfined login shell
[I, section 1.4]. mxc is used for one of its many backends and its types forced a home-grown
policy format anyway.

**5. Four surfaces, four looks, no source of truth; and no release machinery.**
- Accents: `#5388D7` in the app (ADR-0076, muting ADR-0068's blue), terracotta `#D97757` in the TUI under a comment
  "Terracotta, as in the app", `#B4521F` on the admin page, indigo `#4F46E5` in the guide
  (yajna's theme with the name swapped); the launcher icon background is still terracotta. [V]
- Inside the app, Home, Filter, Machines, Switcher and the prompt bar follow ADR-0069's
  terminal look; History, Stats, Tokens, Health, Settings, NewSession, Notebooks and KeyBar
  are stock Material 3. Outside `Theme.kt`: 667 `.dp` literals, 90 `.sp` in 12 sizes, 66
  `RoundedCornerShape`, 16 alpha values, three reds, three greens, four code backgrounds. [V]
- No licence, no tags, no changelog, no CI beyond Pages. A version bump edits 18 places by
  hand. The APK is debug-signed, built by hand, arm64 only. [V]

### 1.3 Answers to the brief

**Can it be leaner and better designed without losing features?** Yes, and mostly by
unifying rather than trimming. Four moves carry it (Part 2): one harness-neutral event model
produced at the node; one control API addressed by session, shown three ways (SDK, CLI, MCP);
one identity model (invites, a local socket, real app principals); one token file feeding
every surface. The sub-reviews' estimates for pure refactors that remove code: about 600
lines in the node, 1,100 in the hub, 900 across CLI, core and Kotlin, before the larger gain
of deleting four of the five Claude parsers.

**Is a second harness such as Pi easy today?** No: every layer would need a parallel path.
After the seam it is small. Pi's RPC mode [W] maps almost one-to-one onto the spawn path
(`pi --mode rpc`, LF-delimited JSON, `prompt`/`steer`/`abort`, typed events, session files as
a JSONL tree, `get_session_stats` for usage). What differs: Pi has no permission prompts, so
gating needs a small Pi extension saarthi ships (`pi.on("tool_call")` → `ctx.ui.confirm`,
which RPC mode surfaces as `extension_ui_request`); Pi has no permission modes; Claude through
Pi appears to be API-key only. ACP (Agent Client Protocol, v1 stable, v2 in preview) [W] is a
good adapter for the long tail and a good vocabulary for the trait, but not the only seam: it
covers neither sessions a person starts by hand, nor quotas, nor credential injection.

**Do the embedded node and app tokens make sense?** The need is real; the shape is not. An
app running where a node already runs (yajna's case, and the common one) should need no token
and no network config: the node's local socket. An app elsewhere needs **one** credential that
is a real `App` principal with a grant. An app that must run sessions on a machine with no
daemon embeds a node with that same credential, and the node tells it its own id. The
library stays; the two-token dance, the `app=` file line and the polling loop go.

**Against Conductor and its peers.** [W] Conductor's joy comes from its unit of work, a task
with its own worktree, scripts, diff, checks and PR, and from onboarding in about four steps
that reuse the logins already on the machine. Its closest relative to saarthi is not
Conductor but Paseo: a daemon per host, clients on every platform, a CLI, SDK and MCP over one
object model, Pi and ACP already driven. What nobody else does: observe sessions a person
started by hand, keep a central record across machines, hold credentials away from sessions,
gate from the phone with a fall-through to the terminal. What everybody else does better:
one-step pairing (QR, single-use codes), one object model as CLI `--json` + SDK + MCP, a
scoped token injected into each agent so agents can drive siblings, and an inbox in three
buckets. The owner's ruling stands: the workspace unit belongs a layer above saarthi. The
rest is in Part 2. The field is unstable (Vibe Kanban and Terragon gone, Omnara and Happy
pivoted, Conductor announced and reversed a wind-down), so borrow ideas, not roadmaps.

One risk to keep in view: the hub-held credential relay is the outlier. Every peer reuses the
login on the machine. Claude Code's own Remote Control refuses a custom `ANTHROPIC_BASE_URL`
[W], so relayed sessions are locked out of first-party remote features. That is a trade the
owner made knowingly (ADR-0051); the plan keeps it and keeps the node's-own-login path beside
it.

**Does the confined-sessions architecture make sense?** The split of concerns does; the
build does not yet match it. Three properties were bundled under one word: sessions never
holding a credential (built, holds everywhere), a filesystem blast radius (built on one
machine, with holes), and egress control (not built). Part 2 separates them, puts a real
trait under them, adds Linux, closes egress with sandhi's router, and fixes the holes.

**One design system across surfaces?** No. See 1.2 point 5 and Appendix C.

**A release pipeline?** None. Section 12.

### 1.4 Defects found on the way

The phase that fixes each is in its last column. None was reproduced; each names the check
that would.

| # | Where | What | Status | Phase |
|---|---|---|---|---|
| 1 | `crates/node/src/link.rs:366` | An inline command's `CommandResult` is pushed onto `queue`, the event backlog, not `urgent`, against the comment at `:302-305` and commit 7339153. Behind a backlog the hub stops waiting. | [V] the code; test: a command during a 50k-event backlog answers within a second | A |
| 2 | `link.rs:363-365` | `act()` is awaited inside the select loop that is the outbox channel's only consumer (capacity 1024). `act` sends to the outbox and can run for seconds (resume fetches a transcript; `Spawner::ask` waits 20 s). If producers fill the channel meanwhile the send never completes. | [I]; fix: run commands on an ordered worker and answer through `urgent` | A |
| 3 | `crates/node/src/node.rs:305-311` | The shell holder's socket (`~/.local/state/saarthi/shells.sock`, unauthenticated) is not in the sandbox's deny list. | [V] the list, [I] the reach; experiment EXP-F1 | F |
| 4 | `crates/node/src/hooks.rs:66` | Hook endpoints accept events for any session id from any local process, sandboxes included. | [V] the code; fixed for sandboxes by a hook socket per session (6.4) | F |
| 5 | `spawner.rs:42` vs `link.rs:633` | Two different permission-mode lists (`manual`, `dontAsk` in one; `default` in the other). | [V] | B |
| 6 | `spawner.rs:817` | A host spawn inherits the whole environment of the process, the embedding app's included. | [V]; fix: clear and allow-list | D |
| 7 | `crates/hub/src/control_service.rs:304` | `list_pending` filters with the logging check. | [V] | A |
| 8 | `crates/hub/src/claude_api.rs:59-78` | A tokio mutex is held across a 20 s HTTP call to list models. | [V] | A |
| 9 | hub storage | `health`, `usage_alerts` and `answer_accounts` rows are never deleted; closed `pending` rows and `launches` go only when their session is deleted. | [V] | B |
| 10 | `crates/cli/src/agent.rs:80-82, 219-229` | With no `direct` and no tailnet key the agent exits at once, but the command polls its socket for 50 s before saying so. | [V] by reading | A |
| 11 | `android/ui/.../Markdown.kt:75` | The quote bar is a `Spacer` with a width and no height; it likely draws nothing. | [V] the code, [I] the effect | A |
| 12 | `crates/tailnet/src/lib.rs:206-232` | The accept thread keeps an `Arc<Tailnet>` for ever and never closes the listener; a failed setter in `ffi::Server::new` leaks the handle; the node never rejoins after a logout. | [V] | A |
| 13 | yajna's handoff §3 | The hub reports a session idle before its last transcript line arrives; yajna waits a second to cover it. | [V] the report; fixed by the turn invariant in 3.2 | B |
| 14 | `crates/node/src/hooks.rs:94-103`, `pending.rs` | A PermissionRequest is held whenever a hub is configured, with no check that the link is up. With the hub away, a session started by hand waits out the whole hold (120 s by default) before its terminal's dialog takes an answer. | [V] the code | A |
| 15 | `crates/node/src/spawner.rs:350-358`, `:388` | A fork looks for the project's memory at `projects/<the session's directory>/memory`. Claude Code keeps a worktree's memory under the repository's common directory: on rogue, sessions in `saarthi/main` have their transcripts in `…-saarthi-main` and their memory in `…-saarthi--bare/memory`. So a fork from a worktree carries none and says "the old project had no memory to carry", and on the target it writes where claude does not read. | [V] the code and the directories on rogue | A |
| 16 | `crates/node/src/fork.rs:36-52` | The paths are moved by replacing text in each raw line, thinking blocks included. A thinking block is signed; one whose text held a path is no longer what was signed, and the API may refuse the conversation. atuin drops thinking on a restore. | [V] the code, [I] the refusal; EXP-A2 | A |
| 17 | `crates/hub/src/control_service.rs:876-941` | A fork takes whatever the hub holds at that moment, from a running session too: the copy can end inside a turn, on a tool call with no result, or short of lines the node has not sent yet. | [V] the code, [I] the effect; EXP-A2 | A |
| 18 | `migrations/0026_usage_stats.sql` | A fork's copied lines are stored again under the new session (a line is unique per session). Usage is guarded against the copy; prompts are not, so a fork's turns are counted again in the statistics. | [V] | B |

### 1.5 Keep, change, delete

**Delete outright**
- The `changes` module, feature and `yajna-serve` dependency (the owner, 0.2). The service
  relay stays; the app opens a session's changes through yajna's service once it offers them.
- Dead code: `Db::push_endpoints`, `changes::socket`, `HubAddr::url`, the node proto's
  `ClaudeToken.token` ("always empty"), `Session.account_label` (never set), the
  `launches.labels` sync, the eight `App` policies as written (replaced in phase D).
- UniFFI exports Kotlin never calls: `stream_session`, `SessionListener`, `older`,
  `items_version`, `worked_for`, `pending_line`. Rust still uses three of them, so it is the
  export that goes (phase C), not the function.
- Claims with nothing behind them: Postgres (the hub uses contentless FTS5, `json_each`,
  triggers and a concrete `SqlitePool`; SQLite is the database), health export to another
  stack, enrollment bundles as described, `claude -p "/usage"` refresh, NVML.
- Repo clutter: the stale `result` symlink, the empty `live/`, the ignored `target/` under
  `spikes/{16,17,18}` (550 MB on disk), the `rc2s2-old` remote, the rc2s2 migration and its test
  assertions in neusis.

**Change shape, keep function**
- Three prompt paths (stdin, PTY, messaging socket), four usage paths (keychain poll, cached
  `.claude.json`, `rate_limit_event`, probe) and three interrupt/kill paths: all live and all
  needed, but each should be one method of a `SessionControl` or harness capability, not a
  ladder in `link::act`.
- `saarthi agent` (ADR-0085): small and justified where no node runs; wrong as the default.
  Route by what exists: the local socket, else `hub` directly, else the agent.
- `profile.token_file` and the `Direct` route (a sandbox with no hub): the owner keeps them
  (0.2) as the way to run while the hub is down. They change shape: one token file of the
  *node's*, served by the node's own API proxy, that any session saarthi starts can use, in a
  sandbox or not (5.7). The session still holds only a dummy. **Not in 0.31 (2026-12-26)**: nothing of 0.31 needs it. With
  the hub away the profile's token and the machine's own login carry sessions as in 0.30. What it would add is a session
  *outside* a sandbox on a machine that has no login, as the servers and ghost001 are; there a profile with a
  `token_file` is the way until then. To be built when that is missed.
- The stdout sink (`sink.rs`): phase-0 wording, alive for tests. Keep as a test utility only.
- `docs/HANDOFF.md`: history. Move it under `notes/` with a line in the README.
- `spikes/`: referenced by run pages and `checks.notebook`; keep.

**Keep as is**: everything in 1.1.

### 1.6 The record against the code

`docs/architecture.md` has become a log: lines 164-273 are a changelog by phase item with file
names; the Spawn, Data model, Network and Phases sections are October text. The guide's
*Design* section copies it verbatim (`docs/guide/build.py:73`), so the drift is published.
The claims to fix, all [V]:

- the adapter trait and the `Containment` trait (do not exist); bubblewrap, containers, micro
  VMs; profile fields for network, resources and persistence;
- enrollment bundles, `saarthi node enroll`;
- the data model: six tables listed, 29 exist; a `profiles` table that does not;
- "payloads are redacted of any Claude token" (no redaction code);
- the Spawn flow sending the token to the node (ADR-0051 says never); "secrets never land in
  the database" against `claude_secrets`;
- "29 control calls"; "apps become principals with item 20" (item 20 is done; they are not);
- "the Android build generates Kotlin from the same files" (it goes through UniFFI);
- the guide's introduction saying resume, several accounts and sandboxes are planned.

Eleven shipped ADRs (0083 to 0088, 0090 to 0094) still read "proposed"; the record's sub-review found six
pairs that contradict each other with no note (0023/0034 on kill, 0020/0090, 0042/0043,
0003/0080, 0062 and the TUI's queue, 0030 and what was built), to be confirmed pair by pair
when the index is fixed; 0010 and 0017 are "accepted" and unbuilt. Code comments cite
`EXP-0001` to `EXP-0012`, ids that no longer exist (23 hits). Notebook hygiene: eleven agent
sessions never closed, two phases `planned` with 22 and 10 items ticked, 45 experiments
concluded and never approved. These are the owner's to sign; the plan lists them (A8).

---

# Part 2: the design to move to

## 2. The layering rule

saarthi is a substrate: **machines, sessions, events, requests, identity, credentials**. It
does not know what a task, a worktree, a lesson or a review is. Whatever a platform above it
needs is a primitive here: start a session with these options, send, interrupt, read typed
events, answer a request, label, find again. yajna, nitya and anything Conductor-like build on
those. A feature proposal that names a workflow belongs a layer up.

Three seams hold the design together. Each exists exactly once.

```
 harness ─► [Harness trait] ─► node ─► [events v2] ─► hub ─► [control v2] ─► SDK ─► CLI, MCP, TUI, app, apps
            crates/harness              one model             one API           one client
```

## 3. One harness seam, one event model

### 3.1 A crate that holds everything one harness is

`crates/harness` (`saarthi-harness`), no IO, no tokio: pure data and codecs, so the node can
drive with it and the hub can re-read old records with it. One module per harness:
`claude/`, `pi/`, `acp/`.

```rust
pub trait Harness: Send + Sync + 'static {
    fn id(&self) -> &'static str;                 // Session.harness: "claude-code", "pi", "acp:<agent>"
    fn caps(&self) -> Caps;                       // what a client may offer for its sessions

    // Launch
    fn invocation(&self, launch: &Launch) -> Result<Invocation, Refusal>;  // program, args, env, files
    fn needs(&self, state: &Path) -> SandboxNeeds;                         // env, ro/rw/denied, linked files
    fn api_env(&self, route: &ApiRoute) -> Vec<(String, String)>;          // a dummy key and where the API is

    // A session the node started: a codec over the child's stdin and stdout
    fn driver(&self) -> Box<dyn Driver>;

    // Sessions the node did not start; None when the harness cannot be observed
    fn observer(&self) -> Option<Box<dyn Observer>>;

    // Records to facts. Pure: the hub links this for `reindex` and `migrate-v1`.
    fn facts(&self, raw: &Record, st: &mut ParseState) -> Vec<Fact>;

    // A conversation moved to another place (resume elsewhere, fork)
    fn restore(&self, records: &[Record], to: &Place) -> Vec<FileWrite>;

    // A terminal session under `saarthi run`
    fn keys(&self, intent: &Intent, now: &SessionView) -> Result<Vec<KeyStep>, Unsupported>;
}

pub trait Driver: Send {
    fn encode(&mut self, c: Control) -> Result<Vec<String>, Unsupported>;
    //   Prompt | Steer | Interrupt | Close | SetModel | SetMode | Decide{gate, decision}
    //   | TaskOutput | StopTask | ContextUsage
    fn decode(&mut self, line: &str) -> Vec<Signal>;
    //   Fact(..) | Gate{id, tool, input} | Reply{to, result} | Ready
}

pub trait Observer: Send {
    fn settings(&self, at: &HookEndpoint) -> Option<SettingsPatch>;  // hooks, written where
    fn hook(&self, body: &str) -> Option<HookEvent>;                 // session, facts, Option<Gate>
    fn decision(&self, d: &Decision) -> String;                      // the hook's reply
    fn discover(&self, config_dir: &Path) -> Vec<Found>;             // the registry
    fn record_path(&self, config_dir: &Path, cwd: &Path, id: &str) -> PathBuf;
}
```

`Caps` replaces the clients' guesses from launch kind: `observe`, `interrupt`, `steer_busy`,
`gate`, `questions`, `modes: Vec<Mode>`, `models`, `efforts`, `resume`, `fork` (here,
elsewhere, at a point; section 3.4), `tasks`,
`usage_windows`, `cost`, `suggestions`. It rides on `Session`; the app, the TUI and the CLI
show a control only when its cap is there.

A gate can come from two places and ends in one: a hook (`Observer::hook`, Claude Code) or the
stream (`Driver::decode`, Pi's `extension_ui_request`, ACP's `session/request_permission`).
Both become a held request in `Pending`, which returns a typed `Decision`; the harness encodes
it.

In the node, `link::act`'s ladders (`is_spawned / is_wrapped / else`, repeated for model,
mode, account, kill, stop, interrupt) become one trait with three implementations:

```rust
#[async_trait] pub trait SessionControl {            // Spawned (Driver), Wrapped (keys), Bare (socket, signals)
    async fn prompt(&self, text: &str, when: When) -> Result<Sent, Refusal>;
    async fn interrupt(&self, then: Option<&str>) -> Result<(), Refusal>;
    async fn kill(&self) -> Result<(), Refusal>;
    async fn set_model(&self, model: &str, effort: &str) -> Result<(), Refusal>;
    async fn set_mode(&self, mode: &str) -> Result<(), Refusal>;
    async fn switch_account(&self, name: &str) -> Result<(), Refusal>;
    async fn task_output(&self, id: &str) -> Result<TaskOutput, Refusal>;
    async fn stop_task(&self, id: &str) -> Result<(), Refusal>;
}
```

The trait is sized against four real surfaces (Claude Code stream-json and hooks, Pi RPC,
Codex app-server, ACP); Appendix A.4 has the table. It is settled for Claude Code by EXP-B2
and changes until EXP-E1 and EXP-E3 have run: phase B builds on it knowing that.

### 3.2 Events v2: what the node says

The node's adapter turns harness records into facts and sends those. The hub and every client
read facts and never a harness's JSON.

```proto
// saarthi.event.v2
message Event {
  string session = 1;  uint64 seq = 2;  int64 time_ms = 3;   // seq: the hub's, per session
  string from_record = 4;    // the record this fact was read from, when there is one
  oneof body {
    Item item = 10;          // upsert by item.id
    Turn turn = 11;          // id; started | ended{reason, reply, error, duration_ms}
    Usage usage = 12;        // once per model message: model, tokens by kind, account, request_id
    SessionPatch state = 13; // status, mode, model, title, branch, remote, context, suggestion,
                             //   tasks, queue
    Request request = 14;    // a held permission or question
    RequestClosed closed = 15;
    Record record = 16;      // the harness's own line, opaque; kept for restore and reindex only
  }
}
message Item {
  string id = 1;             // stable; a tool call and its result are one item, updated
  Role role = 2;             // USER, ASSISTANT, THINKING, TOOL, NOTICE, SUMMARY, OUTPUT
  string text = 3;
  Tool tool = 4;             // kind (enum: SHELL, READ, EDIT, WRITE, SEARCH, FETCH, AGENT, TODO,
                             //   ASK, OTHER), name as the harness says it, input line, detail,
                             //   diff, status (RUNNING, OK, FAILED), output
  string parent = 5;         // a subagent's item under its call
  bool partial = 6;          // a stream still writing it
}
```

- `Item` is the core's `Item` moved to the wire, with `tool` split into a kind the clients
  switch on and a name they print. `conversation.rs`'s parsing moves to
  `harness/claude/facts.rs`; the core keeps `rows`, `opened`, `markdown`, `lists`.
- **Every fact is an upsert by a key of its own**: an item by its id, a turn by its id, a
  request by its id, usage by its message, a state patch by what it sets. A fact that arrives
  twice changes nothing. This is what lets a record be read again, a stream be resumed, and
  the two ends of 5.7 hand over to each other.
- **`seq`** is the hub's, per session: given at ingest, in the order the hub stored the
  session's facts, never reused, and the same for a fact whenever it is read again. It is
  what `Events` pages and resumes by and what `Await` chains on. It is not the node's number:
  the link keeps its own sequence for acks, per node and from the clock, as ADR-0019 has it,
  in the envelope of `node.v2` and nowhere a client sees. A fork's own facts are numbered
  after its point (section 3.4), so a child's stream rises through its parent's facts into
  its own. A node answering for itself (5.7) has no hub to number for it: its facts carry no
  `seq`, and a client resumes there by the last record it saw (`after_record`), which both
  ends understand. So a client treats where it is as a cursor it hands back: `Events`,
  `Await` and `saarthi wait --after` take what the last answer gave, a `seq` from the hub or
  a record from a node.
- **The turn invariant.** `Turn.ended` carries the reply whole and comes after every item of
  its turn. What the node can know of a turn's end is not settled: the Stop hook carries the
  reply's text (`last_assistant_message`) and no line id or offset, it reaches the node before
  the tailer has read the turn's last lines (defect 13; the tailer polls), and an interrupt or
  a compaction fires none (Appendix E). [I] The design to try, in **EXP-B3**: the node holds a
  turn's end until its tailer has read the line that closes the turn, which is the
  `turn_duration` line Claude Code writes after a turn (EXP-20261016-rq1402) where there is
  one, else the assistant
  line whose text is the hook's reply, and lets it go after two seconds without either,
  marked as possibly early. A turn with no Stop ends on the fact that ended it: the `result`
  line of a spawned session, the node's own `interrupted` or `killed`, the interrupt's marker
  line in a terminal session's transcript, the session's end. This removes defect 13 and
  gives `Await`, notifications, history titles, search and stats one fact to read each. API
  errors are `Turn.ended{reason: ERROR, error}`, so no caller scrapes for
  `isApiErrorMessage`.
  **What EXP-B3 found** ([[EXP-20261224-j0e9jr]], run 2026-12-24; its conclusion has the rule, and it
  holds over the design above): `turn_duration` closes every finished turn of a terminal session and
  is never written by a spawned one, whose `result` line comes after all of its lines. The node must
  register `StopFailure`, without which a turn the API refuses never ends. An interrupt before any
  answer leaves no line, so the registry's `idle` with no Stop for two seconds ends it. The reply's
  text alone never places an end: in 19 of 56 turns an earlier answer had the same text. A
  background subagent's items come after its turn's end, so the invariant covers the main thread.
- **Records.** What a harness itself wrote still travels, as `Record{kind, id, bytes}`: a
  transcript line or a hook's body. The hub needs the lines to restore a transcript on
  another node (ADR-0059, 0087), and both to re-derive facts when a parser improves. Clients
  never receive them. What only the node knows (an interrupt it made, a queue, a rate limit
  it read) is a fact with no record, and a reindex keeps such facts as they are. A fact names the record it was read from
  (`from_record`), so a point chosen among items (a turn's end, "fork from here") is a point
  among records.
- **At the hub.** Facts go into `events` (body as protobuf, indexed by session, seq and item
  id); records into `records`. Ingest, not SQL triggers, maintains `usage_messages`,
  `session_prompts`, the FTS index and the denormalised columns on `sessions` (first prompt,
  last reply, latest usage), which also removes the N+1 queries in `ListSessions` and `History`.
  `saarthi-hub reindex [--session …]` re-derives facts from records with the harness crate,
  only where the records still are: a session whose lines retention dropped (ADR-0065) keeps
  the `usage_messages`, `session_prompts` and `sessions` columns it has.
- **The move from the v1 log** is a migration of its own (`saarthi-hub migrate-v1`), not a
  reindex: v1's transcript and hook events become records and the facts read from them; v1's
  daemon events become facts with no record; the `pending` table becomes requests with how
  each closed; the derived rows of sessions with no lines left are carried over untouched.
- **What EXP-B1 found** ([[EXP-20261224-k2gsd2]], on a copy of the live record, 2026-12-24): items,
  replies, usage, prompts and requests equal for all 306 sessions; the move takes 145 s cold and about a
  minute with the file in the page cache, so nothing is migrated beforehand; it writes a new file and
  needs 3 GB free. History's token totals must be carried onto the session's row, since a thinned
  session has no lines to add up. Its three additions to EXP-B3's rule for a turn's end hold too.
- Why at the node and not the hub: Pi and ACP give a stream of typed updates and, for ACP, no
  file the hub could re-read. The node is where the harness is driven, so it is where its
  dialect ends. The hub links the crate only to read records again: for `reindex`, and once
  for `migrate-v1`.

### 3.3 Accounts, by provider

`claude_token` becomes `account`. An account has a name, a provider (`anthropic`, `openai`, …)
and a kind (`oauth-token`, `api-key`). The six places an account lives today (`claude_tokens`,
`claude_secrets`, `nodes.default_claude_token`, `sessions.claude_token`, `session_accounts`,
`answer_accounts`, plus two file parsers and an in-memory map) become one `accounts` table and
one loader, with `session_accounts` and `answer_accounts` kept as the usage record. The
table, the name `account` in every proto, flag, module option and file, and the loader come
with the cut-over (phase C), with `anthropic` the only provider, so nothing is renamed
twice. Phase E then adds providers: the relay (`ClaudeApi` → `Api`) keeps its rule, an
allow-list of upstream paths per provider, and gains a row per provider. Whether Pi can be
pointed at the node's proxy with a dummy key is EXP-E2.

### 3.4 Fork, resume elsewhere and catch-up: one restore

The owner asked whether the fork's architecture holds, since it is about to be used heavily
and has run only between two nodes on loopback with a stand-in `claude` (ADR-0087, phase
PHS-20261214-rk9bm8 item 4). It was read against the code and against atuin's threads at
`1c0ee69` (2026-12-24), whose resume and fork the notebook first studied on 2026-11-17.

**What it is today.** `Fork` at the hub: the caller needs `Resume` on the session and `Spawn`
on the target; the hub asks the session's node for the project's memory, lets the target node
read the session's lines for five minutes, and sends it `Fork` under a new id. The target
fetches the hub's lines, rebuilds a transcript (subagents' lines and lines without a uuid
left out, a missing parent chained to the line before), moves the old directory and home to
its own by replacing text in every line, writes the file, adds the memory, and runs
`claude --resume` on the host. [V]

**What is right, and stays.**
- The hub's copy is the source, so the old machine may be off. atuin does the same.
- A new session; the old one untouched; copies never merged; an open session never written
  to (ADR-0066). atuin's rule, in the same words.
- The lines' uuids kept in the copy. atuin keeps them too.
- Paths moved, and the memory carried. atuin moves only each line's `cwd` and carries
  nothing; EXP-20261214-rkr5d2 showed why that is not enough for Claude Code. saarthi is
  ahead here, and keeps the harness's own lines, where atuin's store drops thinking, images
  and tool payloads over 64 KiB.
- Who may: `Resume` there and `Spawn` here, with a grant that expires.

**What EXP-A2 found** ([[EXP-20261224-g67txn]], run 2026-12-24; where the text below or phase
A's item 9 says otherwise, this holds):
- A fork cut anywhere in a turn resumes cleanly; claude marks the open call as interrupted. A
  working session's fork carries a warning and is not refused. The point at a turn's end is
  still the better default, for the reader's sake.
- Changed thinking text is not refused. The API drops, without an error, any thinking block with
  something changed before it, so a fork that moves a path loses the old thinking; one in the same
  directory on the same machine, its lines verbatim, keeps it and the prompt cache.
- claude records its system prompt in the transcript (`prompt_snapshot`) and replays it on a
  resume. When the place changes, that line and `environment` are left out and rendered afresh.
- `forkedFrom` shows nothing in claude's own list and claude's own fork does not write it, so it is
  not written: lineage is the hub's record alone.
- The largest transcript on rogue is 422 MB, 1.8 GB at the peak of today's code and 14 MB line by
  line: `Harness::restore` works line by line, so its signature is an iterator over records and not
  a slice.

**What does not hold.** Defects 15 to 18 of section 1.4, and:

1. **Three code paths for one act.** Restoring a lost transcript (ADR-0059), catching one up
   or forking it when the copies diverged (ADR-0066), and forking elsewhere (ADR-0087) each
   write the hub's lines to a place, in `restore`, `reconcile` and `fork` of `spawner.rs`,
   with their own rules. Only the fork moves paths; only the fork skips profiles.
2. **A fork has no chosen point.** It is always the end of what the hub has. The use that
   will be heavy, "from here, try it another way", needs a point, and a point that is the
   end of a turn. atuin's API has such a point (`ForkFrom.tip`) and its clients never set it.
3. **Lineage is guessed.** The hub knows the parent, the point and who asked when it forks,
   and records none of it: the node infers the parent afterwards from the session id inside
   the copied lines, or, for a fork made at a terminal, from which sibling file starts with
   the same message and is older (`transcript.rs:291-330`). atuin writes Claude Code's own
   link, `forkedFrom {sessionId, messageUuid}`, on each line and reads that back.
4. **Every fork stores the conversation again.** The new session's tailer reads its
   transcript from the top and the hub stores each copied line a second time. Ten forks of a
   long session are ten copies in the record, sent ten times over the link. atuin's record
   has the same shape and its largest open issue is size (4434: 780 MB of sessions against
   72 MB of shell history).
5. **A fork leaves the sandbox.** It starts on the host with no profile. Under phase F that
   is a way out of confinement.
6. **The files are not the conversation's.** The model remembers files as they were on the
   old machine; the target may be at another commit, or dirty. Today that is "for the owner
   to tell the model". At ten forks a day it will not be told.
7. **No guard on what is written.** atuin stamps the file (length and hash) and checks again
   before any write, refuses an id that already exists under another project, backs the file
   up before replacing it, and checks afterwards that the harness would resume from the line
   intended. saarthi checks only that the session is not running.

**The design.**
- **One operation.** A session starts new, or *from* another: `Start {from: {session, at},
  place}`. Resume in place, resume where the transcript was lost, catch-up and fork are that
  one path with different answers to two questions: the same id or a new one, and up to
  which line. It goes through the same account, model, profile and policy resolution as any
  start, so a fork into a sandboxed profile is simply a start there. At the API, `Start`
  with `from` is a fork (a new id) and `Resume` continues a session under its own id; on the
  node both are the one restore.
- **The harness restores.** `Harness::restore(records, to: Place) -> Vec<FileWrite>` owns
  everything specific: the file's place and name, the parent chain, which fields hold paths,
  what must not be touched. For Claude Code the paths are moved **in the parsed line, field
  by field**, never in thinking blocks, signatures or encoded data. The same-node case
  restores from the node's own file, which is whole, and the hub's lines only when it must.
- **The point.** By default the end of the last finished turn (`Turn.ended`, section 3.2),
  which is also what makes a fork of a running session safe. `at` names an earlier item; the
  hub cuts the records at that item's `from_record`. The clients offer *fork from here* on a turn.
- **Lineage is recorded.** The hub stores the parent, the point, who forked and from which
  node when it starts the session. Inference stays for forks made at a terminal.
- **A fork inherits, it does not copy.** The node marks the copied lines as held by the hub
  before it starts the session (the acked marks of ADR-0090, seeded at the fork), so they
  are never sent; the hub serves a session's events as its parent's up to the point, then
  its own, the child's own facts numbered after the point's `seq`. The record grows by what
  a fork adds. **This shapes the `events` and `records` tables of phase B and is decided, with
  EXP-B4, before they are built.** What it must hold through:
  - *The parent goes.* Before a parent is deleted, or retention drops its lines, each child
    is given its own copy of what it inherits. Inheriting is a saving, never a dependency.
  - *Lines sent again.* A node that lost its marks sends the copied lines after all. The hub
    knows a line by its id along the whole line of descent, not per session, and stores
    nothing.
  - *What is derived.* A child's first prompt and title are its parent's, as today. Search
    credits a line to the session that wrote it, as today. Statistics count only what the
    child itself added, which is defect 18's fix.
  - *A fork made while the hub is away* (5.7 allows one on the same machine): the node
    registers the parent and the point with the session when the link returns, as it
    registers its labels.
- **Guards**, as atuin's: a stamp checked before any write, a refusal when the id exists
  under any project, a backup before an in-place change, and the leaf checked after.
- **The fork tells the model where it is.** The new session's first item is a notice saarthi
  writes from facts it has: forked from which machine and directory at which commit and
  branch, with how many files changed there; now on which machine and directory at which
  commit. Facts only. Making the target's files match is a layer above (Appendix D).
- **The memory.** Found the way the harness keeps it, not by the session's directory. Within
  one repository on one machine the memory is already shared, so nothing is carried. Across
  machines it is carried as now, and the answer lists what was added and what was kept;
  `memory: skip` for a fork that should leave the target's alone.
- **Caps**, per harness: fork in place, elsewhere, at a point. Pi has a session tree and
  `fork` of its own; an ACP agent keeps no records saarthi can restore, so it offers none.
- **Not in this plan**: continuing in another harness. atuin does it by converting the
  transcript into the target's format with a 400 KiB cap, and it is its largest source of
  complexity; with facts in the hub's record (section 3.2) a later version could render a
  session's items as the opening of a new one.

**What a fork does not carry**, to be said in the guide: subagents' own transcripts,
background shells, claude's file-history snapshots, the old machine's settings, MCP servers
and CLAUDE.md, and the working tree.

## 4. One control API

`saarthi.control.v2`, replacing v1 at the cut-over. ADR-0103 decides it (C1, 2026-12-25) and holds where this
section says otherwise: `Await` is `Wait`, `About` is part of `Get`, a node's default account is `Nodes.Set`, and a
start that takes long answers within 20 seconds and is asked for again. Rules:

1. **A session is addressed by one id** (`s_…`), random and unique across nodes, minted where
   the session starts: by the hub for a start that goes through it, by the node for a session
   it finds or starts itself, the hub away included (5.7). The hub takes a node's id as it
   is. The node and the harness's own id are attributes; no request carries a node id beside
   a session. A session keeps its id across restarts on either side: the node keeps the ids
   it knows in its state directory, `(node, harness, the harness's id)` is unique at the hub,
   and a node that lost its state learns its sessions' ids back when it registers. The
   cut-over's migration gives every recorded session its id.
2. **One error channel.** gRPC status with a typed detail, `Refused {action, resource, reason}`
   or `Unsupported {cap}`. No `ok`/`error` in bodies.
3. **Enums are enums.** A command's answer is a `oneof` per command, not eight optional fields.
4. **One list.** `Sessions.List(filter, page)` with `state` (live, ended, all), text, launcher,
   labels, node and repository replaces `ListSessions`, `History` and `Search`. One `Filter`
   message, used by `List` and `Watch`.
5. **Each caller is told what it may do.** `Session.can` and `Request.can` carry the actions
   the policies allow *this* caller. Clients hide what is not there. This is phase item 24 and
   the general form of yajna's "a teacher that can be typed to".
6. **Idempotent starts.** `Start` takes a `request_id`; a retry returns the same session.
7. **Per-spawn options** (phase item 12, yajna's ask): `system_prompt_append`, `allowed_tools`,
   `disallowed_tools`, `mcp_servers`, `env`, each an action in the Cedar schema; the harness
   maps what it supports and refuses the rest as `Unsupported`.
8. **A handshake.** `Hello` returns the hub's version, the oldest client it serves, and its
   features. A client too old says "the hub is newer than this app" instead of failing on a
   missing call. `buf breaking` against the previous tag runs in CI from the cut-over's tag
   on (phase H).

Services (about 40 calls from 50, with nothing lost):

| Service | Calls |
|---|---|
| `Hub` | `Hello`, `Redeem` (an invite for its credentials, section 5) |
| `Sessions` | `Start` (new, or from another session at a point: today's `Fork`, section 3.4), `Resume`, `Send` (`when`: now, queued, after an interrupt), `Interrupt`, `Kill`, `Delete`, `Get`, `List`, `Events` (tail, before, after, follow), `Await`, `SetModel`, `SetMode`, `SetAccount`, `SetLabels`, `Unqueue`, `Task` (output, stop), `Draft` (get, set), `About`, `Ask` (an app raises a question on its own session) |
| `Requests` | `List`, `Resolve` (allow, deny, answers; `AnswerQuestion` folds in) |
| `Watch` | one stream: nodes, sessions, requests and drafts, by one `Filter` |
| `Notifications` | `Subscribe` (the phone's held stream), `RegisterPush` |
| `Nodes` | `List`, `Health`, `SetKeepAwake`, `Shells` (list, kill), `Terminal`, `Exec`, `Service` |
| `Accounts` | `List`, `Set` (expiry, default model, a node's default), `Models` |
| `Stats`, `Labels` | `Stats`; label rules (list, set, delete) |
| `Admin` | people, invites, credentials, sharing (a node or an account with a person), policies (list, set, delete, try), refusals, activity. The admin page's HTTP handlers call the same functions, so the page and `saarthi admin` cannot drift. |

Three faces of the one API, each thin:

**The SDK** (`saarthi-client`, the crate apps use; the generated code committed so no consumer
needs `protoc`):

```rust
let hub = saarthi::connect().await?;                 // $SAARTHI_SOCKET, the local socket, a config file
let s = hub.start(On::node("ghost001").dir("/srv/x")).prompt("go").label("job", "42").await?;
let turn = s.wait().await?;                          // Turn { end, reply, error, seq }
let mut items = s.items().follow();                  // Stream<Item>, reconnecting, resumed by seq
s.send("next").await?;  s.interrupt().await?;
let mut w = hub.watch(Filter::mine());               // reconnecting; a cache if asked for
for r in hub.requests().await? { r.allow().await?; }
```

It absorbs what yajna wrote by hand: backoff, the watch cache, start recovery, turn errors.
Acceptance for phase C: yajna's `learn/driver/saarthi.rs` (642 lines) drops under 200.

**The CLI.** Verbs at the top, `--json` on every command (JSON lines for streams), exit codes
0 done, 2 timeout, 3 refused, 4 unreachable, 5 the turn was interrupted or killed:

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

The list above is what a person or an agent reaches for most, not the whole. The rule for the
rest: every call of control v2 has a verb, and a test lists the calls and fails for one with
none. What today's `ctl` does and the list leaves out keeps a verb: `saarthi label <session>
k=v… [-k]`, `saarthi set <session> [--model] [--effort] [--mode] [--account]`, `saarthi tasks
<session> [output|stop <id>]`, `saarthi rm <session>`, `saarthi unqueue`, `saarthi draft`,
`saarthi stats`, `saarthi node <node> [health|keep-awake|shells]`, `saarthi service`.
`whoami` prints what `Hello` says of the caller (today `ListNodes`' `you`). `saarthi admin`
also takes `share` and `invites`.

`ctl` stays as an alias for one release. **The MCP server** offers `start`, `send`, `wait`,
`show`, `ls`, `allow`, `deny`, `interrupt` to any agent.

**The TUI and the app** go through the core, which gains the live model both re-implement
today (`HubState`: list, watch, reconnect, account and model refresh). The TUI's `call`
(152 lines) and two of its three connections go; the Kotlin `Connection.kt` keeps only
lifecycle.

**`Sessions.Ask`** is the one new primitive, for yajna's "a lesson's question on the phone":
the launcher of a session puts a question to people on it. The hub holds it as a request of
kind question on that session, marked as the app's and not the agent's, shown and notified
like any other; whoever may `Resolve` the session's requests may answer; the call waits, as
`Await` does, and returns the answer or its timeout. Nothing goes to the node or the agent.

### 4.1 Projects: sessions organised by a label

The owner, 2026-12-24: a project stays what ADR-0088 made it, the value of the `project`
label, given by rules; the admin page gains a view of the work by project. The page today has
eight views, all about who may use the hub (people, clients, nodes, accounts, policies,
refusals, passkeys) and nothing about sessions, labels or statistics; label rules can be set
only from `ctl`. [V]

**The view.** *Projects* in the page's navigation:
- the list: each value of `project` with its sessions, tokens, time spent and last activity
  over a chosen period (`Stats` grouped by `label:project`), and one row for sessions with
  none;
- a project: its rules, its statistics split by account, model, node and launcher, and its
  sessions as a list (title, machine, directory, when, tokens), each with *open in the app*
  (a `saarthi://session/…` link, a new route beside `saarthi://join`, which replaces today's
  `saarthi://pair`) and *move to another
  project*;
- unfiled: sessions with no project grouped by directory, each group with *make a rule*;
- rules: add, edit, delete, with a count of the sessions a change would file before it is
  saved.

**What it does not do**: render a conversation. That is the core's (rows, Markdown, the
opened session) and the page has no core; a session's row links to the clients that do.

**What the labels need first**, since a page built on them shows each gap:
- **Where a label came from.** A session's labels are one JSON object with no record of who
  set each (`sessions.labels`, `labels.rs`), so editing or deleting a rule never refiles the
  sessions it filed (ADR-0088 says so). Keep, per key, whether a rule gave it (and which), a
  person, or an app. A rule's change then refiles exactly what that rule gave; a label a
  person or an app set is never touched by a rule.
- **Rules that hold on every machine.** A rule is one absolute directory, hub-wide
  (`label_rules.cwd_prefix`): `~/workspace/x` on a Mac and on Linux are two rules. A rule
  gains what it matches on: a directory with `~` for the session's own home, or a git remote,
  and optionally one node. The node reports a session's branch today and not its remote; the
  repository the clients show is guessed in the core from the folder's name
  (`lists.rs:156`). The node would report the remote with the branch, and the guess goes.
- **Whose rule it is.** Rules are an admin's and label everyone's sessions. With other people
  (0.2), a rule has an owner and files only its owner's sessions unless an admin marks it
  for all.

**Later, and not in this plan**: projects in policy. A session's labels are already entity
tags in Cedar, so "share project x with ana" and "this app only within project x" are
policies the page could write from a form.

## 5. One identity model

ADR-0109 (invites, a machine's identity, its socket) and ADR-0110 (apps and sessions as callers) decide it (D1, 2026-12-25)
and hold where this section says otherwise: whoever joins makes its own secret and sends its hash; the machine's sockets lie in a
directory of their own, which is what a sandbox is denied; a session under a hub's account moves to the machine's token while it runs
and not to its login; a session answers no request, its children's neither; **the machine's socket carries no admin call and no
invite** (the owner, 2026-12-25).

### 5.1 Principals
`Person` (in roles), `Client` (a person's device: a phone, a CLI or TUI; acts as them), `Node` (a person's
machine, or an app's), `App` (belongs to a person; acts only within its grant) and `Session`
(an agent calling from inside a session; acts within its launcher's rights, narrowed). Cedar
stays (ADR-0081), now with the principals it was written for.

### 5.2 Invites
An invite is a single-use code with a kind, an expiry and what it grants:

```
saarthi invite machine [--name ghost002]         # a node and its owner's client credential, together
saarthi invite client  [--person ana]            # a phone or a laptop's CLI; prints a QR too
saarthi invite app yajna --nodes … --accounts … [--terminal]
saarthi invite person ana --role member          # today's enrolment link, same store
```

- It prints `saarthi://join?hub=<address>&code=<code>[&net=<tailnet key>]`, as text and as a
  QR. `saarthi join <link>` on a machine, the phone's camera, or an app's first start redeems
  it: the hub returns the credential(s), shown never, kept in the state directory at mode
  0600 (the Android Keystore on the phone). The code is stored hashed, as enrolments are.
- The tailnet key in a link is one the hub was given to hand out (`--enrol-authkey-file`,
  one secret at the hub), put in only when the invite asks for it; without it the redeemer
  reaches the hub over the network it is on.
- The token files (`--node-tokens`, `--client-tokens`) are still read by the cut-over's
  release, so a machine comes up on its old token and is joined after; they are removed in
  the release that follows.
- A QR now carries a code good for ten minutes, not a long-lived token (ADR-0064's "a secret
  on screen").
- The admin page makes the same invites (the owner, 0.2): a button per kind, the link and QR
  shown once.
- Credentials keep ADR-0082's form: 32 random bytes with a prefix (`sc_`, `sn_`, and
  `sa_`, specified and never minted today), stored as SHA-256, revocable, rotation by a new invite.
- **The first credential** comes from the hub's own machine, with no secret: `saarthi-hub
  invite client --person <owner>` speaks to the running hub over a socket in its data
  directory that only the hub's user can open, and prints an invite like any other. The
  owner's first client redeems it; the first passkey link comes from that client, as today's
  `ctl admin enrol` does.
- A `machine` invite is the one that yields two credentials, the node's and its owner's
  client, redeemed together; every other kind yields one.
- **agenix after this**: the hub's secrets key, the tailnet key it hands out, the
  accounts not added from the page, and one identity a machine of the owner's fleet. **For a fleet that is
  declared** the node module also takes an `identityFile` (the owner, 0.2): one secret a
  machine in place of two, holding what a `machine` invite's redemption yields (the node's
  credential and its owner's client credential), so a rebuilt machine comes up with no step by
  hand. `saarthi invite machine --identity` prints that file in place of a link, for `agenix
  edit`. neusis uses it for every machine; `saarthi join` is for everybody else.

### 5.3 The local socket
The machine's node serves the control API on a private unix socket (the state directory,
mode 0700; the peer's uid checked). Calls on it go to the hub over the node's own connection
as the machine's client, a credential the `machine` invite issued with the node's. So on any
machine with a node:

- While the link is up the socket is a proxy: a call is carried whole to the hub's control
  service on the channel the node's link already holds, with the machine's client credential
  as its bearer. A call that brings a bearer of its own (an app's) is carried with that one.
- `saarthi ls` works with no config file, no token and no tailnet key. This is what fixes
  "`ctl` is unreachable on the sparks and cslab".
- An app on that machine calls `saarthi::connect()` and is the machine's owner, or presents its
  app credential over the same socket to act as the app.
- `saarthi agent` remains for a machine with no node, chosen only when there is neither a
  socket nor a `hub` address, and it fails at once when its child exits (defect 10).
- With the hub away, the node answers the socket itself for its own sessions (5.7).
- **Who that lets in.** Any process of the node's user that can reach the socket is the
  machine's owner at the hub, admin calls included: the reach today's `ctl.toml` and its token
  file already give. It is not for a sandbox: the socket goes on every sandboxed profile's
  deny list in the same commit that makes it, with a test from inside a seatbelt session,
  and does not wait for phase F's registry (6.4). A host session is unconfined and can use
  the machine's socket in place of its own (5.4), allowing its own held request among other
  things; the narrowing in 5.4 binds only sessions in a sandbox. A machine whose socket
  should carry less is joined as a client the policies hold to less. **The owner accepted
  this for now (2026-12-24) and wants it thought through properly later**: build it as
  written, and do not add to what the socket carries without asking. What "later" has to
  weigh: whether admin calls belong on the socket at all, whether a caller can be told apart
  by its process (so a session is held to its own socket even on the host), and what the
  machine's client should be allowed by default.

### 5.4 Agents as callers
Every session the node starts (spawned or under `saarthi run`) gets `SAARTHI_SOCKET`, a socket
of its own in its state directory. A call on it is stamped by the node as that session; the
hub trusts a node for its own sessions only, and records `launched_by: session:<id>`. Default
policy: a session may start sessions on its own node under its own account, and see and steer
only its descendants. An agent then runs `saarthi start … --wait` or uses `saarthi mcp` with
no credential in its environment. In a sandbox the machine's socket is denied and the
session's own is the only way in.

### 5.5 Apps and the embedded node
- An app is an `App` with a `Grant` (nodes, profiles, accounts, terminal, spawn options),
  created by `saarthi invite app` or on the admin page.
- `saarthi_node::Node` takes the app's credential. A node registering with an app credential
  **is** that app's node: no node token, no `app=` line. `Node::start` returns once registered
  and the handle has the node's id and a client: `node.client().start(…)`.
- Three ways in, one SDK: the local socket (no setup), a hub address with an app credential,
  an embedded node with the same credential.
- Embedded hygiene: host spawns start from a cleared environment (defect 6); `Options` stops
  exposing `user_claude`, `shell` and daemon tuning; daemon-only modules (`wrapper`,
  `registry`, `prompt`, `dialog`, `defaults`, `awake`, `terminal`, `exec`, the shells client)
  move behind the `daemon` feature in a `machine.rs`.

### 5.6 What multi-person needs (the owner, 0.2)
- Lists narrow by the hub's query before Cedar decides (item 23): an owner or node filter in
  SQL, then policy on the page of rows. An admin or monitor skips the row check.
- Requests a caller may not resolve are marked by `can` (item 24). Alerts about an account go
  only to callers with `ViewAccount` on it (item 25).
- `shared_with` on nodes and accounts becomes real: `saarthi admin share node ghost001 --with
  ana`, and on the page.
- Entities leave the live set when their row is deleted; ended sessions older than the watch
  window are loaded on demand, not at start.
- Authentication happens once, in a layer that puts a `Principal` in the request's extensions
  (merged with the activity layer, which already hashes the token), instead of
  `self.client(&request)?` fifty times.

### 5.7 When the hub is away

What must hold (the owner, 0.2): on a machine with its own login, sessions run, their
permission dialogs answer at once, and the person at that machine can still list, start and
steer them through saarthi. What cannot hold, by construction: a session under one of the
hub's accounts (its API calls go through the hub, and the token is only there), the phone,
and anything about another machine.

What is true today [V, read not run]: a session started by hand runs on; `saarthi run` falls
back to the machine's own login when the node's default account cannot be had, and says so;
the node drains its outbox while the link is down and resends from its acked marks when it
returns, so no conversation is lost (events past the buffer's cap that are not transcript
lines are). What fails: defect 14, and every client, since all of them go through the hub.

The design:

- **The node is a small control service for its own sessions.** It implements the same
  `control.v2` traits for the part that is the node's to answer (`LocalControl`), and the
  local socket's router sends a call to the hub when the link is up and to `LocalControl`
  when it is down. One API, one SDK, one CLI: nothing above the socket has an offline mode
  of its own. It is a second implementation of about twenty calls, kept honest by a test
  that asks both for the same session and compares the fields `LocalControl` fills.
- **Changing sides.** "Up" for the router means the node has registered, the hub has taken
  the sessions started meanwhile, and the outbox is acknowledged up to the moment of
  reconnecting, or thirty seconds have passed. Every stream open on the socket (`Watch`,
  `Events`, `Await`) is ended with `Unavailable {reconnect}` when the side changes, either
  way; the SDK opens it again and resumes by the last record it saw. Facts are upserts
  (3.2), so what comes twice does no harm.
- **What it answers**, for this node's sessions only:
  - `Sessions`: `List`, `Get`, `Start` (new, or from a session on this machine), `Resume`
    (where the records are on this machine), `Send`, `Interrupt`, `Kill`, `Await`,
    `SetModel`, `SetMode`, `Unqueue`, `Task`, and `Events`: items by running the harness's
    `facts()` over the session's own records, as the node does for the hub, and requests and
    state from what the node holds live. For a harness that writes no records the node keeps
    a journal of the facts it sent for its live sessions, and serves from that;
  - a `Session` as the node knows it: id, directory, harness, caps, status, mode, model,
    title, branch, tasks. Not what only the hub derives: labels from rules, who launched it,
    usage totals. `can` is everything, since the caller is the owner;
  - `Requests`: `List`, `Resolve`;
  - `Watch`, of this node;
  - `Nodes.List` and `Health`, of itself; `Hello`, which says the hub is away.
- **What it refuses**, at once and as `Unavailable {needs: hub}`: other nodes, history older
  than what the node holds, search, stats, accounts, admin, drafts, labels (they are the
  hub's state, with who set each), a fork to another machine, a start that names one of the hub's accounts, and a start on a machine with
  neither a login nor a token of its own.
- **What a session runs on then** (the owner, 0.2). Two ways, in this order: the token the node
  holds (`token_file` in the node's config, a `claude setup-token` token), served by the node's
  own API proxy straight to the provider, so the session holds a dummy as it does under a hub
  account, and a sandboxed profile works too; else the machine's own `claude` login, for a
  session on the host. A session under a hub account when the link drops is not moved by
  itself: `saarthi set <session> --account local` moves it, since an account can change
  between requests (ADR-0086).
- **Who may call.** Only the machine's own socket, whose peer is checked to be the node's
  user: that is the machine's owner, and needs no decision from the hub. An app's credential
  cannot be checked without the hub, and a session's own socket (5.4) is governed by
  policies the node does not hold, so both are refused while the hub is away.
- **Requests.** With the link down, a session with a terminal (started by hand, or under
  `saarthi run`) is not held: its dialog is in front of the person. A held request is released
  to its terminal when the link drops. A spawned session has no terminal, so its requests
  are held as now and answered over the local socket (`saarthi allow`, the TUI); the
  resolution reaches the hub later as a fact that names the machine's client.
- **Ids and the record.** The node mints the session's id (section 4, rule 1). When the link
  returns, the node registers what started meanwhile with its labels; the hub stamps
  `launched_by: node:<name>`, as for any session a node started, and takes the events from
  the outbox and the acked marks, as after any outage.
- **What the person sees.** `saarthi ls` and the TUI say "hub away: this machine only" on one
  line, from `Hello`; a refused call says which part needs the hub.

### 5.8 The owner's name

The hub's first person is the constant `OWNER = "owner"` (`authz/mod.rs:28`, used in 17
places across `authz`, `people`, `tokens`, `admin` and the control service). ADR-0082 promised
an `--owner` flag; it was never built. [V] The owner wants to be `ank` (0.2).

- `--owner <name>` on the hub and `owner` in its module, default `owner`; the constant goes.
- The hub keeps the name it last started with. Started with another, it renames in one
  transaction before serving, two kinds of column: those that hold a person's name (`person`
  in `tokens`, `claude_secrets`, `passkeys`, `admin_sessions`, `enrolments`), and those that
  hold a principal as text, `Saarthi::Person::"<name>"` (`created_by`, `revoked_by` and
  `offboarded_by` of `people`, `tokens`, `claude_secrets` and `enrolments`;
  `policies.updated_by`, `drafts.updated_by`, `label_rules.set_by`; `refusals.principal`;
  `activity.principal` and `calls.principal`, which are primary keys); and the same text
  wherever a stored policy names it. The columns are listed in one place in the code, with a
  test that fails when a migration adds one the list lacks.
- The hub refuses to start when the new name is already a row in `people`, onboarded or
  offboarded, and says so.
- The rename comes first at start, then the bootstrap policy file is read.
  A passkey's WebAuthn user handle is its own column, so the owner's passkeys keep working.
- The bootstrap policy file is the owner's to edit, in the same change in neusis; the hub
  refuses to start when it still names a person that no longer exists, saying which line.
- Clients show a person by name already; nothing changes there but the word.

## 6. Confinement

Three properties, named apart:

| Property | Protects | State |
|---|---|---|
| **No credential in reach** | provider tokens | built; holds for every session under a hub account |
| **Filesystem and process bounds** | the owner's files, keys, other sessions | seatbelt only; holes; no Linux |
| **Egress control** | data leaving; a prompt-injected agent | not built |

### 6.1 A real trait
```rust
pub trait Containment: Send + Sync {
    fn name(&self) -> &'static str;                               // host | seatbelt | bubblewrap | (vm)
    fn prepare(&self, s: &SessionDirs, p: &Profile, n: &SandboxNeeds) -> Result<Prepared, Refusal>;
    fn spawn(&self, at: &Prepared, inv: &Invocation) -> Result<Child, Refusal>;   // piped stdin/stdout
    fn place(&self, at: &Prepared, host: &Path) -> PathBuf;       // a host path as the session sees it
    fn endpoints(&self, at: &Prepared) -> Endpoints;              // hook, API, questions, saarthi sockets
    fn network(&self, at: &Prepared) -> Network;                  // Open | Proxy(addr) | Tun(fd) | None
    fn stop(&self, at: Prepared, hard: bool);
}
```
`place` and `endpoints` are there so a later VM backend (sockets over vsock, files over
virtiofs) fits without changing callers. That is the "scope for VM-grade" of 0.2; no VM is
built in this plan.

### 6.2 Backends
- `host`: no bounds. Its `path` and `env` are honoured; its path lists, which mean nothing
  without bounds, are a warning at start, not an error, so no profile file that loads today
  stops loading.
- `seatbelt` (macOS): as now, through mxc.
- `bubblewrap` (Linux): new. Direct `bwrap` arguments from the same profile (`--ro-bind`,
  `--bind`, `--unshare-all`, `--die-with-parent`, a new session). mxc's own bubblewrap backend
  is the alternative; EXP-F2 chooses. This is what confines most of the fleet.

### 6.3 Egress, with sandhi as a library
A profile gains `network = "open" | "allowlist" | "none"` and, for the allowlist, entries of
host patterns and ports. Flows are decided by sandhi's `rules` (default deny, an audit mode
before enforcement, `why` for a refusal), with the public internet as a `Backend` of saarthi's
own whose peers are host names. No sandhi daemon is involved (0.2).

- **Linux**: the sandbox has its own network namespace whose only device is a TUN. The node
  serves it with sandhi's `tun` and `dns` features: the resolver answers an allowed name with
  an address bound to it, and a flow to that address is dialled to the real host if the rules
  allow. Nothing inside has to cooperate, and no TLS is opened. EXP-F3.
- **Linux without the TUN**, should sandhi's parts not be there yet: the namespace has only
  its own loopback, and the node's proxy is on the host, so the proxy's unix socket is bound
  into the sandbox and a small forwarder inside listens on the namespace's loopback and
  carries each connection to it; `HTTPS_PROXY` names that port. This is unproven here and
  is the second arm of EXP-F3. If neither arm works, a Linux profile offers `open` and
  `none` only until the TUN's parts come.
- **macOS**: seatbelt has no namespaces. Egress is denied except to the node's proxy, which
  already carries the provider API. It grows a CONNECT and HTTP proxy decided by the same
  rules; `HTTPS_PROXY` and friends are set, and git over ssh goes through a `ProxyCommand`
  helper. Tools that ignore proxies fail there; the profile says so. EXP-F4.
- **What the owner sees**: a refused flow is a notice on the session ("refused
  `pypi.org:443`, not on this profile's list") and a line in `saarthi why`. Profiles start in
  audit so a fleet's real flows are found before anything is enforced, as sandhi does.
  Holding a refused flow for the phone to allow once is possible later with the same
  machinery; not in this plan.
- **Asks of sandhi**: host-name patterns in rule entries; a way to hand `serve_tun` a
  descriptor made in another namespace; DNS answered inside the stack for a namespace with no
  loopback path to the host.

### 6.4 The holes
- A directory per session under the profile's state (`sessions/<id>/{tmp,home}`), so one
  session cannot use another's API socket. Whether the harness config directory is also per
  session (siblings can read each other's transcripts today) is decided in EXP-F5, since
  history and resume must still find it.
- A hook socket per sandboxed session, in the session's own directory (defect 4). The
  profile's settings file is shared by its sessions and is where SessionStart must come from
  (Appendix E), so the hook command there names the socket by an environment variable the
  node sets for each session (`$SAARTHI_HOOK_SOCK`); the node takes what arrives on a socket
  as that socket's session and refuses any other id. A sandbox reaches no other session's
  directory and no loopback port, so it reaches no other endpoint. Sessions on the host
  (started by hand, under `saarthi run`, or spawned without a profile) post to the node's
  one endpoint as now and can speak for each other, being the same unconfined user. That a
  command hook's shell sees the session's environment is checked in EXP-F1.
- The deny list is built from one registry of every socket the node and its helpers bind
  (wrappers, API directory, services, **the shell holder**, the machine's `saarthi` socket),
  so a new socket cannot be forgotten (defect 3).
- The threat model, written in the guide in one paragraph: with `network = "open"` a sandbox
  is a guard rail against accidents; with `allowlist` it also resists exfiltration through
  the listed hosts' own channels only; neither resists a kernel exploit.

## 7. Network

- **One tailnet crate.** saarthi, sandhi and nitya each carry a copy. sandhi's is the furthest
  along (a patched libtailscale: ping, UDP, the netmap cache off). It becomes the one crate and
  the one libtailscale derivation, living in sandhi; saarthi depends on it and keeps a thin
  `saarthi-tailnet` with what only saarthi needs (tonic's connector and `Connected`). The
  Android bits (the log directory, `libtailscale-android.go`) move into it behind a cfg.
  EXP-A1 checks saarthi's tailnet tests on sandhi's build first.
- **Optional, phase I**: hub, node and CLI reaching each other through `sandhi::Node` as a
  library (names, iroh as a second backend, its router on the hub's listener). Welcome if
  EXP-I1 shows tonic running over it with the caller's identity, and only as a library.

## 8. One design system

Detail, the audit and the punch list are in Appendix C. The shape:

- **One source**: `design/tokens.json` (DTCG 2025.10 format, so other tools can read it): 18
  colour roles each with a hex and an ANSI-16 fallback, a type scale of eight styles, a
  spacing scale, three radii, motion durations and springs, the glyph set.
- **One generator**: a small Rust `xtask` (`nix run .#tokens`), no Node toolchain. It writes
  `android/ui/.../Tokens.kt`, `crates/cli/src/tui/tokens.rs` (the palette; `theme.rs`, the
  semantic styles over it, is written by hand), `design/tokens.css` (imported by the admin
  page and the guide) and Android's `colors.xml`. Outputs are committed; a flake
  check fails when they are stale.
- **Words belong to the core, not to tokens**: state names (`needs you`, `working`, `ready`,
  `done`), shell marks, meter thresholds, and the formatters for durations, tokens and cost.
  Today there are eight duration formatters and four state vocabularies.
- **Components in `:ui`**, one each: button, chip, session row, sheet, full-screen dialog,
  radio, card, rule, code surface, loading, error banner. Today the primary action exists six
  ways and the chip eight.
- **The owner chooses by looking** (0.2). The design session shows candidates on real screens
  before any decision, as ADR-0068 did; then the interview; then the story.

## 9. Crates after the cleanup

```
crates/
  proto/      events v2, control v2, node v2; generated code committed
  harness/    NEW: the Harness trait; claude/, pi/, acp/; pure
  client/     the SDK: connect(), Session, Turn, watch; used by everything below
  core/       rows, opened, markdown, lists, format, vocabulary, HubState; UniFFI facade split out
  node/       harness-neutral: sessions, pending, link, spawner (process only), containment/,
              egress/, machine.rs (daemon), local socket; no claude_* module names
  hub/        build(Config); auth layer; ingest; sessions/, accounts/, authz/, admin/ (feature)
  cli/        verbs, --json, mcp; tui/ split by mode and by view
  tailnet/    thin: tonic glue over sandhi's tailnet crate
  xtask/      NEW: bump (phase A), tokens (phase G)
  uniffi-bindgen/   as now
```

---

# Part 3: the plan

Eight phases and one optional. A to F and H are one line of work in order. **G is a session
of its own**, in two halves, because the main line changes the same files G does (the app's
screens in A3, C2, C7 and E8, the admin page in C8, D2 and D7, the TUI in C2, C6 and D3):

- **G1 to G4 run beside the main line from the start**: the tokens and their generator (after
  A4 has made `crates/xtask`), the one accent, the gallery, the interview. They touch
  `design/`, the generated files, a colour constant in the TUI, the two style sheets and
  the launcher icon, and nothing the main line edits.
- **G5 to G10 start after C7**, when the app is on v2 and the TUI's files are split: the
  components, the restyled screens, the TUI's theme, motion. Until then the main line builds
  what it adds (the Projects view, invite buttons, the "hub away" line, a harness picker)
  with what `:ui` has. G's last item is a sweep over whatever D, E and F added after it.

Ask the owner whether G works in a `yajna worktree` of its own. Make each phase a `PHS` page
with these items as its *Progress*.

## 10. Phases A to F

### Phase A: ground truth
Goal: the code's known defects fixed, the docs true, a bump one command, CI on every push.
Nothing changes on the wire or in any config, so nothing deployed breaks: phase A can be
released to the fleet by itself, and the owner does so when it is ready (the app then loses
its *Changes* entry until yajna serves one); B does not wait for that. It carries three
small decisions, each with its record: items 3, 7 and 9. Everything after rests on this.

1. Defects 1, 2, 7, 8, 10, 11 and 14 of section 1.4, each with its test (12 is fixed in
   item 7, in the crate that survives). The checks the table does not name: for 7, a client
   held to less lists the requests and no refusal row is written; for 8, two accounts'
   model lists asked at once, one upstream slow, and the other answers at once; for 10,
   `saarthi ls` with no route fails within two seconds; for 11, there is no Android test to
   write, so the owner looks at a quote on the phone; for 12, the listener is closed when
   its tailnet is dropped, and a failed setter frees the handle. For 14: a
   request from a session with a terminal is not held while the link is down, and held ones
   are released when it drops. For 1 and 2: commands
   run on one ordered worker task; every non-event message goes through `urgent`; a test sends
   a command while 50,000 events are queued.
2. Deletions of 1.5 that need no decision (the dead code, the clutter, the stale claims);
   the unused UniFFI exports wait for C4.
3. Drop `changes`: the module, the feature, `yajna-serve`, the flake's and the module's
   mentions; the app's *Changes* entry opens yajna's service when the node lists one that
   offers it, and is absent otherwise. Tell yajna (Appendix F). ADR: the changes view leaves
   saarthi (supersedes 0067), decided by the owner on 2026-12-24.
4. Version from one place: `xtask bump <version>`. Workspace crates depend on each other by
   path with `version.workspace = true` (drop the 14 pins); `flake.nix` reads the version from
   `Cargo.toml`; Gradle reads it too and derives `versionCode`
   (`major*1_000_000 + minor*1_000 + patch`, checked to exceed 44). A flake check asserts they
   agree.
5. CI: `nix flake check` on Linux and macOS runners on every push, with a CI-only Nix cache;
   `cargo fmt --check` and `clippy -D warnings` in the check. Replace the fixed 4 to 6 s sleeps
   in `tests/{exec,terminal,policies}.rs` with waits on the event; one shared `req()`.
6. Developer basics: `.envrc`, `.gitignore` (`result*`, `.nvim.session`, `.direnv/`),
   the generated proto code committed with a drift check (yajna's ask;
   consumers stop needing `protoc`), every crate `publish = false`.
7. **EXP-A1** (the shared tailnet crate): *question*, do saarthi's hub, node, core and Android
   builds pass their tailnet tests on sandhi's `tailnet` crate and patched libtailscale?
   *Predict* yes for hub and node, unknown for Android. *Success*: `tests/tailnet.rs` and the
   embedded check pass; the phone joins and lists nodes. Then move to the one crate, which
   needs sandhi to take saarthi's tonic and Android parts (an ask, Appendix F), and fix
   defect 12 there. If the ask does not come in time, phase A closes on saarthi's own crate
   with defect 12 fixed in it, and the move follows when it can. ADR (proposed): one tailnet
   crate, in sandhi (amends 0015, 0048).
8. The record: rewrite `docs/architecture.md` to the outline in Appendix B, describing the
   system as it is on that day (it is rewritten again section by section as B to F land);
   stop the guide copying it (`docs/guide/build.py:73`) and bring the guide's own
   `how-it-works.md` and `introduction.md` up to date; fix the ADR
   index (statuses, "amended by" notes, the six contradictions); replace `EXP-00NN` in code
   comments with the real ids. List for the owner, do not change: the eleven open agent
   sessions, the two phases to restart, the experiments awaiting approval.

9. The fork, before it is leaned on (section 3.4). **EXP-A2**, on real machines with the
   real `claude`, rogue to ghost001 and back, each case a fork then one turn:
   - the source inside a turn, its last line a tool call with no result;
   - a path inside a thinking block of the last turn, moved by today's rewrite and by a
     rewrite that leaves thinking alone;
   - where the memory is: a worktree of a bare repository, a worktree of an ordinary one, a
     subdirectory of a repository, a directory with no repository;
   - copied lines carrying the old session id (today) against the new id with `forkedFrom`;
   - a transcript with a rewound branch, and one after a compaction: does the fork resume from
     the line the person last saw;
   - a fork of a fork, and two forks of one session into one directory;
   - a fork of an idle session made the moment its turn ends: is the fork's last line the
     source's;
   - a 50 MB transcript: the time and the node's peak memory (the rebuild and each move hold
     the whole text).

   *Predict*: the mid-turn fork either resumes with the call marked interrupted or is
   refused by the API; the moved thinking block is refused at least when it is in the turn
   being continued; the memory is under the repository's common directory for both kinds of
   worktree (seen on rogue for the bare kind) and under the repository's root for a
   subdirectory; both forms of the session id resume and only `forkedFrom` shows the parent
   in claude's own list; the rest resume from the right line; the 50 MB fork takes under ten
   seconds and under four times the transcript in memory (over thirty seconds or a gigabyte,
   and `restore` must work line by line, which changes B's item). *Success* is the table of
   results: it fixes `restore`'s rules. Then, in today's code and before the larger change:
   defect 15 (the memory found where EXP-A2 says it is), defect 16 (the moves made in the
   parsed line, thinking and signatures untouched), defect 17. The stopgap for 17 does not look for a
   turn's end, which today's record cannot place (the Stop hook arrives before the turn's
   last lines, and an interrupt or a compaction fires none): a fork of a working session is
   refused, with "interrupt it or wait"; a fork of an idle one first asks the session's node
   for its transcript's last line id, with the memory, waits up to five seconds for the hub
   to hold that line, and says so in its note when it forks without it or when the node is
   away. If EXP-A2 shows a mid-turn fork resumes cleanly, the refusal becomes a warning. ADR
   (proposed): what a fork takes and how its paths move (amends 0087).

Done when: each defect of item 1 has its check passing; `changes` is gone and the app shows
no *Changes* entry on a node that lists no such service; `nix flake check` passes on macOS
and Linux, and the CI workflow that runs it is in the repository (green once the owner
pushes); `xtask bump` is the only edit a release needs; EXP-A1 and EXP-A2 are concluded as
drafts; the three fork fixes hold between rogue and ghost001 with the real `claude`, which
needs the owner to put the build on both; and the phase's review has read
`docs/architecture.md` against 1.6's list. The release of A to the fleet is the owner's;
phase B starts without waiting for it.

### Phase B: events v2 and the harness seam
Goal: one dialect boundary. After B, no code outside `crates/harness/claude` knows a Claude
Code field name.

1. **EXP-B1** (the migration reproduces the record): *question*, does `migrate-v1`, run in a
   spike over a copy of the live hub's database, give what the hub and the core give today,
   and how long does it take? Compared before and after, session by session: the items (a
   `facts()` port of `conversation.rs` against the core's own); turn ends and their replies
   (against what `AwaitTurn` answers today); usage totals and prompts counted (against
   `usage_messages` and `session_prompts`); requests and how each closed (against
   `pending`); and, for sessions whose lines retention dropped, their History rows and
   statistics. *Predict*: identical items for at least 99.9% of sessions, differences only in
   tool kinds; turn ends, usage, prompts and requests equal for every session; a thinned
   session's rows untouched; under ten minutes for the whole record; the database under 1.5
   times its size with records kept apart. *Success* as predicted. A larger difference, a
   count that does not match, or a much slower run changes where records are stored or how
   the migration reads v1, so stop and report.
2. **EXP-B2** (the trait fits Claude Code): implement `Harness` for Claude Code in a spike with
   the node's existing tests as the judge, before moving files. *Predict*: `link::act` loses
   its ladders with no test changed; two things do not fit cleanly (the model switch typed at
   a terminal with its settings restore, and background tasks read from three sources) and
   need `keys()` and a `Task` fact. *Success*: the node's and hub's test suites pass on the
   spike.
3. **EXP-B3** (where a turn ends): on rogue, a hundred turns across a session started by hand,
   one under `saarthi run` and a spawned one, some interrupted, one compacted. *Question*:
   when the Stop hook arrives, what has the tailer read, and which line closes the turn?
   *Predict*: the hook comes before the turn's last line in most turns of a terminal session;
   a `turn_duration` line follows every finished turn within a second; an interrupted turn
   leaves the marker line and no `turn_duration`; a spawned session's `result` line comes
   after all of its turn's lines. *Success*: a rule that places the end of every one of the
   hundred turns after its last item. If no line closes a finished turn reliably, the rule
   falls back to the reply's text and the two-second wait, and 3.4's default point says "the
   last turn known to be whole".
4. **EXP-B4** (what a fork costs, and what inheriting must survive), on a copy of the live
   hub's database: how many sessions are forks today and how many lines they repeat; then,
   with inheritance on a branch of the copy, a parent deleted, a parent thinned by retention,
   and a child's lines sent again by a node that lost its marks. *Predict*: forks are few
   today and repeat most of their parents; each of the three cases leaves every child whole.
   *Success*: every child opens with its whole conversation and restores elsewhere after each
   case.
5. ADRs (proposed), before the code they shape: the harness seam (supersedes 0010); events v2,
   with what `seq` is, records and the move from v1 (amends 0019, 0020, 0063, 0065, 0088,
   0090); one restore and a fork that inherits (supersedes 0087, amends 0059, 0066).
6. `crates/harness` with `claude/`: `invocation.rs` (from `spawner.rs:541-580`), `stream.rs`
   (the stream-json codec, `spawner.rs:878-1058`), `hooks.rs`, `registry.rs`, `records.rs`
   (the tailer's parsing, titles, usage de-duplication), `facts.rs` (from the core's
   `conversation.rs`), `keys.rs` (`run.rs`'s sequences, the Shift+Tab cycle, `dialog.rs`),
   `restore.rs` (`fork.rs`, the transcript rebuild), one `PermissionMode` list.
7. The node on it: `SessionControl` with `Spawned`, `Wrapped`, `Bare`; `Pending` returning a
   typed `Decision`; `spawner.rs` split into process, roots, hub sync, probe; one `hub_client`
   injected at construction (removing three `OnceLock`s and five copied stream dialers); one
   `bind_private()` and one socket-path limit; one JSONL helper for the six readers; no outbox
   send under the `entries` lock.
8. `saarthi.event.v2` and `saarthi.node.v2`, with the session id of section 4's rule 1 and
   `Session.caps`; the turn invariant as EXP-B3 leaves it, with its test (an `Await` never
   returns before the reply's item is stored). Control v1 stays until phase C, changed in
   three places so that B can be finished and tested without C: its session stream carries
   v2 events; its `session_id` is the new id from this item's migration on, with `node_id`
   still sent and checked to match until C drops it, and the harness's own id in a field of
   its own; its `ForkRequest` gains `at`. The clients move in item 11.
9. The hub's ingest: the `events` and `records` tables as item 5's ADRs shape them, derived
   tables kept by ingest, the two triggers and every payload scan removed; `saarthi-hub
   reindex` and `migrate-v1`; retention for the unbounded tables (defect 9);
   `Hub::build(Config)` used by `main` and by every test harness.
10. One restore (section 3.4): `restore`, `reconcile` and `fork` of `spawner.rs` become one
   path over `Harness::restore`; lineage recorded by the hub; a fork's copied lines marked as
   held and never sent, the hub serving a session's events through its parent, with the
   `events` and `records` tables shaped for it in item 9; the guards; the fork's notice.
11. The clients on facts: in the core, `conversation.rs` reduced to usage and turn arithmetic
   over facts, `ITEMS_VERSION` and the cache's version check gone (the hub's reindex replaces
   them), the opened session reading v2 events, and what a client may offer read from
   `Session.caps` and no longer from how the session was launched; the TUI, the app and `ctl`
   on the core's new types, `ctl`'s own transcript parser (`ctl.rs:1004-1012`) gone.

Done when: `rg -l 'isMeta|hook_event_name|toolUseResult|stream-json' crates` lists only
`crates/harness/claude`, the hub's past migrations and the tests' stand-in `claude`; the test suites pass; EXP-B1's comparison holds on the migrated
copy; ten forks of one long session add to the hub's record only what each fork wrote.

### Phase C: control v2, the SDK, the CLI, MCP
Goal: section 4, and every client on one client.

1. ADR (proposed): control v2 (amends 0005, 0021; folds in phase item 12's spawn options and
   the one accounts table, amending 0039).
2. `saarthi.control.v2`, with `Start {from: {session, at}}` in place of `Fork` and *fork
   from here* on a turn in the TUI and the app, and the hub's service split by concern (`sessions.rs`, `requests.rs`,
   `nodes.rs`, `accounts.rs`, `admin.rs`), with one resolver for account and model shared by
   `Start` and `Resume`, one generic tunnel under `Service`, `Terminal` and `Exec`,
   and the admin page's handlers calling the same functions as the `Admin` service. The one
   `accounts` table and loader (3.3), and `account` for `claude_token` in every proto, flag,
   module option and token file, with `anthropic` its only provider until phase E.
3. `saarthi-client` as in section 4, with tests against the test hub and an `examples/`
   directory (run a prompt and print the reply; follow a session; answer requests).
4. The core's `HubState`; the TUI's actions through the core; formatters and vocabulary in
   the core, exported; the dead UniFFI exports removed; `lib.rs` split (`error`, `types`,
   `hub`, `streams`).
5. The CLI's verbs, `--json`, exit codes; `saarthi mcp`; `ctl` kept as it is beside them (ADR-0112).
6. File splits with no behaviour change, each its own commit: `tui/state.rs` by mode with one
   `TextInput`; `tui/view.rs` by tab and overlay; `tui/mod.rs` into watch, loads and actions;
   `ctl.rs` into config, args, run and print. (`Session.kt` is phase G's.)
7. The app on v2 through the core.
8. Projects (4.1), after item 2 has the page and the CLI on the same functions: where each
   label came from, with its migration (labels held today count as set by a person, except
   those a rule still matches, which count as the rule's); rules matching on a home-relative
   directory or a git remote, with an owner; the *Projects* view; `saarthi admin labels` for
   the same. ADR (proposed): amends 0088.
9. Agents within a session, asked for by the owner on 2026-12-25 (messages from and to subagents
   are not told properly, in the app or the TUI). Who said something is read from the `origin`
   that Claude Code writes (`human`, `peer`, `coordinator`, `task-notification`) and not from a
   sentence at its start; the agents of a session, with name, state, time and tokens, are facts;
   each one's own conversation opens; a message to an agent, its answer and its report are drawn
   as such and never as a prompt; a session whose turn is over while its agents work says so.
   Amends ADR-0101. The app's half goes to phase G's screens, drawn before it is built.
10. Quotas, asked for and agreed by the owner on 2026-12-25: who (a label's value such as a project, sessions
   without one, or a client that launches) may use how much of which account in a period (day, week, month; for a
   subscription the week is the account's own window). The hub counts each answer as its relay passes it on, agents'
   and helpers' calls included; the relay's request gains the session it is of. At 80% a push; at 100% the answer
   that is being written ends and the next request is refused, a new start too, or only a warning where the quota says
   so; the push offers to raise it. All quotas that apply need room. Shown on the account's page, in the new session's
   sheet and in a session's head from 80%. An admin sets them; an app sees its own. Not held: sessions on a machine's
   own login (counted, never stopped), what several sessions have under way at the end, and whoever may change a
   session's label.
   **What it is measured in**: two measures, chosen for each quota (the owner, 2026-12-25). *Percent of the account's
   window*, the default for a subscription: the relay reads the window in each answer's headers and gives each rise to
   the sessions whose answers came since the last one, by their worth, and a rise with nothing of ours beside it to
   *elsewhere* ([[EXP-20261225-q7x22b]]: never by a learnt price of a percent; whole percents, so nothing under some 5
   points of a week). *Fresh tokens* (input, cache writes and output, without what came from the cache), a plain ceiling
   for a client or for an account with an API key, which has no window. The hub counts both for all.
   To build, in this order: (a) done: a 402 with `billing_error` ends a turn at the first try with our words, in
   agents and helpers too ([[EXP-20261225-qemdsq]] has the ADR's ten lines); (b) the hub keeps the windows' readings from now on, decided already, which shows within two weeks how
   the sharing does with several sessions at once; (c) the ADR; (d) the session in the relay's request, the count, the
   refusal, the push; (e) the account's page, the new session's sheet, a session's head, the TUI and `saarthi`.
   With the other providers of ADR-0108 in mind.

Done when: on the admin page, a rule made from the unfiled list files its sessions, and
editing it refiles them; the example app is under 30 lines; yajna's driver, ported as Appendix F says, is
under 200; `saarthi start … --wait --json | jq .reply` works from a shell with no config on a
machine with a node (needs D3; until then with `--hub`).

**The order to build C2 to C8 in** (C1, 2026-12-25). Each line is a commit that leaves the suite green. The hub
serves v1 and v2 from the same functions until C7's last commit, so no client has to move with the hub.

*Lane 1, the hub and the node* (`crates/hub`, `crates/node`, `crates/harness`, `crates/proto`), after the review's fixes of phase B
have landed: threads 19, 21, 24 and 25 are in the hub's `keep.rs`, `lib.rs`, `node_service.rs` and `reindex.rs`, and
22, 23 and 26 to 29 in the node's `unacked.rs`, `link.rs`, `spawner` and in `turns.rs`.
1. The failure in a status and out of it, in `crates/proto` (from `spikes/29-control-v2`). Waits for nothing.
2. `account` for `claude_token`: the one table and its loader, `node.v2`, `event.v1`, the policies' names, flags, module
   options, files. It touches some 60 files in every crate, `nix/` and the guide, so nothing is built beside it.
   `control.v1` keeps its own names to the end.
3. The hub's functions out of `control_service.rs`, by concern, v1 on top of them, one resolver of account and
   model; the admin page's handlers on the same. No change of behaviour.
4. One tunnel for `Service`, `Terminal` and `Exec`, at the hub and the node.
5. The node says which `Failure`, the id of a queued prompt, and remembers a command by its id; a session is
   BUSY before the answer to its prompt goes.
6. v2 served: `Hub`, `Nodes`, `Accounts`, `Stats`, `Labels`, `Notifications`, `Admin`.
7. v2's `Sessions` and `Requests`: `List` with its filter and pages in SQL, `can`, `request_id`, `starting`.
8. v2's `Events`, `Wait` and `Watch`.
9. `Bounds` and `Extras`, their rights in the schema; the mode `dontAsk`; the recorded prompt left out where another is
   given ([[EXP-20261225-5g9x6m]]). Look first whether the question tool's own prompt reaches a session begun at a
   terminal, which that experiment makes doubtful.
10. `Ask`.

*Lane 2, the clients' own files* (`crates/cli/src/tui`, `crates/core`, and Kotlin where a formatter goes), now, beside lane 1 but for
its step 2: C6's splits of the TUI and of `ctl.rs`, then of C4 the formatters, the vocabulary and the split of `lib.rs`. One
lane and not two, as C4's formatters are in the files that C6 splits.

*After lane 1's step 8*: C3, the client on v2 beside v1, and the hub's tests moved to it file by file. Then three side by side:
- C5, in `crates/cli` without its TUI: the verbs, `--json`, exit codes, `mcp`.
- C4's `HubState` and the TUI on it, and then C7, the app. Its last commit takes v1 out of the hub, the protos and
  the tests, and answers a v1 call with "update the app". It waits for C5.
- C8, in the hub's `labels.rs` and the admin page: its ADR, who set each label, rules by home and remote, the view.

*For steps 6 and 7, from the TUI's asking for projects* (the owner, 2026-12-25), which does without: a list of the projects
there are (today the keys of `Stats` by `label:project` over all time, which leaves out a project whose sessions had no
answer); the sessions of a folder, for its likely project (today the last 200 of all are read); labels set on several
sessions in one call (today one a session); an ended session's new labels told to a `Watch` (v2's filter begins with live
ones, and a client shows ended ones too); and a fork given labels of its own.

*Later, for v2's `SetDraft`*: it carries the hub's time of the draft that the client wrote from, and the hub refuses one from before
a prompt emptied it. Until then a late save shows a sent prompt on other clients up to the writer's next save (ADR-0089).

D3 needs of the node what [[EXP-20261225-4b44z6]] and [[EXP-20261225-fwr5vj]] found missing: it is step 2 of phase D's order.

### Phase D: identity
Goal: section 5.

1. ADRs (proposed): invites and the local socket, with what the node answers while the hub
   is away and how the first credential is made (amends 0004, 0082, 0085, 0064); apps and sessions
   as principals (amends 0080, 0081, 0094).
2. Invites at the hub (the `enrolments` store generalised), `saarthi-hub invite` on the hub's
   own socket for the first credential, `Redeem`, `saarthi invite` and
   `saarthi join`, the admin page's invite buttons, the phone's QR on the new link.
3. The node's local socket and the machine's client credential; the CLI's route order (socket,
   then `hub`, then the agent). The socket on every sandboxed profile's deny list, with a test
   from inside a seatbelt session. `LocalControl` and the socket's router (5.7), with a test in
   the hub's suite: the hub stopped, a session started on the machine's own login, a request
   held and allowed, a turn awaited, all over the socket; the hub started again, and the
   session there under the same id with its whole conversation; and a second test that asks
   the hub and `LocalControl` for one session and compares the fields the node fills.
4. `App` and `Session` principals in the schema and the live set; grants; `sa_` credentials;
   the default policies for both; `Session.can` and `Request.can` computed per caller.
5. Sessions' own sockets and `SAARTHI_SOCKET` (needs phase F's per-session directory for
   sandboxes; host sessions first).
6. The embedded node on an app credential; `Node::start` returning its id and client;
   `machine.rs` behind `daemon`; a cleared environment for host spawns (defect 6); the
   node's own `token_file` in place of the profile's, served by its proxy to any session when
   the hub is away or when a start names `local` (1.5, 5.7).
7. Multi-person: items 23, 24, 25; sharing; entity removal; the auth layer.
   The owner's name (5.8): `--owner`, the rename at start with its test (a hub with a passkey,
   a stored policy naming the owner and a revoked token, restarted as `ank`), and `owner =
   "ank"` in neusis.
8. Modules and guide: the node module on a joined state directory or an `identityFile`; the hub module's
   bootstrap options; *Adding a machine*, *Adding an app*, *Adding a person* rewritten, and a short
   *When the hub is away* saying what works and what needs it.

Done when: a new machine is added with `saarthi invite machine` and `saarthi join`, and
`saarthi ls` works there with no file written by hand; an app with an app credential is
refused a terminal and sees only its own sessions (the phase PHS-20261126-f3e51h's own
criterion, at last); a second person, onboarded, sees their node and nothing else; with the hub stopped,
`saarthi start`, `send`, `allow` and `show` work on a machine with its own login, and the
session is in the hub's record once it is back.

**The order to build D2 to D8 in, beside C3 to C8** (D1, 2026-12-25). Each line is a commit or a few that leave the suite green.

*Now, beside C3*, which is in `crates/client` and the hub's tests:
1. D7's layer, taken forward: who calls is found once, in a layer, and `Authz` asks a chain of one. No change of behaviour. It touches
   every function of `crates/hub/src/control`, so nothing else of the hub's is built beside it.
2. What the node lacks for its socket ([[EXP-20261225-fwr5vj]]), node, hub and protos: `Cursor.turn`; requests and their ends as facts
   while the hub is away; a command's id from the caller and its `request_id`, and the session in its answer; the outbox's second
   reader and turns' ends kept; the link's state. The first and the third change what C3 is written against: they come first, in a day.
3. D2 without its screens: the store, `Invited`, `Redeem`, the hub's own socket, `identity.toml` and `identityFile`, `saarthi invite`
   and `join` as files of their own in `crates/cli`. With them the default policy that holds a machine's client to no admin call and
   no invite: `saarthi invite` is for an admin's own credential, the hub's socket and, with 8, the page.

*After C3*:
4. D3, the socket while the link is up, with its directory denied to every sandbox, and the route in C3's `connect()`, and a test
   that an admin call on it is refused. **C5 before
   or beside it, and closed after it**, since C5's example needs no configuration only then.
5. D3, `LocalControl` and the change of sides, with the two tests of item 3. In `crates/node` alone, so beside C5, C4 and C8.
6. D4. In the hub, so not beside C8, and **before it**: C8 keeps who set a label, and an app is one of the three.
7. D5 for sessions on the host, then D6. In the node.

*After C7 and C8*, and after they are drawn:
8. D2's screens: the page's, on what C8 left of it, and the app's *join*, on C7's core. C7 leaves *Add a hub* as it is, to be made once.
9. The rest of D7: lists narrowed, sharing, entities removed, and the owner's name last, as each table before it may add a column to rename.
   With it what goes by a name that can be used twice (found on 2026-12-26, building the invites):
   - a machine or a client handed on to another person. Since then a name that was another's is refused, as what a client launched,
     and what a machine has on the record, is its person's by that name; so under its old name it can go to nobody else.
   - a person's name after they were offboarded. Whoever is onboarded under it has their sessions, labels and quotas, which is meant for
     one who comes back and wrong for a namesake: onboarding such a name has to ask which it is.
   - an app and a session as principals (D4): by an id that is never given twice, and the name beside it to be read.
10. D8, whose module options 3 brings and which writes the three pages of the guide; ADR-0110's table is for them.

**What the screens have to say.** None is drawn. Each needs a round of `docs/design` first.

| Screen | Says | Asks |
|---|---|---|
| The hub's page: *Invite* (from *People*, *Clients*, *Nodes*, *Apps*) | the four kinds, each in a line; for whom; that it is good for ten minutes and once | the kind, the person, a name; for an app its grant; whether the tailnet's key goes in, with the word that it outlives the invite |
| The hub's page: the invite made | the QR, the link to copy, a clock that runs down, `saarthi join` for a machine, which asks for the link; then **who took it**: name, address, when | withdraw; another |
| The hub's page: a phone's pairing | the same, from one button *Pair a phone* at *Clients*, two taps from signing in | nothing but the name |
| The hub's page: invites | the open ones, and the last that were used, by whom made | withdraw |
| The hub's page: an app | its grant in words, what its owner has lost of it, its sessions and its node, its last call; that the profile `host` is the machine's user | change the grant; revoke |
| The hub's page: revoking | what it opens, what goes on without it, **what it had invited** | revoke these too |
| The app: *join* (from the camera's link, or pasted) | the hub's name and address, as whom, that it gets a credential of its own; then that it is in; that the invite was used, or is over; that the hub is not reached, which spends nothing | a name for the phone; yes or no |
| A machine's own page (the app, the hub's page) | what it is and whose; its two credentials with their last use; what it runs on by itself (a token, a login, neither) and until when; since when the hub is without it; a new identity that waits for its first use | revoke the socket's, or both; a new identity; share it with a person (D7) |
| The terminal: `saarthi join` | the hub, as whom, this machine's name, where it is kept; that the node has it | yes or no |
| The terminal UI and `saarthi ls` | one line, *hub away: this machine only*, or *the hub refuses this machine*; what of a refused call needs the hub | |
| A session (all clients) | that a session started it, and which; those it started; that a request comes from one that another started | |
| The app and the terminal UI, a session's account | *this machine's token* or *this machine's login*; that the move to the login ends the session first | |

### Phase E: Pi, then ACP
Goal: two more implementations of the trait, proving it.

1. **EXP-E1** (Pi end to end, before any adapter code): with `pi --mode rpc` in a scratch
   directory and a provider key the owner supplies, a script that prompts, steers, aborts,
   resumes by session id, reads `get_session_stats`, and loads a gate extension that calls
   `ctx.ui.confirm` on `tool_call`. *Predict* (from Pi 1.11.0's docs [W], untried here): every
   command answers as documented; `agent_settled`, not `agent_end`, is the turn's end; the
   gate arrives as `extension_ui_request` and a refusal reaches the model as the block's
   reason; a hand-started TUI session can be followed from its JSONL file but not gated.
   *Success*: all but the last, which only decides whether `observer()` is `Some`. Record the
   real event shapes in the run.
2. **EXP-E2** (accounts for other providers): can Pi be pointed at the node's proxy (a
   provider `baseUrl` on loopback or a unix socket) with a dummy key, so the hub's relay holds
   the real one? *Predict*: yes over loopback TCP with a per-session path secret; no unix
   socket. Tried on the host and from inside a seatbelt session, where loopback is closed
   today: if only loopback works, Pi runs on the host only until phase F's proxy gives a
   sandbox a way to it, and E's done-when is met on the host. If no route works at all, Pi
   sessions hold a key from the node's environment and the account model says so plainly.
3. ADR (proposed): accounts by provider (amends 0039, 0051, 0079, 0093).
4. Providers on the accounts table; the relay per provider; `ListModels` per provider.
5. `harness/pi`: the launcher, the RPC driver, the facts mapper, the gate extension (a small
   TypeScript file the node writes into the session's Pi directory), usage from
   `get_session_stats`, restore from the session tree. First, a gate asked in a harness's stream has to
   end with its session: when the process exits the spawner clears answers, accounts and questions, but
   not what `Pending` holds, so the phone shows the request for up to nine minutes more and an *Allow* is
   answered ok and reaches nobody (T29 of [[REV-20261224-fyf1kz]]). `release_session` beside `finish` in
   the spawner's exit task, tested on the second harness of `node/tests/harness.rs`. Claude Code's end
   with their hook's connection.
6. **EXP-E3** (ACP against two real agents, for example Gemini CLI and Codex through its
   adapter, before the driver): which calls each supports. *Predict*: both do `initialize`,
   `session/new`, `session/prompt`, updates, cancel and permission requests; neither reports
   quotas; at most one can load an earlier session. *Success*: the table of caps per agent.
   An agent with no permission requests is offered only where a profile says its sessions
   need none. A call the trait has no place for goes back to 3.1 before item 7.
7. `harness/acp`: a generic driver for an ACP agent started as a subprocess (`initialize`,
   `session/new`, `session/prompt`, `session/update` as item upserts, permission requests as
   gates, `session/cancel`); the agent's command comes from the node's config. Target the
   protocol version the wanted agents speak, v1 unless EXP-E3 finds otherwise. Reduced caps:
   no observation, no quotas, resume only where the agent offers it.
8. Clients: nothing but what `Caps` already drives; a harness picker on *New session* where a
   node offers more than one.

Done when: from the phone, a Pi session and an ACP session are started on ghost001, a tool
call is held and allowed, a turn is interrupted and the reply is read; usage shows for Pi,
and for ACP whatever its agent reports, nothing where it reports none; a search for the
harness ids in `crates/core`, `crates/cli`, `crates/client` and `android/` finds none (the
names shown come from `Session.harness` and the node's list).

### Phase F: confinement
Goal: section 6.

1. **EXP-F1** (the holder socket): from inside a seatbelt session under today's profile, can a
   process connect to the shell holder's socket and to another session's API socket?
   *Predict* yes to both. Whatever the result, both go on the deny list; the result sets how
   the guide words the risk before the fix ships. In the same run: does a command hook's
   shell see the session's environment, so a settings file shared by a profile can name a
   socket per session (`$SAARTHI_HOOK_SOCK`, 6.4)? *Predict* yes; if not, the hook socket
   stays one per profile and the node refuses, on it, any session id that is not that
   profile's.
2. **EXP-F2** (Linux backend): `bwrap` directly against mxc's bubblewrap backend, on ghost001:
   a stream-json turn with stdin control, hooks over a unix socket, `nix develop`, git; the
   owner's home, keys and other sessions' sockets refused; the tool process groups killed.
   *Predict*: both work; direct `bwrap` needs about 150 lines and no new dependency. *Success*
   decides the backend.
3. **EXP-F3** (closed egress on Linux): a namespace whose only device is a TUN served by
   sandhi's `tun` and `dns` with an internet backend and a three-host allowlist. *Predict*: a
   turn completes with the provider API on the list; `curl` to a listed host works with its
   real certificate; an unlisted host fails to resolve; a raw IP dial is reset. What breaks
   (`nix`'s substituters, git over ssh) is the result that shapes the default lists. A
   second arm, which needs nothing of sandhi but its rules: the same namespace with only its
   loopback, the node's proxy socket bound in, and a forwarder inside from a loopback port
   to it. *Predict*: a turn completes and `curl`, `cargo` and git over https work through
   it; what ignores proxies fails. If the TUN arm cannot run for want of sandhi's parts, the
   second arm decides whether Linux gets `allowlist` now or only `open` and `none`.
4. **EXP-F4** (closed egress on macOS): seatbelt with egress denied but for the node's proxy;
   which of claude, git over https, git over ssh with a `ProxyCommand`, `nix`, `cargo`, `npm`
   and `uv` honour it. *Predict*: all but git over ssh honour the proxy variables; `nix`
   fetches through its daemon, outside the sandbox, and is not bound by it. *Success*: the
   table. If claude itself does not honour the proxy, its API already goes by its own socket
   and the allowlist still holds for the rest; a tool that ignores the proxy is named in the
   guide as not working under `allowlist` on macOS.
5. **EXP-F5** (a config directory per session): does history, resume in place and resume
   elsewhere still work when each sandboxed session has its own harness config directory
   indexed by the node? *Predict*: yes for all three, the node's index costing under 100 ms
   at a thousand session directories. *Success*: the three flows pass the hub's tests with
   the directories apart. If one does not, the config directory stays one per profile and
   the guide says a profile's sessions can read each other's transcripts. Decides 6.4's
   first bullet.
6. ADR (proposed): confinement as three properties, the trait, egress by rules (supersedes
   0017, amends 0038, 0050).
7. `containment/` with the trait, `host`, `seatbelt`, `bubblewrap`; a fork into a profile,
   which the one start path of 3.4 gives, with its test; profiles gaining `network`
   and its entries; per-session directories; a hook socket per sandboxed session; the socket
   registry for the deny list (the machine's own socket is already on it, from D3).
8. `egress/`: the internet backend, the rules, the proxy path on macOS, on Linux the path
   EXP-F3 leaves (the TUN, the forwarder to the proxy, or neither yet; Appendix F), refusals
   as session notices, `saarthi why`.
9. Modules and guide: profiles for the Linux nodes in neusis (edits only); the threat model
   paragraph; an audit period on the fleet before enforcement, with its date in the phase.

Done when: a session started from the phone on ghost001 under a sandboxed profile cannot read
`~/.ssh`, completes a turn, and, under `allowlist`, cannot reach an unlisted host and shows
its refusals on its screen; the same on rogue. If EXP-F3 left Linux no `allowlist` yet, the
egress half is met on rogue alone and the phase says so when it closes.

## 11. Phase G: the design system (a parallel session)

Goal: section 8. The session's brief is this section and Appendix C.

1. **Ground**: an ADR (proposed) for one token source and its generator; then the token file
   seeded with today's `Flame` values and the generator with its four outputs and drift
   check. No pixel changes. Needs `crates/xtask`, which A4 makes.
2. **The one accent** (not a choice, a bug against ADR-0068): the TUI, the admin page, the
   guide and the launcher icon read the generated tokens. The one vocabulary and the one set
   of formatters are C4's; the surfaces take them when it lands.
3. **Show before choosing** (the owner, 0.2). Build a gallery the owner can open: the same
   four app screens (the Agents inbox, a session with a question docked, the model sheet,
   Machines), the TUI's Agents tab and a session, and the admin overview, each rendered in
   three candidate bases from three token files:
   - Material 3's skeleton with 12-step colour scales built the Radix way and a named
     terminal palette;
   - GitHub Primer's functional tokens mapped into Material roles;
   - a palette lineage (Flexoki or Catppuccin) extended upward.
   Real screens, not swatches: Compose previews or emulator screenshots for the app, a
   recorded terminal for the TUI, the page itself for the web, side by side, with the type
   candidates (JetBrains Mono today; Commit Mono, Geist Mono, IBM Plex Mono, Monaspace are all
   OFL) and two motion samples. Shown and iterated in the Paper app on rogue (0.2), over its MCP server.
4. **The interview**, after the owner has looked: Appendix C.4's questions, in rounds. Its
   output is an ADR (the system's base, palette with names, type, mark, motion, voice) and a
   one-page story.
5. **Components**: Appendix C.2's list into `:ui`; `Session.kt` (2,403 lines, 30 composables)
   split into `session/{Screen, Conversation, Rows, ToolCall, PromptBar, Shells, About}.kt`.
6. **The Material-generation screens** restyled: History, Stats, Tokens, Health, Settings,
   NewSession, Notebooks, KeyBar.
7. **The TUI**: `theme.rs` with semantic styles over the generated `tokens.rs`; one selection idiom (six today); one prompt
   mark; `NO_COLOR`, 256 and 16-colour fallbacks; a key bar and header that prioritise under
   80 columns.
8. **Web**: the admin page and the guide on `tokens.css`, a favicon and the mark, fonts served
   locally.
9. **Motion and touch**: Appendix C.3; 48 dp targets; content descriptions; the contrast
   failures fixed.
10. **Identity**: one mark on the icon, the TUI header, the admin tile, the guide and the
    README; the tagline in About and on the sign-in page.
11. **A sweep**, once phase E is in: every view the main line added since item 5 (Projects,
    invites and sharing on the admin page, the harness picker, a sandbox's refusals) on the
    components and tokens.

Done when: a flake check proves no surface defines a colour outside the generated files; a
grep finds no `Color(0x` outside `Tokens.kt` and no `Color::` outside `tokens.rs`; the owner has
accepted the ADR.

## 12. Phase H: release

Goal: a tag makes a release.

1. **EXP-H1** (portable Linux binaries): do `saarthi-hub` and `saarthi-node` build static
   against musl through `pkgsStatic` with the Go c-archive and libghostty-vt, start a tailnet,
   and run on Debian 12 and Alpine? *Predict*: the hub yes; the node's libghostty link is the
   risk. *Fallback*: `nix bundle`, or glibc binaries with the oldest glibc CI can reach.
2. `release.yml` on a `v*` tag pushed on the bump commit:
   - `plan`: the tag equals the workspace version and the app's; notes from conventional
     commits with git-cliff, skipping `docs(notes)` and the bump itself;
   - `build`, a matrix of Linux x86_64, Linux arm64 and macOS arm64, each on its own runner
     (no cross-building the cgo archive): the three binaries, a smoke test outside Nix
     (`--version`, a hub and node started against each other), a tarball;
   - `android`: a lean SDK shell without the emulator, `assembleRelease`, signed, `apksigner
     verify`;
   - `publish`: `SHA256SUMS`, build attestations, `gh release create`.
3. The APK's key: generated once by the owner, the master in agenix with an offline copy; CI
   reads it from a protected GitHub environment restricted to tags. A release build type and
   `signingConfig` in Gradle; dependency locking and verification metadata (Gradle itself
   stays the flake's). The first signed build needs one uninstall on the phone, since the debug key
   differs.
4. macOS: binaries signed ad hoc and checked with `otool -L` for store paths; the guide says
   to install with `curl | tar` (no quarantine flag) and that a stable identity, which the
   node's Local Network grant needs, is still neusis's re-signing.
5. A `THIRD-PARTY-NOTICES` file generated for the binaries (libtailscale, ghostty and the
   crates carry notices that must travel), though saarthi itself has no licence yet.
6. The hub's `admin` (webauthn-rs, openssl, axum-server) behind a default-on cargo feature,
   so a static build can leave openssl out if EXP-H1 needs it.
7. The guide's *Install* page: Nix, the tarballs, the APK through Obtainium.
8. `buf breaking` against the previous tag in CI, from the cut-over's tag on.
9. ADR (proposed), before item 2: releases (the tag and what it must equal, what is attached,
   who holds the APK's key and where, how `versionCode` is derived).

Done when: pushing a tag produces three tarballs and an APK that install and run on a machine
without Nix and on the phone.

## 13. What ships when, and the cut-over

What breaks is B, C and D: the events, the API, identity, and with them every flag, module
option and config file that changes its name or shape (`claude_token` to `account`, the
hub's bootstrap, the node's identity, `ctl.toml`). They ship as one release, 0.30.0, and that
is the cut-over. Around it:

- **A** ships before, by itself (phase A's goal).
- **H** needs only A4 and may be built any time after A; the first tagged release can be A's.
- **E and F** only add: providers on the accounts the cut-over already named, harnesses,
  `network` on a profile, a backend. Neither renames nor removes an option; where a design
  would (a `host` profile's unused fields, 6.2), it honours what is there. They ship as they
  land, in that order.
- **G** lands when it is ready, before or after.
- **One thing breaks a second time, on purpose**: the hub's `--node-tokens` and
  `--client-tokens` are still read by 0.30.0, so no machine is locked out while it moves, and
  go in the release after. The owner allowed one cut-over and agreed to this second half of
  it on 2026-12-24 (0.2).

**Decided by the owner on 2026-12-25: the cut-over comes soon, as 0.30.0 without phase D**, for what is on main by then: the record of
facts, control v2 beside v1, the app, the hub's page and the TUI in the design, agents within a session, projects, and
confinement if F7 has landed. D is a second and smaller step later, by migrations that go forward, as 0001 of the new record is
edited in place for the last time before this release. The app and the CLI may stay on control v1, which the new hub serves. Until then:

1. What still changes the new record or node v2, so that no release has to change it again soon: the readings of each
   account's windows kept over time, the first words of an agent's report, and in the relay's request the session it is of
   (for the quotas). 2. The app's eighth round and F7 on main. 3. A review of the whole difference to 0.29.4 by somebody who has not
   seen it, for the move and a day of use. 4. The move on a fresh copy of the live record, and the rehearsal with one machine,
   both below. 5. **yajna**: its lessons' teachers
   are started through `saarthi-client` at f4aa6801 (control v1). A hub of 0.30 still starts them, but a session's id is no longer
   Claude Code's, which the lesson's page has, and `StreamSession` gives facts and no transcript lines; so yajna loses a teacher once it
   has attached. It needs a release on 0.30's client, ready on the same evening; the owner has a handoff for it. The node
   `yajna-node-rogue` that the hub lists is an experiment's. nitya's spike uses the crates too and may wait. 6. The runbook for the owner's own fleet: which lines of rebelfleet change, in which order
   the machines go, what to look at after each, and the way back. 7. The protos' baseline moved to 0.30.0 after its tag.

Before the cut-over, on a copy:

1. A copy of the live hub's database on ghost001, beside the running hub, taken through every
   migration of B to D (the v1 log to records and facts, session ids, where labels came
   from, the one accounts table, the owner's name), with EXP-B1's comparison on it.
2. A rehearsal with one real node, kept clear of the live one by two of Appendix E's
   lessons (two processes on one tsnet state displace each other; only one node may watch a
   Claude config directory): a scratch node on rogue in a state directory of its own, given
   copies of the live node's saved outbox and `transcripts-acked.json` (the marks are by
   file path, so their paths are moved to the copies') and **not** its tailnet state or
   lock; reaching the copied hub over plain TCP; watching a copy of a few
   project directories of `~/.claude`, never the directory itself; on its own hook port and
   sockets, which a state directory of its own gives it. It is started on today's release,
   then taken through its own upgrade (below), with one session resumed and one forked
   after it.

The cut-over itself is one sitting, at a quiet hour, since **the new hub does not speak node
v1**: a node not yet upgraded is cut off until it is, and loses nothing by it (it buffers,
and resends from its marks).

3. The owner moves neusis to the release (the edits prepared, the owner commits and
   rebuilds): the hub first, `migrate-v1` as a step before its start, the old database kept.
4. Then each node. What a node does at its first start on 0.30.0:
   - reads its saved outbox of v1 events through the harness crate into facts and records,
     so nothing unacknowledged is dropped; keeps `transcripts-acked.json` as it is (it is by
     file);
   - registers on its old token (5.2) and learns its sessions' ids from the hub (section 4,
     rule 1);
   - re-sends the requests it still holds, as any restart does.

   Sessions across it: a spawned session ends with its node, as at any restart today, which
   is why the hour is quiet; a session at a terminal runs on, its hooks unchanged (they are
   Claude Code's), and is found again from the registry.
5. Each machine given its identity (`saarthi invite machine --identity` into agenix; `saarthi
   join` for one outside the fleet), at the owner's pace; the old token works meanwhile.
6. The phone: that release's APK (signed, once H is done), paired by QR.
7. yajna on the new `saarthi-client` (an ask, Appendix F).
8. A day of use; then the old secrets are deleted from agenix and the token files' removal
   is released.

Rolling back, before step 8: pin neusis to the release before, restore the hub's kept
database. The nodes' state directories stay as they are: 0.29.4 goes on from what 0.30 left there
([[RUN-20261226-009psm]], and the review of 2026-12-26), so no node makes a copy, as this plan had it. The old tokens are still in place. A
machine that has joined loses nothing by it, since joining adds a credential and removes
none.

## 14. Optional phase I: sandhi as the network layer

Only if wanted after F. **EXP-I1**: tonic served on and dialled through `sandhi::Node` (as a
library, tailnet backend), with the caller's identity available to the hub's auth layer, on
macOS, Linux and Android; then the same over an iroh backend. *Predict*: it works on macOS
and Linux, as sandhi's streams are what saarthi's tailnet glue already wraps; Android is
unknown, since sandhi left its parts out. *Success*: the hub's tailnet tests pass unchanged
on all three. If it does: hub and node take `sandhi` in place of the tailnet glue, the
hub's listener is decided by sandhi's router, and a registered network identity can stand in
for a credential on that listener. `saarthi agent` stays for the machine without a node, since
a library cannot share one identity between two processes (ADR-0085's finding).

---

# Appendices

## A. Refactors by crate

Each line is a commit-sized change with no behaviour change unless it says so. Sizes are the
sub-reviews' estimates.

### A.1 node
| Change | Files | Lines | Phase |
|---|---|---|---|
| Commands off the link's select loop, answers through `urgent` | `link.rs` | −25 | A |
| `SessionControl` in place of `act`'s ladders (226-line function, about 40 arms) | `link`, `spawner`, `wrapper`, `prompt` | −80 | B |
| Stream-json codec out of `spawner.rs`; the file split in four | `spawner.rs` (1,613) | 0 | B |
| One `hub_client`, injected; one `authed()`; one stream dialer | `claude_api`, `link`, `wrapper`, `services`, `terminal`, `exec` | −100 | B |
| `Pending` returns `Decision` | `pending`, `hooks`, `questions` | −30 | B |
| No outbox send under the `entries` lock; one mode field; one `PermissionMode` | `sessions`, `spawner`, `link` | −40 | B |
| `bind_private()`, one `SOCKET_PATH_MAX` (two today, one a literal) | six files | −50 | B |
| One JSONL helper for six readers and the `"uuid":"` substring scans | `transcript`, `sessions`, `dialog`, `tasks`, `spawner` | −60 | B |
| `Node::start` (245 lines) into a shared build and `machine.rs` | `node.rs`, `lib.rs` | 0 | D |
| `token_file` from the profile to the node, one `Direct` route for every session (1.5, 5.7) | `claude_api`, `containment` | 0 | after 0.31, when it is missed |

### A.2 hub
| Change | Files | Lines | Phase |
|---|---|---|---|
| `Hub::build(Config)`; four hand-copies and seven `start_*` variants go | `main`, `lib`, `tests/common` | −200 | B |
| Authentication once, in a layer, with the activity layer | `activity`, both services | −150 | D |
| One tunnel for services, terminal and exec | `services`, `terminal`, `exec`, `live` | 520 → 220 | C |
| Facts at ingest; two triggers and 14 payload reads go | `db`, `search`, `stats`, `notify`, `keep`, migrations | −300 | B |
| First prompt, last reply and usage on `sessions` at ingest (ends the N+1s) | `db`, `control_service` | 0 | B |
| One `accounts` table and loader | `claude_tokens`, `people`, `tokens` | −200 | C |
| `control_service.rs` (1,458) by concern; one account-and-model resolver | hub `src/` | −150 | C |
| `db.pool` private; SQL out of `admin`, `people`, `activity`; one error mapper | 9 files | 0 | C |
| Cedar: `App`, `Session`, grants, sharing; entity removal; narrowing by query | `authz/` | + | D |
| `admin` (webauthn-rs, openssl, axum-server) behind a default-on feature | `Cargo.toml`, `admin/` | 0 | H |

### A.3 cli, core, android
| Change | Files | Lines | Phase |
|---|---|---|---|
| `HubState` in the core for both clients | `core`, `tui/mod.rs`, `tui/state.rs`, `Connection.kt` | −330 | C |
| TUI actions through the core; `mod.rs::call` and two channels go | `tui/mod.rs` | −180 | C |
| Typed helpers in the client; three `report`/`outcome` copies go | `client`, `ctl`, `core` | −150 | C |
| `core::format` exported; 16 formatter copies go | core, `ctl`, `view`, Kotlin | −120 | C |
| `core::vocabulary`: modes, efforts, tool kinds, state words; five mode tables go | core, `state.rs`, Kotlin | −80 | C |
| `state.rs` (3,179) by mode, one `TextInput` | `tui/state/` | 0 | C |
| `view.rs` (1,790) by tab and overlay; `overlay` is 376 lines | `tui/view/` | 0 | C |
| `core/lib.rs` (1,854, four fifths facade) split; dead FFI exports removed | `core/src/` | −60 | C |
| `Session.kt` (2,403) split; twelve composables to `:ui` | `android/agents`, `android/ui` | 0 | G |
| The demo and the notebook JSON parsing out of the shared core into the app's module | `core/lib.rs` | 0 | C |

### A.4 The trait against four harnesses [W]
| | Claude Code | Pi | Codex | ACP agent |
|---|---|---|---|---|
| Drive | `claude -p` stream-json, control requests | `pi --mode rpc`, JSONL commands | `codex app-server`, JSON-RPC | JSON-RPC over stdio |
| Gate | PermissionRequest hook | extension → `extension_ui_request` | server request `…/requestApproval` | `session/request_permission` |
| Turn end | `result` line; Stop hook | `agent_settled` | turn completion notification | `state_update` (v2), prompt response (v1) |
| Usage, limits | `rate_limit_event`, relay headers | `get_session_stats`; no quotas | `account/rateLimits/read` | not in the protocol yet |
| Observe a hand-started session | hooks, registry, transcript | session JSONL; an extension, untested | rejoin a thread on its app-server | no |
| Records | `~/.claude/projects` JSONL | `~/.pi/agent/sessions` JSONL tree | rollouts under `~/.codex` | none |

## B. `docs/architecture.md`, the outline to rewrite to

1. What it is and its scope today (the layering rule of section 2).
2. Topology and trust: hub, the two kinds of node, clients, apps, sessions as callers.
3. A session's life by launch kind (bare, wrapped, spawned, sandboxed, embedded): one
   capability table.
4. The harness seam: the trait, events v2, and one subsection per harness with everything
   specific to it.
5. Accounts and the API relay.
6. Identity and authorization as built.
7. The hub's data, generated from the migrations.
8. Relays: services, terminal, exec, notifications.
9. Clients and the shared core.
10. Confinement as built, with its threat model.
11. Network.
12. Deployment: the modules, releases.
13. Known gaps.

Present tense, no phase or item numbers, no "built so far". History stays in the notebook.

## C. Design

### C.1 Tokens, sized to what the code uses
- **Colour roles (18)**: `bg`, `surface-0` to `surface-3`, `line`, `line-strong`, `text`,
  `text-soft`, `text-dim`, `accent`, `accent-core`, `on-accent`, `attention` (what needs the
  owner, and nothing else), `ok`, `bad`, `code-bg`, `selection`, and a hue per tab of the app
  (ADR-0068's workspaces: agents, yajna, machines, nitya). Tints
  at three fixed alphas (0.08, 0.14, 0.45) in place of 17. Each role has a hex and an ANSI-16
  fallback.
- **Type**: sans `title` 16/600, `body` 16, `body-s` 14, `caption` 12; mono `mono-title` 15,
  `mono-body` 13, `mono-meta` 11.5, `mono-label` 11 (from twelve sizes today). Weights 400,
  500, 600. The app sets no `Typography` today.
- **Space**: 2, 4, 6, 8, 12, 16, 24, 32; gutter 16, row 10, card 14/12.
- **Radii**: 4 (tags, rows), 6 (controls, cards), 12 (sheets, dialogs); nine are in use.
- **Motion**: `fast` 120 ms, `base` 200 ms, `slow` 320 ms; Material 3's standard springs
  (spatial 0.9/700, effects 1.0/1600) for the app; spinner frame 100 ms; pulse 900 ms.
- **Not shared with the TUI**: radii, dp, elevation, alpha, fonts, easing. It takes the colour
  roles, the glyphs, the words and the spinner frames.

### C.2 The punch list, with where
**P0, visible today**
1. One accent: `crates/cli/src/tui/view.rs:19` and its comment; `crates/hub/src/admin/app.css:8`,
   `:29`; `docs/guide/theme/saarthi.css` (`--links`, `--sidebar-active`);
   `android/app/src/main/res/values/colors.xml:3`.
2. One state vocabulary and one duration formatter, in the core: `History.kt:305-323`,
   `Session.kt:267`, `:1785`, `Ui.kt:65`, `:103`, `view.rs:126`, `:175`, `:240`, `:508`, `:1464`,
   `Push.kt:42-44`.
3. Off-palette colours: `Session.kt:1778-1780` (a second green and red), `Terminal.kt:558`
   (`#1E1E1E`), `Boot.kt:210-216` (a third set).
4. Small breaks: the quote bar (`Markdown.kt:75`, defect 11, fixed in phase A and listed
   here only for the audit); the doubled title (`Pending.kt:72-77`);
   "1-4 tabs" where there are five (`view.rs:824-825`); "saarthi node" against "saarthi-node"
   and "nodes" against "machines" (`Home.kt:183`, `Machines.kt:95`); no snackbar host on
   Machines, Terminal and Changes, so messages surface late.
5. Contrast under 4.5: `LineStrong` used as text (1.8; `Ui.kt:181`, `Filter.kt:282`); dim at
   0.7 alpha (3.7; `Session.kt:877`, `:1015`, `Workspaces.kt:127`); the disabled send icon
   (2.8); the admin page's dark danger button (2.5; `app.css:84`).
6. Pill buttons in a 4 to 6 px app (`Pending.kt:146`, `:242`, `NewSession.kt:139`,
   `Settings.kt:498`, `Notebooks.kt:204`); text-field radii of 6, 12, 16 and default.

**P1, components** (each built several ways today)
| Component | Variants found |
|---|---|
| Primary action | `ActionButton`; Material `Button` in five files; `CardButton`; a square `RoundButton`; `[ Retry ]` |
| Chip or tag | `Tag`, `FilterChip`, `SuggestionChip`, `NetTag`, `KeepAwake`, "take ⇥", the photo tag, settings tabs |
| Session row | Home's terminal row; History's card; the switcher's row |
| Section rule | `SectionTitle`; two hand copies in `Pending.kt`; a local `rule()` in `Session.kt` |
| Radio | `◉/○`; `●/○` (which collides with the status dot); Material's |
| Sheet | three container colours, five heading styles |
| Full-screen dialog | built four times |
| Loading | a braille spinner on Home only; linear bars at ten sites; circles; "Loading…"; "…" |
| Card | Material's; two hand-drawn; a `Surface` |

Also: mixed casing (lowercase mono against Title Case sans, sometimes in one card); root
screens use the prompt line while every sub-screen uses a Material top bar; the session
subtitle joins six facts into one ellipsised line that cuts context, tokens and cost; list
padding and item gaps differ screen to screen; 73 Material icons mixed with a dozen text
glyphs; touch targets of 20 to 36 dp (`Session.kt:1559`, `:1674`, `:1678`, `Ui.kt:274`, `:334`,
`Filter.kt:96`); 11 of 73 icons with no description; 5 MB of Nerd fonts used only by the
terminal canvas.

**TUI**: six selection idioms; `❯` in the transcript and `> ` in the input; a key bar that
clips instead of prioritising; no layout under 80 columns; a truecolor accent with no
fallback and no `NO_COLOR`.

**Admin and guide**: no transitions at all on the admin page; a letter "s" for a mark; five
radii; the guide light by default for a dark product, fonts from Google.

### C.3 What should move, and does not
Screen changes and Settings (a hard cut today; the `when` in `MainActivity.kt:363` also loses
scroll and filter state, so add a saveable state holder with the transition); the tab
underline; a turn folding and a tool call opening; list rows entering, leaving and changing
section; pending cards arriving; the workspace bar leaving with the keyboard; following new
output (a hard `scrollToItem`); meters, the mic ring, effort bars. Haptics exist once (the
mic): add them for allow, deny, send, stop and kill, and only to confirm an outcome.
Streamed text arrives in chunks with a short fade, and the list follows only while the reader
is at the bottom.

### C.4 The interview, after the gallery
1. In a sentence, what does a charioteer do that a driver does not?
2. Which moment of the scene is saarthi: the pause before battle, the counsel, or the ride?
3. Who is Arjuna here: you, or the agent?
4. Where did the blue flame come from, and what must it never be mistaken for?
5. Which hour and place does the dark background evoke?
6. Does neelpankh share this blue? Should the sibling projects share a palette, or be visibly
   related?
7. Three objects you own whose finish you would copy.
8. Three apps you admire and one that tires you, and why.
9. Should colours carry Sanskrit names? Devanagari anywhere, or Latin only?
10. What does the boot log say about the product, and what would be lost without it?
11. When an agent succeeds, how loud is the celebration?
12. When an agent fails or needs you: an alarm, a nudge or a report?
13. How does saarthi speak: second person, terse log lines, or a counsellor's sentences?
14. Words it must never use?
15. One motion that should be recognisably saarthi (reins, wheel, flame, cursor)?
16. The mark: literal (the Konark wheel on the icon today, a chariot, reins) or abstract? Must
    it survive at 16 px and in one terminal cell?
17. One typeface everywhere, or mono for what machines say and a sans for what people say?
18. A light theme: a need or a courtesy?
19. Who besides you should feel at home in it?
20. What would make you proud to show the design page to a stranger?

Examples of a system with a story, to show beside the questions: Catppuccin (every colour
named, a written role guide), Kanagawa (a palette from one painting), Flexoki (reasoned from
ink on paper, with an essay), Charm (voice as identity).

## D. The workspace unit, for a layer above saarthi

Not saarthi's (0.2). Recorded because the comparison found it, for yajna or another project.

What the tools that survive converged on [W]: a **task** is a git worktree and a branch; a
setup script makes it runnable and an archive script clears it; a port and a root path are
given per task so several run side by side; gitignored files are copied in by a list; a
private git ref is taken before each of the person's turns, so a turn can be undone; the diff
is the main view, with comments that go back to the agent; a checks view (git state, CI,
todos that block) says whether it can merge; one action opens the pull request, fixes CI and
merges; a task can start from an issue.

What such a layer needs from saarthi, all in Part 2: `Start` with a directory, environment,
system prompt and tool limits; labels to find a task's sessions; typed items and turn ends;
`Ask` to raise its own questions on the phone; the service relay to show its own pages in the
app; `Session.can` so its sessions are not typed into by mistake; a session's own socket so
its agents can start siblings.

## E. Lessons not to relearn

Each cost an experiment. The page is where to read more.

- Hooks given with `--settings` miss SessionStart; put them in the config directory's settings
  file. Command hooks over a unix socket do deliver it. Claude Code 2.1.302 skips HTTP hooks
  for SessionStart (EXP-20261016-rq1401, EXP-20261107-413q82, `notes/README.md`).
- Never copy a refreshing OAuth login into a second store: the first refresh revokes the
  other. Reading it is fine (EXP-20261016-rq1408, RUN-20261017-dssg3d).
- A setup-token is for inference only: no usage endpoint, no profile, no managed settings.
  Usage comes from rate-limit headers (EXP-20261110-g5mht5, EXP-20261124-1pg2cq).
- The usage endpoint answers 429 after about 30 calls in 30 minutes (RUN-20261025-c5xjbh).
- The trust dialog cannot be driven through the PTY; terminal output cannot be parsed for
  state; strip `CLAUDE*` from the environment (EXP-20261016-rq1403).
- A keystroke is queued until the hook returns, so no idle timer is needed; a terminal's
  replies to queries are not keystrokes (ADR-0013, ADR-0023).
- No Stop hook fires for an interrupt or a compaction (EXP-20261025-25f8mm,
  EXP-20261128-rjdjkt).
- `-p` has no AskUserQuestion; a `-p` session's registry entry stays busy, so read idle from
  `result` lines; without a hook a `-p` tool is refused at once; in bypass mode the hook is
  not asked (EXP-20261106-37f79k, EXP-20261106-qt94y4).
- Count usage once per `message.id` (EXP-20261016-rq1402).
- Prompts over the messaging socket arrive as a peer's message of limited trust
  (RUN-20261025-166zqd).
- Seatbelt: allowing loopback allows all inbound; `egress: allow` covers unix sockets too;
  `sun_path` is at most 104 bytes; claude ignores `TMPDIR` (EXP-20261016-rq1407).
- Killing claude leaves its tools' process groups running (EXP-20261107-413q82).
- Only `/v1/messages` follows `ANTHROPIC_BASE_URL` (EXP-20261110-g5mh89).
- Only one node may watch a Claude config directory (EXP-20261126-f3e5v3).
- Two processes on one tsnet state displace each other; a start from saved state returns
  before the netmap arrives (EXP-20261211-j444nn, EXP-20261112-rq8kgc).
- Android: Go builds no c-archive there; netlink is denied; `TS_LOGS_DIR` must be set from
  inside Go (EXP-20261113-1h4ztf).
- A web view's `shouldInterceptRequest` cannot stream and never sees a request's body
  (ADR-0056, ADR-0058).
- Old paths left in transcript lines mislead a resume on another machine
  (EXP-20261214-rkr5d2).
- A multi-select dialog advances with →, not Enter (EXP-20261216-qbhtsh).
- A whole list across UniFFI costs about 150 ms at 5,000 items; keep the view in the core
  (EXP-20261209-gmkec8).
- `touch` inside the working directory needs no approval, so it cannot test permissions
  (EXP-20261019-cqpw0d).

## F. Asks of the other repos

The rule is in 0.1: the agent changes nothing in sandhi, yajna or nitya unless the owner says
so for that piece of work; it writes each ask as a note under `docs/handoffs/` and goes on.
Each ask below says which item waits on it and what happens if it does not come.

**yajna**
- *A session's changes view* (the owner, 0.2). saarthi drops `changes` in A3. Nothing waits:
  until yajna's node offers it through the service relay, the app shows no *Changes* entry.
- *Its four asks of 2026-12-23*, which are saarthi's to do: the generated proto code
  committed (A6); a spawn's own allowed tools and system prompt (C, rule 7); a lesson's
  question on the phone (`Sessions.Ask`, C); a teacher marked and not typed into
  (`Session.can` and the launcher shown, C and D).
- *Its driver on the new SDK.* Phase C's "done when" measures it: with the owner's leave the
  agent ports `learn/driver/saarthi.rs` in yajna's working tree, uncommitted, for the owner
  to take; without it, the same driver is ported as a copy under `spikes/` here and measured
  there. The move itself is step 7 of the cut-over and is yajna's.
- The 1 s wait after idle goes with the turn invariant.
- The workspace unit, Appendix D, if it wants it.

**sandhi**
- *One tailnet crate* (A7, EXP-A1): sandhi's crate takes saarthi's tonic connector and
  Android parts behind cfgs, and its flake exports the libtailscale builds saarthi uses,
  Android's among them. If it does not come in time, phase A closes on saarthi's own crate
  and the move follows.
- *For closed egress on Linux* (EXP-F3, F8): host-name patterns in rule entries; `serve_tun`
  on a descriptor made in another namespace; DNS answered inside the stack. EXP-F3's first
  arm cannot run without the last two. If they do not come, its second arm (a forwarder
  inside the namespace to the node's proxy, 6.3) decides: where it works, phase F ships
  closed egress through the proxy on Linux; where it does not, Linux profiles are `open` or
  `none` until the TUN's parts come.

**neusis** (edits only; the owner tests and commits)
- With phase A: the rc2s2 migration and its assertions removed.
- At the cut-over: the hub's options, with `owner = "ank"`, `account` for `claude_token`, and
  the key it hands out in invites; nodes by `identityFile`; the 19 secrets reduced to the hub's few and one a
  machine;
  the `tailscale cert` timer and the Darwin re-signing stay.
- With phase F: sandbox profiles for the Linux nodes, in audit first.

**nitya**
- Its copy of the tailnet crate goes for the shared one, when sandhi's is; its spike's
  embedded node moves to an app credential after the cut-over. Nothing in saarthi waits on
  either.

## G. What was not verified

- Nothing was built or run for this review. Defects 2, 3, 6's effect, 10, 11, 13, 14, 16
  and 17 are read, not reproduced; 15 was also seen on rogue's disk.
- Everything about Pi, ACP, Codex, Conductor, Paseo and the release tools is from pages fetched
  on 2026-12-24. Pi's RPC surface and its gate through an extension are untried here: EXP-E1
  comes before any adapter code. Whether Claude can be used through Pi on a subscription, and
  how `claude -p` is billed under a subscription for programmatic use, were not confirmed.
- The live hub's database size, and so EXP-B1's timings, are unknown.
- The line estimates are the sub-reviews' and are for ordering, not for promises.
- Whether any stored Cedar policy exists on the live hub was not checked.
- The fork (3.4) was read, not run. That Claude Code keeps a worktree's memory under the
  repository's common directory is seen in rogue's `~/.claude/projects` for one bare
  repository only; that the API refuses a moved thinking block is inferred. EXP-A2 settles
  both. atuin's behaviour is from its source at `1c0ee69`, read by a sub-review.
- Section 5.7's account of today's behaviour with the hub away is read from the code
  (`hooks.rs`, `pending.rs`, `run.rs`, `link.rs`); no outage was staged.
- The mxc SDK's licence terms for redistribution inside release binaries were not read.
