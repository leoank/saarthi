---
id: PHS-20261126-f3e51h
type: phase
schema_version: 1
title: "Apps on the hub: Cedar RBAC, who launched a session, the node as a library and an admin UI"
project: PRJ-0001
status: planned           # planned | active | done | abandoned
since: null               # the commit it started at: yajna phase start
until: null               # the commit it finished at: yajna phase done
created: 2026-11-26
author: agent:claude
tags: []
---

## Goal
Apps the owner writes use the hub as the phone does: they start agent sessions for their own
work on the owner's nodes, or on a node they embed as a library, and the owner sees which
sessions are whose. Other people are onboarded too: the schema has people as principals
from the start, each with their own clients, apps, nodes and grants, the owner an admin. Every control call is authorized by Cedar policies
(<https://github.com/cedar-policy>) instead of "any client token may do anything", so an app
is held to what it was granted: its own sessions, the nodes, profiles and Claude accounts it
may use, no terminal or shells unless granted. Nothing assumes where an app runs: it is a principal with a credential, reaching
the hub over any listener the hub has. Most apps are daemons on machines using the Rust
library (the client and the node), which comes first. A web page the hub serves lets the owner watch clients and
nodes, add a client's or node's token, revoke it and edit policies, without a deploy. The
agenix files stay: they bootstrap the hub (the first admin client, nodes, Claude tokens),
and what the UI adds is kept by the hub beside them.

Done when an app of the owner's, with its own token, spawns sessions on ghost001 and on a
node it embeds, sees and steers only those, is refused a terminal; the phone lists the
sessions as the app's; and the owner adds and later revokes that app's token from the admin
UI, with the agenix-bootstrapped clients working throughout.

## Progress
One item per piece of work, ticked when it lands; add items as the plan grows and keep the
done ones. The project page's *Progress* lists this phase on one line.

### Design and experiments
- [x] 1. Cedar in the hub: [[EXP-20261126-f3e5a9]], a spike of the schema (principals, actions per control call, resources and their attributes), the policies for the owner, another person held to their own nodes and sessions, and an app held to its own sessions, checked case by case, and the cost of an authorization at the hub's sizes. Then an ADR: authorization with Cedar, superseding the all-or-nothing client token of ADR-0021. Done: the experiment concluded (draft) and ADR-0081 proposed.
- [x] 2. Two nodes on one machine and in one process: [[EXP-20261126-f3e5v3]], what the daemon holds that is the machine's or the process's (the hooks in `~/.claude/settings.json`, the session registry it scans, its sockets and state directory, the Claude API proxy, tsnet's state, process environment and signals). Then an ADR: the node as a library. Done: the experiment concluded (draft), its two fixes in c3e3fb0 and 5282158, and ADR-0080 proposed.
- [x] 3. An ADR on identity and secrets: who a principal is (a person; a client or a node, each belonging to a person, with the hub's name for it, never one it claims), `launched_by` stamped by the hub, an app's own labels on a session, tokens the hub keeps beside the agenix files (client and node tokens stored as hashes, shown once; Claude tokens encrypted under a key from agenix), revocation of either kind, and the admin principal the agenix files bootstrap. Done: ADR-0082 proposed, with passkeys for the admin page (the owner's choice of 2026-11-27); [[EXP-20261127-1gz93p]] checks HTTPS for it before item 18.

### Who launched a session
- [x] 4. `launched_by` on every session: the client whose token made the `Spawn` or `Resume`, or the node for a session started there (by hand, under `saarthi run`, or by an embedded node's own app). Stored by the hub, carried in `Session`, kept through a resume. Done: `Session.launched_by`, `client:<name>` or `node:<name>`, recorded before the node is asked (migration 0013); the app shows it with item 6.
- [x] 5. Labels: a small map an app sets on `Spawn` (`job=1234`) to match a session to its own work, returned with the session and searchable; separate from `launched_by`, which the app cannot set. Done: `SpawnRequest.labels` and `Session.labels`, checked by the hub (16 at most, keys of `[A-Za-z0-9_.-/]`), kept through a resume and carried to a fork; `ListSessionsRequest.labels` matches them, and `ctl spawn|sessions --label`.
- [x] 6. Lists, watch, search and history filter by launcher and label; the app gets a filter (mine, apps, one app) and the launcher on each session row. Done: one filter (launcher, exact or by kind, and labels) on all four, `ListNodesResponse.you`, `ctl --by`; the app's chips replaced by a filter bar and sheet shared by Home and History, rows saying who launched them.

### Authorization with Cedar
- [x] 7. The policy engine in the hub: every control call builds its request (principal, action, resource, context) and is allowed or refused by Cedar; lists, watch, streams and search return only what the principal may read. The default policy set keeps today's behaviour for the agenix clients, so nothing changes until a policy says so. Done: `crates/hub/src/authz/` with the schema and default policies compiled in, all 29 control calls checked, lists and the watch filtered row by row (narrowing by query waits for other principals); `tests/authz.rs` refuses and hides by policy.
- [x] 8. Policies from two places: a file (from Nix or agenix, the bootstrap, read-only to the UI) and policies the hub stores, validated against the schema before they are taken; a change applies without a restart. Done: `--policies` (read again on change) and stored policies managed with `ctl set-policy|delete-policy|policies`, each change validated with the rest; a stored policy that no longer fits keeps the hub from starting.
- [x] 9. Node principals under the same engine: what a node may ask of the hub (a Claude token by name, `ClaudeApi` under which accounts, transcripts back), so an embedded node in an app is held to its grant too. Done: a node's Claude token, API relay and transcript requests checked as the node (`GetClaudeToken`, `UseClaudeApi`, `GetTranscript`); an embedded node's grant follows once apps exist (item 16).
- [x] 10. Requests from an app's sessions: who may resolve a held permission or answer a question (the app, the owner, either), and whether they notify the phone, set per app by policy rather than every request reaching the owner. Done: `Resolve` per app by `launched_by`, and a new `Notify` on a session gating each client's stream and endpoints and the ntfy topic as the owner; an example pair of policies in the hub guide.
- [x] 11. A refused call says which action was refused; refusals are logged for the admin UI. Done: the message names the action (item 7); every refusal recorded in `refusals` (the latest 10 000), listed newest first by `ListRefusals` under `ViewAudit` and `saarthi ctl refusals`.

### Apps as clients
- [ ] 12. What an app needs from a spawn beyond today's (an appended system prompt, MCP servers, allowed tools, structured output): through the node's launch profiles, per spawn, or both, each gated by policy. Decided in the ADR of item 3 or its own.
- [x] 13. A turn's result without following the stream: wait for a session's turn to end and get its last reply, for apps that start work and collect it. Done: `AwaitTurn` (the first turn end after a seq, with the Stop hook's `last_assistant_message` whole; interrupted, killed or ended otherwise; a timeout answers not done) and `saarthi ctl wait`.
- [x] 14. A client library for apps: the Rust client the core and `ctl` use, published as a crate with the protos; apps in other languages generate from the protos, nothing more for now. Done: `crates/client`, `saarthi-client` (the token on every call, `node_id`, `collect_turn`), used by `ctl`, its TUI and the core; other languages from the protos, in the guide. Publishing to crates.io waits on a license, the owner's call.

### The node as a library
- [x] 15. A `Node` an app builds and runs (hub address and credential, state directory, spawn roots, profiles, which Claude login), started and stopped by the app, holding nothing process-wide that a second node or the app itself would trip over (what item 2 found). Done: `saarthi_node::node` (ADR-0080), `saarthi node serve` rewritten onto it, and `crates/hub/tests/embedded.rs`, two embedded nodes in one process against a test hub with a stand-in claude; the hub's test helpers still assemble their node from parts.
- [x] 16. An embedded node is registered as the app's: the hub records its owner, and the app's Agents list keeps it apart from the owner's machines. Done: `app=<client>` on the node's line in the node-token file, recorded at registration and listed as `Node.app` (`client:<name>`); the phone counts and lists app nodes apart and offers only machines for a new session; Cedar sees it with item 20's App principals.
- [x] 17. An example app and an end-to-end test: an embedded node and a client in one process, spawning and collecting a session against a test hub. Done: `crates/node/examples/app.rs` (its node found by `Node.app`, a labelled spawn, `collect_turn`), run by `crates/hub/tests/example_app.rs` against a test hub with a stand-in `claude` posting the hooks.

### The hub admin UI
- [x] 18. A web page the hub serves (the owner's choice of 2026-11-26), on a listener of its own, signed in to as a person and allowed by the same policies; the phone app gets no admin screen for now. Signed in to with a passkey over HTTPS (ADR-0082), once [[EXP-20261127-1gz93p]] has run. Done: `--admin-listen`/`--admin-origin`, HTTPS from `--admin-cert`/`--admin-key` (or HTTP on localhost), a passkey registered from `saarthi ctl admin enrol`'s one-time link and signed in with by no name, a 12-hour cookie session, the page's calls checked as the person (its passkeys and the refusals for now); `tests/admin.rs` end to end with a software authenticator. Built after [[RUN-20261129-2s063a]], the experiment's part on one machine; the tailnet's certificate on the hub's own tsnet name and the Mac's and phone's browsers wait on its run on the owner's tailnet.
- [x] 19. Monitoring: people, clients and nodes with their last call, address or tailnet peer, open streams, sessions launched, recent refusals; a client's or node's calls over time. Done: a tower layer on both gRPC services (`crates/hub/src/activity.rs`) names each call by its client or node token and notes the method, the tailnet peer or IP address, and the call as open until its answer's body is dropped (so streams count while they last); written every minute to `activity` and `calls` (per hour, 30 days). The admin page shows people (passkeys, last sign-in), clients and nodes (last call, from, open, sessions launched, a week of calls per hour as bars; a node's link and version) under `ViewAudit`, refreshed every 30 s, above the refusals. Checked by `tests/admin.rs` and the layer's unit tests, and in Chromium against the real hub with a node linked and `ctl watch` open.
- [x] 20. People and secrets: onboard a person (and offboard one, revoking all they hold); add a client or node token (shown once, stored as a hash), revoke or rotate one, add or revoke a Claude token (stored encrypted); the agenix ones listed as bootstrap, revocable here, replaced only by editing the agenix file. Done: `crates/hub/src/people.rs` and a live `Tokens` keyed by SHA-256 (migration 0021: `people`, `tokens`, `claude_secrets`); the token files' lines are bootstrap rows, a revocation of one holding while the line stays; new tokens `sc_`/`sn_` with 32 random bytes, shown once; Claude tokens sealed with XChaCha20-Poly1305 under `--secrets-key-file`; offboarding revokes a person's tokens and accounts and removes their passkeys, sign-ins and links; revoking a token ends its open streams through the activity layer. Owners in Cedar come from the holders: a client is in its person, a node and its sessions are its token's person's. The admin page onboards, offboards, adds, rotates and revokes, `ManagePeople`/`ManageTokens`, and `ManageClients` for a member's own clients. Checked by a second test in `tests/admin.rs` (a member's rights, rotation, a file line revoked, offboarding closing a watch, sealed accounts, and all of it after a restart) and in Chromium against the real hub.
- [x] 21. Policies: view the bootstrap and stored policies, edit the stored ones with the schema's validation, and try a request against them before saving. Done: the page lists the bootstrap set (folded, with its source) and the stored policies; an editor checks a draft against the schema and saves or deletes through the same path as `ctl set-policy`, recording the person; *Try a request* decides who, what, on what and a context under the policies in force and with the draft, naming the deciding policies by where they are and their `@id` (`Authz::trial`, ids offered from the live entities). Viewing and trying need `ViewAudit` or `ManagePolicies`, changing `ManagePolicies`. Checked by a unit test, a third test in `tests/admin.rs` (a saved forbid refusing the client's `SetPolicy` at once, and a member refused) and in Chromium against the real hub.
- [x] 22. The user guide and the nix modules: the hub's new options (policy file, the encryption key's agenix file, the admin listener), and how to add an app. Done: the hub module's `secretsKeyFile` and `admin.{listen,origin,certFile,keyFile,openFirewall}` (with `policiesFile` from item 8), with assertions for what the binary refuses, checked by two module tests; the guide's NixOS example with them, a service renewing the tailnet certificate for the page, node and embedded-node tokens from the admin page, and *Adding an app* (a client token from the page, where it runs sessions, a stored policy to hold it to less, tried first; the example policy checked against the schema).
- [x] 26. The admin page laid out as views rather than one long page (the owner's ask of 2026-12-08): a side navigation (a strip on a phone) with a view per part of the hub, shown as the person may see it and addressed by hash; an overview of nodes online, open streams, people and the day's refusals with what needs attention; clients and nodes one row per name, token and activity together, filtered and with the revoked on request; adding, onboarding and the shown-once secrets in dialogs, irreversible actions confirmed in one, errors in the open dialog or as toasts; the policies as a list beside the editor. Checked by `tests/admin.rs` and in Chromium against the real hub, as owner and member, light and dark, desktop and phone width ([[AGS-20261208-b0djy2]]).

### Left over from items 7 to 10
Work deferred while building the items above, added on 2026-11-28; it matters once the
hub has principals other than the owner (items 16 and 20).
- [ ] 23. Lists narrow by the hub's query before Cedar decides, as ADR-0081 says (item 7 filters row by row): ListSessions, History, Search, Watch and pending fetch only what the policies could allow, and History pages come back full rather than short.
- [ ] 24. Pending requests a client may not resolve: left out of its pending list and watch, or shown as not its to answer, so the phone does not offer Allow and Deny that the hub will refuse (item 10).
- [ ] 25. The rate-limit and expiry alerts name an account, not a session: send each only to clients with `ViewAccount` on that account, and to the ntfy topic as the owner (item 10).

## Notes
Planned on 2026-11-26 with the owner ([[AGS-20261126-f3e4hp]]): the apps are the owner's
own, but this is the time for proper RBAC, with Cedar; no assumption about where an app
runs; the node usable as a library; an admin UI for the hub; agenix stays and bootstraps
the hub.

Open questions:
- How does a person sign in to the admin page: a token the agenix file or another admin
  gives them, or something more (a passkey)? For the ADR of item 3. Answered on
  2026-11-27: passkeys (ADR-0082).

Settled with the owner on 2026-11-26: the hub serves the admin page; the Rust library
comes first, other languages later; no gRPC-web, since most apps are daemons on machines;
the schema allows more people, whom the owner will onboard.
