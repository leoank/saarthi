# saarthi architecture

Design for [[PRJ-0002]]. Each decision is recorded with its alternatives in `decisions/`
(ADR-0001 to ADR-0012 are the owner's answers in `architecture-questions.md`); this
document says how the pieces fit. The facts about Claude Code hooks, Tailscale libraries
and mxc were checked against the official docs on 2026-10-16 and then tested in the phase 0
spikes, [[EXP-20261016-rq1401]] to [[EXP-20261016-rq1409]], whose findings are folded in below. What is built so
far is the *Progress* checklist on the project page.

## What saarthi is

A command and control center for agentic coding sessions. A small daemon on every
machine that runs agents reports to one hub. The hub knows every running session, can
pause a session at a decision point and hand the decision to a human on another device,
records every run, and keeps a time series of node health. Clients talk only to the hub.

What it adds over existing remote-driving tools:

- **Many harnesses, many accounts.** Existing tools tie one agent harness to one account.
  saarthi treats the harness as an adapter and the account as a credential the hub owns
  and hands to a node for as many sessions as the node wants to run under it.
- **Many networks.** The hub, the nodes and the clients may each sit on different
  tailnets. Every part embeds its own Tailscale identity, so nothing depends on the
  host's network setup.
- **Sessions with declared capabilities.** A session launched by saarthi runs in a
  sandbox with an explicit filesystem, network and secret policy, chosen per launch,
  instead of inheriting the whole user account. Interactive sessions you start by hand
  are observed and gated, but not confined.
- **Starts on its own.** Later, inbound messages and scheduled jobs start background
  sessions without a human in the loop.

Scope for now: Claude Code is the only agent, Android is the only client, one person is
the only user.

## Components

```
 phone (android)                      hub machine                        node machines
 ┌─────────────────┐   gRPC/tailnet   ┌──────────────────┐  gRPC/tailnet  ┌─────────────────┐
 │ compose UI      │◄───────────────►│ saarthi-hub      │◄──────────────►│ saarthi-node    │
 │ saarthi-core    │                 │  control service │                │  hook endpoint  │
 │  (rust, uniffi) │   push (ntfy)   │  node service    │                │  pty wrapper    │
 │ tsnet           │◄────────────────│  credential store│                │  transcript     │
 │ ntfy/unifiedpush│                 │  sqlite, ntfy    │                │  health         │
 └─────────────────┘                 │  tsnet x N       │                │  sandbox runtime│
                                     └──────────────────┘                │  tsnet          │
                                                                         └────────┬────────┘
                                                                                  │ hooks, pty
                                                                         ┌────────┴────────┐
                                                                         │ claude          │
                                                                         │ (tty or sandbox)│
                                                                         └─────────────────┘
```

### saarthi-node

One Rust daemon per machine. It never parses terminal output for meaning; structured
facts come from hooks and the transcript, and the PTY is only a channel for input.

- **Hook endpoint.** Claude Code hooks can be HTTP endpoints, so the daemon listens on
  localhost and a per-user `~/.claude/settings.json` points every event at it. That
  covers every session on the machine, including ones started by hand. Hooks passed with
  `--settings` miss SessionStart, which fires before they load, so the daemon's hooks must
  live in the settings file. Events:
  SessionStart, UserPromptSubmit, PreToolUse, PostToolUse, Notification, Stop,
  SubagentStop, SessionEnd, and PermissionRequest. PreToolUse can allow, deny, ask, or
  rewrite the input; PermissionRequest can allow or deny the dialog. Those two are the
  interception points.
- **Rate limits.** With `--claude-usage` (ADR-0030) the daemon reads the OAuth access token
  from Claude Code's credential store, read only (the keychain item through `security` on
  macOS, `.credentials.json` elsewhere), calls the usage endpoint every five minutes (longer
  after a 429, which once-a-minute polls drew within half an hour) and reports
  the 5-hour and 7-day utilisation as `usage.five_hour_pct` and `usage.seven_day_pct`, and
  the Fable week (a `weekly_scoped` entry in the response's `limits`) as
  `usage.seven_day_fable_pct`, each with its reset time as `usage.<window>_resets_s`, and
  `usage.age_s` 0; without the flag the sampler reports Claude Code's own cached value
  under the same names with its age, which only `/usage` refreshes. [[EXP-20261025-25f6vm]]
  checked the read on the real credential, across Claude Code's own refresh.
- **Keep awake.** While switched on (ADR-0031; `--keep-awake` at start, `SetKeepAwake`
  from a client, ADR-0034) the daemon holds `caffeinate -i` (macOS) or a blocking `idle:sleep` lock from
  `systemd-inhibit` (Linux, ADR-0045) while any session is busy and reports
  `node.keep_awake` and `node.keep_awake_enabled` as health. A Linux node checks the lock
  once at start; where logind refuses it (no polkit rule for the user) it reports neither
  metric, and clients offer no switch.
- **Ignored directories.** `--ignore-cwd <glob>`, repeatable: a session whose working
  directory matches is not tracked from the registry or from hooks, so the live checks'
  throwaway sessions under `target/live-work-*` never reach the live hub (ADR-0028).
- **Transcript tailer.** Hooks carry tool calls and results but not Claude's own text.
  The hook input includes the transcript path, a JSONL file; the daemon tails it to get
  the full conversation for display, and to backfill anything a hook missed. Shapes are in
  [[EXP-20261016-rq1402]]: keep the `uuid`-bearing `user`, `assistant` and `system` lines, ignore
  attachments and state lines, watch the `subagents/` directory next to the file, and
  de-duplicate on `message.id` before summing usage, since one API message is written as one
  line per content block.
- **Session registry.** `~/.claude/sessions/<pid>.json` lists every interactive session with
  pid, session id, cwd, idle or busy status and a messaging socket path ([[EXP-20261016-rq1405]]). The
  daemon reads it to discover sessions that predate it or whose hooks it missed, checking the
  pid since entries outlive their process.
- **PTY wrapper.** There is no supported way to send a prompt or an interrupt to a running
  interactive session from outside; Remote Control is the only mechanism and it is not an
  API. So the daemon ships `saarthi run`, which starts `claude` under a PTY it owns and
  mirrors it to your terminal. Through that PTY the hub can send Escape to interrupt,
  followed by a prompt if one is given, or a signal to kill. The wrapper reaches the daemon
  over a per-user unix socket and reports when a person types, which releases a held
  permission request; replies the terminal sends to the TUI's queries do not count
  (ADR-0023). A session started without the wrapper is observed, gated and promptable
  (prompts use the messaging socket, ADR-0014) and killed by SIGTERM, but cannot be
  interrupted.
  Before it starts its program the wrapper asks the daemon for a Claude account, the node's
  default or one named with `--claude-token`; the daemon asks the hub (`ClaudeToken` on the
  node service), which answers with the name only, and gives the wrapper a socket path. The
  wrapper runs the program with a dummy token and that socket in its environment, in auto
  permission mode unless its arguments pick one, and names the account and the socket in
  its hello; the daemon serves the socket while the wrapper is connected, relaying the
  program's API requests to the hub, and the session is recorded under the account
  (ADR-0046, ADR-0051).
- **Health collector.** CPU, memory, disk, network, GPU when present, running claude
  processes, and account usage state. One sample every 30 seconds, sent to the hub. GPU on
  macOS comes from IOKit `IOAccelerator` `PerformanceStatistics` (device utilisation, memory
  in use, recovery count) in under 100 µs per sample through `io-kit-sys`
  ([[EXP-20261016-rq1409]]); Linux has no GPU metrics. Rate-limit state ([[EXP-20261016-rq1402]]): spawned sessions
  report it in every `rate_limit_event`; for a named token the hub polls
  `GET /api/oauth/usage` for tokens no session is using, if the endpoint accepts a
  setup-token ([[EXP-20261110-g5mht5]]; [[RUN-20261017-ebyrjv]] showed it does for a login); for a person's own login on a node the only on-disk source is
  `cachedUsageUtilization` in `~/.claude.json`, which nothing but `/usage` writes
  ([[RUN-20261017-dqeg0a]]), so the daemon shows it with its age.
- **Hub link.** One outbound gRPC bidirectional stream, reconnecting with backoff. The
  daemon buffers events until the hub acks them, so a hub restart loses nothing, and
  numbers them from the clock so a node restart never reuses a seq (ADR-0019). The
  registration carries the live sessions and the requests still held. Everything that is
  not an event (a command's answer, a session's state, a request) goes ahead of the events
  still queued, so a backlog never keeps the hub waiting for an answer. The hub's commands
  run one at a time, in the order it sent them, on a task beside the stream: a slow one holds
  up the commands behind it and nothing else, and one taken is carried out though the link
  drops. A usage probe, which takes a model turn, runs apart from them.
- **Spawner (phase 2, ADR-0034).** Starts headless sessions (`claude -p` with stream-json
  input and output, through the user's login shell for a terminal's PATH) in a directory
  under one of the node's `--spawn-root`s (created first when the spawn asks, ADR-0035),
  under the session id the hub chose, with or without a first prompt, in the permission
  mode the spawn picked. It passes the node's hooks block as `--settings`, so the
  session's permission requests reach the node even when the user's settings file lacks
  it ([[EXP-20261106-qt94y4]], ADR-0037). It owns
  their stdin and stdout: a prompt is a `user` line, an interrupt the SDK's
  `control_request`, kill an interrupt and the input closed; busy and idle come from the
  stream's `result` lines, since the registry keeps such a session `busy`
  ([[EXP-20261106-37f79k]]). The session is otherwise tracked like any other, as
  `LAUNCH_SPAWNED`, and its permission dialogs are held as long as a wrapped one's.
- **Sandbox runtime (phase 3).** Runs a spawned session inside a containment backend
  under a launch profile. See "Sandboxed sessions".
- **Tailnet identity.** Optionally (`--tailnet`), an embedded tsnet identity of its own,
  so the daemon reaches the hub on the hub's tailnet whatever network the host is on;
  every connection to the hub is dialled through it (ADR-0048).
- **The node as a library (ADR-0080).** An app builds a `Node` from a hub, a name
  and a state directory, and runs it on its own runtime; nothing in the library is
  process-wide, and how a node reaches its hub is its own (`HubAddr`). The daemon is the
  machine's node, the one that watches the user's Claude dir; an embedded node sees only
  the sessions it starts, which run in a Claude config dir under its state directory and
  under the hub's accounts, as a sandbox profile's do ([[EXP-20261126-f3e5v3]]).
  `saarthi_node::node` holds it: `Options` (with `Machine` for the daemon's parts),
  `Node::start` and `Node::stop`; `saarthi-node serve` is a caller with `~/.local/state/saarthi`
  as its state directory. A state directory is locked by its node (`node.lock`). The heavy
  parts are cargo features (ADR-0094): `tailnet` (libtailscale), `sandbox` (mxc) and
  `shells` (libghostty-vt), all in the default `daemon`; an app takes the crate
  without them and links neither native library ([[EXP-20261222-rr5m5s]]).

### saarthi-hub

One Rust binary, tonic for gRPC, sqlx on SQLite in WAL mode.

- **Authorization (ADR-0081).** Every control call, and what a node asks of the
  hub, becomes a Cedar request (principal, action, resource, context) decided against a
  live entity set and a policy set from a bootstrap file and the hub's database. Lists
  narrow by the hub's own query first. The default policies keep today's behaviour: every
  agenix client is a device of the owner, an admin ([[EXP-20261126-f3e5a9]]).
  Built so far (`crates/hub/src/authz/`, phase item 7): the schema and the default
  policies compiled in (`saarthi.cedarschema`, `default.cedar`); every one of the 29
  control calls checked; the entity set filled from the database at start (the schema's
  actions, so groups such as `read` match), each node at its registration with its
  launch profiles, each session as it is published, before any watcher is asked about
  it. Lists, search, history and the watch filter row by row; narrowing by query first
  waits for principals other than the owner. Policies come from the bootstrap file
  (`--policies`, read again when it changes, else the built-in set) and the `policies`
  table (`ListPolicies`, `SetPolicy`, `DeletePolicy`, an admin's `ManagePolicies`); every
  change is validated with the rest and swapped in at once, and a stored policy that no
  longer fits keeps the hub from starting (item 8). Nodes are principals too: a Claude
  token by name (`GetClaudeToken`), the API relay (`UseClaudeApi`) and a transcript to
  resume (`GetTranscript`, its own sessions only) are checked (item 9). A notification
  about a session (a held request, a turn, its end) reaches a client's stream and push
  endpoints only with `Notify` on it, and the ntfy topic only with the owner's, so who
  hears of and who answers (`Resolve`) an app's requests are set per app by policy
  (item 10). Every refusal, a client's or a node's, says which action on what kind of
  thing and is recorded in the `refusals` table (the latest 10 000) from a channel the
  check never waits on; `ListRefusals` pages through them newest first under `ViewAudit`
  (item 11). cedar-policy turns on serde_json's `preserve_order` for
  the whole workspace, so JSON the node writes keeps its keys' written order.
- **Identity and secrets (ADR-0082).** People, their device clients, apps and
  nodes are principals the hub recorded, never what they claim; `launched_by` is stamped
  by the hub. Client, app and node tokens are shown once and kept as SHA-256 hashes; Claude
  tokens added from the admin page are encrypted under a key from agenix. The agenix files
  bootstrap the owner (an admin) and their devices, nodes and accounts. People sign in to
  the admin page with passkeys, over HTTPS ([[EXP-20261127-1gz93p]]).
- **The admin page (item 18).** `crates/hub/src/admin/`: an axum router on
  `--admin-listen`, over HTTPS with `--admin-cert`/`--admin-key` (rustls on ring, the
  files read again hourly) or plain HTTP for an origin on `localhost`; `--admin-origin` is
  the WebAuthn relying party (webauthn-rs, which brings openssl into the hub's build).
  `EnrolAdmin` (`ManagePeople`) stores the SHA-256 of a one-time code
  (`enrolments`, 24 hours, spent in the transaction that stores the passkey) and returns
  `<origin>/enrol#<code>`. Registration asks for a discoverable credential with user
  verification (webauthn-rs leaves residency to the authenticator, so the hub requires it
  in the options), one WebAuthn user handle per person; sign-in offers no credential list
  and finds the person by the handle. A sign-in is a row in `admin_sessions` (the cookie's
  hash, 12 hours) and an HttpOnly, Secure, SameSite=Strict cookie. Ceremonies wait in
  memory for 5 minutes. A call other than a GET or HEAD must carry the admin origin in `Origin`;
  every answer has a CSP of `script-src 'self'` (the page is HTML, a script and a
  stylesheet compiled into the hub). The page's calls are checked as `Person` principals
  (`check_person`); only the owner is a person until item 20. Tested end to end by
  `tests/admin.rs` with a software authenticator in the test. [[EXP-20261127-1gz93p]] ran
  it on the owner's Mac and phone with a `tailscale cert` certificate for the hub machine's
  tailnet name, given as files; a certificate for the hub's own tsnet identity is not built.
  The page is one HTML file with a section per view (overview, people, clients, nodes,
  Claude accounts, policies, refusals, passkeys), picked by the address's hash and shown
  by what `/api/me` says the person may do; one load fetches `/api/me`, `/api/people`,
  `/api/activity`, `/api/refusals` and `/api/policies` as allowed and draws every view,
  and the activity and refusals are fetched again every 30 s. Clients and nodes are one
  row per name, the live token from `/api/people` joined with the name's activity. Forms
  open in `<dialog>`s and submit from the script (the CSP has `form-action 'none'` and no
  inline styles).
- **Monitoring (item 19).** `crates/hub/src/activity.rs`: a tower layer around both gRPC
  services names each call by its token, `client:<name>` or `node:<name>` (a call with
  no known token is left to the service to refuse), and notes the method, where it came
  from (the tailnet peer from `saarthi_tailnet::Remote`, which `whois` names once per
  address, or the TCP peer's IP) and that it is open until its answer's body is dropped, so
  a stream counts as open while it lasts. It keeps this in memory and writes it every
  minute, and before the page reads it: the last call to `activity`, the calls per hour to
  `calls` (kept 30 days). The page's `/api/activity` (`ViewAudit`, as the refusals) adds the
  sessions each launched (`launched_by`), a node's link and version, and a person's passkeys
  and last sign-in, with a week of hourly counts per caller; the page draws them as bars
  and asks again every 30 seconds.

- **People and secrets (item 20).** `crates/hub/src/people.rs`, `tokens.rs` (ADR-0082).
  `Tokens` maps the SHA-256 of a token to its holder (row id, name, person, app), behind a
  lock, so the admin page adds and revokes without a restart. At start the token files'
  lines become `tokens` rows marked `bootstrap` (a line gone from the file takes its row),
  those revoked from the page are taken away, and the rows added from the page are put
  beside them. A new token is `sc_`/`sn_` and 32 random bytes; only the hash is stored.
  `people` holds those onboarded besides the owner, in a role; offboarding revokes their
  tokens and Claude accounts, deletes their passkeys, admin sessions and enrolment links,
  and puts their `Person` entity in no role (`is_person` is then false). `Authz` keeps who
  holds what (`client:<name>`, `node:<name>`, `nodeid:<id>` to a person): a client entity
  is in its person, a node's owner is its token's person, and a session's owner is its
  launcher's person, else its node's. Claude tokens added from the page are sealed with
  XChaCha20-Poly1305 under `--secrets-key-file` (a fresh 24-byte nonce, the name as
  associated data) in `claude_secrets`, opened at start into `ClaudeTokens` (also behind a
  lock); a revocation of the file's is a row with its fingerprint, which holds while the
  file has that token. Revoking a token also ends what it has open: the activity layer
  gives each call's answer a future that is ready when its token's id is revoked, and the
  body then ends with `UNAUTHENTICATED`. The page's `/api/people` lists everything to one
  who may `ManagePeople` or `ManageTokens`, and a person their own clients otherwise;
  onboarding and offboarding are `ManagePeople`, a node's token or a Claude account
  `ManageTokens`, a client's `ManageClients` on its person.
- **Policies on the page (item 21).** `Authz::trial` decides one request under the
  bootstrap set with a candidate stored set in place of the one in force, against the live
  entities: it validates the candidate as saving would (`Authz::fit`), then builds a policy
  set whose ids are `<bootstrap or stored id>/<@id or #n>`, so Cedar's reasons say which
  policy decided. `/api/policies` lists the bootstrap set and the stored ones with the
  schema's actions and the entity ids the hub knows (at most 500 a type, for suggestions);
  `/api/policies/check` and `/api/policies/try` change nothing (`ViewAudit` or
  `ManagePolicies`); `PUT`/`DELETE /api/policies/{id}` go through the same
  `Hub::store_policy`/`remove_policy` as the control service's `SetPolicy`/`DeletePolicy`
  (`ManagePolicies`), recording the person as who set it.
- **The NixOS module (item 22).** `nix/hub-module.nix` gains `secretsKeyFile` and
  `admin.{listen,origin,certFile,keyFile,openFirewall}`, passed as the hub's flags, with
  assertions for what the binary would refuse at start (a listener without an origin, a
  certificate without its key, an HTTPS origin without a certificate); `policiesFile`
  was there since item 8. `nix/module-tests.nix` checks the flags and each assertion.
- **Node service.** The daemon-facing API: register, stream events, receive commands,
  push health samples, and relay the Claude API requests of sessions under the hub's
  tokens (`ClaudeApi`, ADR-0051).
- **Control service.** The client-facing API. It is a superset of the node service: list
  nodes and sessions across every node, subscribe to a session's event stream, submit
  decisions and prompts, and later spawn sessions. The two services are separate
  protobuf packages from the start since the client sees the hub's view, not a node's.
  Clients present their own pre-shared tokens (ADR-0021); `saarthi ctl` is a command-line
  client, which reads the hub and its token file from `~/.config/saarthi/ctl.toml` unless
  given as flags or in the environment. By default every `saarthi` command reaches the hub
  through the CLI's own identity on its tailnet (ADR-0085): `saarthi agent`, one process per
  user started on demand and gone when idle, holds it and carries each command's connection
  byte for byte from a private unix socket to `tailnet_hub`; `--direct` (or `direct = true`)
  uses `hub` over the machine's own network. `saarthi tui` is a terminal app on the same client and
  config (ADR-0083, superseding ADR-0047's dashboard): tabs for Agents (what waits, then the
  live sessions, from `Watch`, filtered as the app's Home), History (the hub's pages by day,
  search, resume and delete), Machines (health, keep-awake, default account) and Accounts
  (usage, token expiry, default model), and a session's conversation full screen, with a
  prompt box, its requests asked in place, its mode, model and background shells. It shares
  the app's logic: what the app does that is not drawing (a session's rows, its open stream
  and cache, Markdown, the filter, history by day, a request's questions and line) is in
  `saarthi_core`, which the `saarthi` binary links as a library and the app through uniffi;
  the TUI reads the hub's list and watch through its own client and everything else through
  the core's `Hub`.
  The binaries follow who uses them (ADR-0083): `saarthi` (`crates/cli`) is what a person
  types, `saarthi tui`, `saarthi ctl` and `saarthi run`, and links the core and the node's
  library for `run`'s wrapper protocol; `saarthi-node` (`crates/node`) is the daemon,
  `saarthi-node serve`, with `saarthi-node hooks` and the shell holder `saarthi-node shells
  serve`, and carries neither the terminal app nor the core. One package has both, released
  together, since `run` and the daemon speak the same wrapper protocol.
  A session's suggested next prompt (`Session.prompt_suggestion`, EXP-20261209-krtvaq): the
  node starts its sessions with `--prompt-suggestions` and `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=1`
  (unless `--no-prompt-suggestions`) and takes a spawned session's `prompt_suggestion`
  message, and a terminal session's from the `SubagentStop` of a subagent of no type whose
  own transcript carries the suggestion's instruction; the next prompt (`UserPromptSubmit`,
  or a prompt the node sends) clears it. The clients show it dim in the empty prompt box.
  A session's permission mode is the latest hook's `permission_mode` (and a spawned
  session's `system` messages), kept on the session (`Session.permission_mode`, a column the
  hub keeps when a restarted node does not know it yet). `SetPermissionMode` switches it: a
  spawned session by the SDK's `set_permission_mode`, waited on so a refusal (bypass, unless
  started so) comes back; a wrapped one by `ToWrapper::Keys`, Shift+Tab typed as often as
  Claude Code's cycle (accept edits, plan, auto, default) needs from the mode last reported
  (EXP-20261209-m72qhj).
  A session's background shells (`Session.background_tasks`, EXP-20261209-m72qv9; the node's
  `tasks` module): a spawned session's from its stream (`background_tasks_changed`, the whole
  running list, and `task_started`, `task_updated`, `task_notification` with the output file),
  any session's from each `Stop` hook's `background_tasks`, the running list with commands; one
  no longer listed has ended (`ended` when no end was reported). A turn can run long, so a
  terminal session's shells are also read from its transcript as the node tails it: a Bash
  call's result naming `backgroundTaskId` (asked for with `run_in_background`, or moved to the
  background at its timeout) starts one, with its command and output file; a
  `<task-notification>` or a `TaskStop` result ends one; a start older than the session's
  process is ignored. Some ends leave no line, so every 30 s a running shell whose output file
  no process holds open any more (`lsof` on macOS, `/proc` on Linux) has ended. A session with
  a shell running counts as working (the core's `session_working`). The running ones and the
  latest ten ended are kept; the hub stores them length-delimited in a column. `TaskOutput`
  answers the last 64 KB a shell wrote: a spawned session's by the SDK's `get_task_output`,
  else from the output file the stream or the transcript's tool result
  (`backgroundOutputPath`) names. `StopTask` stops one: a spawned session's by `stop_task`,
  another's by a prompt asking Claude to use its `TaskStop`, as nothing else reaches a
  terminal session's shells. Cedar: `TaskOutput` reads, `StopTask` operates.
- **Live state.** Which nodes are linked now, and the commands waiting for a node's
  answer. Sessions and pending requests are tables, so a hub restart loses neither; a node
  that reconnects re-sends the requests it still holds.
- **Event log.** Append-only table of every event from every node. This is the record of
  all runs. Tool inputs and outputs, diffs, usage and cost, and git state at start and
  end are all events. An event is stored once by its node and seq, and a transcript line
  once per session by its uuid, so a restarted node re-reading its transcripts adds
  nothing (ADR-0020). A node also remembers how far the hub has acknowledged each
  transcript file (`transcripts-acked.json` in its state directory) and, restarted, sends
  only the lines past it, so a restart does not resend what the hub has (ADR-0090).
- **Search index.** Contentless FTS5 indexes over the words of prompts and replies and over
  session titles and folders, filled and kept current by one background task; `Search`
  ranks sessions by their best match, titles first and older sessions lower. A session's
  stream can start at its last lines (`tail`) and page back (`before_seq`), so a client
  opens a long session without its whole history (ADR-0063).
- **Who launched a session, and its labels.** The hub stamps `Session.launched_by`
  itself: `client:<name>` for a client's spawn (and a fork its resume made), `node:<name>`
  for a session its machine started; a resume keeps it. A spawn may carry labels
  (`job=1234`, at most 16), which a resume keeps and a fork takes. Both are written to a
  `launches` row before the node is asked, so the session's first report, which can beat
  the node's reply, takes them (phase PHS-20261126-f3e51h items 4 and 5). `ListSessions`,
  `History`, `Search` and `Watch` take one filter: a launcher, exactly or every launcher of
  a kind (`node:`), and labels; `ListNodes` tells a client its own launcher name (item 6).
- **Labels as tags, and statistics** (ADR-0088, [[EXP-20261214-rkr6pb]]). `SetLabels` changes
  any session's labels; label rules give every session under a directory their labels for
  the keys it lacks, as it is first stored and when the rule is set. Triggers on `events`
  keep `usage_messages` (one row per API message, usage counted once, tool calls summed over
  its lines) and `session_prompts`; `Stats` groups them over a period by a label
  (`project`), node, account (the one the relay saw serve each answer, by its request id, in
  `answer_accounts`, else from `session_accounts`, ADR-0092), model, directory or launcher, with
  turns from prompt to last answer, their time, and how far the agent went on its own.
- **An app's node (phase PHS-20261126-f3e51h item 16).** A node-token line may end in
  `app=<client>`: the node is embedded in that app, as the hub's file says and never as
  the node claims. It is recorded on the node at each registration (`nodes.app`, migration
  0018) and listed as `Node.app`, `client:<name>`, the form of `launched_by` and `you`. The
  phone's Agents list counts app nodes apart from machines, lists them under *app nodes*
  in the filter and offers only machines for a new session; `ctl nodes` marks them. Cedar
  does not see it yet: the schema's `Node.app` is an `App`, and apps become principals of
  their own with item 20.
- **An example app (phase PHS-20261126-f3e51h item 17).** `crates/node/examples/app.rs`:
  an embedded node and a `saarthi-client` in one process, the node found as the app's by
  `Node.app == you`, a labelled spawn under a hub Claude account, the reply from
  `collect_turn`, the node stopped. `crates/hub/tests/example_app.rs` includes the file and
  runs it against a test hub, with a stand-in `claude` that posts UserPromptSubmit and Stop
  to the hook URL its `--settings` names, so the example cannot drift from what works.
- **A client library (phase PHS-20261126-f3e51h item 14).** `crates/client`,
  `saarthi-client`: a `Client` that derefs to the generated control client with a bearer
  interceptor, so every call carries the token, plus `node_id` and `collect_turn`; the
  endpoint with the phone's connect timeout and keepalives; `with_channel` for a channel
  made otherwise (the core's tailnet identity). `saarthi ctl`, its TUI and the core use
  it. It re-exports `saarthi-proto`; apps in other languages generate from the protos.
  Publishing it waits on a license for the repository.
- **A turn's result (phase PHS-20261126-f3e51h item 13).** `AwaitTurn` answers an app
  that starts work and collects it, without the stream: the first turn end after a seq
  (the Stop hook, the daemon's `interrupted` or `killed`, the SessionEnd hook, or the
  session reported ended), with Claude's last reply whole from the Stop hook's
  `last_assistant_message` (else the transcript's latest assistant line, for a Claude Code
  too old to send it). Seq 0 is the turn after the latest `UserPromptSubmit`; the answer's
  seq chains the next turn; a timeout (5 minutes by default, an hour at most) answers
  not done. The hub subscribes to live events before reading the record, so an end
  stored in between is not missed. `saarthi ctl wait` is the same from a shell. A
  compaction fires PreCompact, SessionStart and PostCompact but no Stop
  ([[EXP-20261128-rjdjkt]]), so it never ends a turn or becomes the reply; a `/compact`
  sent as a prompt is therefore waited on until the timeout.
- **Related sessions.** A session resumed or forked from another records it as its parent
  (`Session.parent_id`), as the node reads it from the transcript: a continuation's
  copied lines keep the old session's id, and a fork's first message has the uuid of its
  origin's first message. Clients list a session under its parent; search credits a
  copied line to the session that wrote it.
- **Drafts** (ADR-0089). The hub keeps each session's draft prompt, and each person's
  new-session draft, in `drafts`; `SetDraft` writes one and sends it to every watcher as
  `Update.draft`, a sent prompt empties it, and clients take a change from elsewhere unless
  their box was typed in during the last two seconds.
- **Forks onto another machine** (ADR-0087, ADR-0096, [[EXP-20261224-g67txn]]). `Fork` makes a
  new session on any node from the hub's copy of a session's conversation. The hub asks the
  session's node for the project's memory files and the id of its transcript's last line
  (`ReadMemory`), waits up to five seconds to hold that line, lets the target node read the
  session's transcript for five minutes, and sends it `Fork`. The target moves the old directory
  and home, and the names claude makes of them, to its own in every string of every line but
  thinking and encoded data; leaves out the system prompt and the environment claude recorded,
  which name the old place; adds the memory to the project's there without overwriting; and
  resumes it. Into the session's own directory on its own machine the lines are written as they
  are. A project's memory is under its repository's main directory, for a worktree too. A
  working session is forked inside its turn, and the note says so, as it does when the node was
  away or the last line did not come.
- **Secrets.** Named Claude tokens and the tokens nodes and clients present, read from
  agenix files at start; the database holds only the Claude tokens' fingerprints, dates and
  the nodes' defaults. Tailnet auth keys later. See "Credentials".
- **Notifier.** Publishes to a self-hosted ntfy server when a session is blocked on a
  human, finishes a turn, or ends, and when a rate-limit window is used too fast, nearly
  used up or used up, once per window and reset (ADR-0032): to the UnifiedPush endpoint
  each phone registered, which the app shows as its own notification with Allow and Deny
  (ADR-0026), and to an optional ntfy topic (ADR-0025). A phone may hold the
  `Notifications` stream instead, from a foreground service over its tailnet; while it
  does, the hub posts nothing to that client's endpoints (ADR-0075). Each kind can be
  switched off with `--no-notify <kind>` (ADR-0029).
- **Tailnet identities.** One embedded tsnet identity per tailnet the hub serves
  (`--tailnet`, repeatable), each serving both services beside the TCP listener. On each
  node registration over a tailnet the hub records which tailnet and who the tailnet says
  the caller is (ADR-0048).

### saarthi-proto

Protobuf definitions for both services and the event types. prost and tonic generate
Rust; the Android build generates Kotlin from the same files. This is the one place the
wire format is defined.

### saarthi-core

The client logic in Rust, exposed to Kotlin through UniFFI: connect to the hub, keep the
node and session list current, stream a session's events, submit commands, and persist
the hub address and token. The Android app is a Compose UI over this core; iOS and the
custom integrations reuse the core later. The embedded tsnet for the phone lives here
too: an identity of the app's own per hub that has a tailnet auth key (ADR-0049).

The core turns a session's events into a conversation a person reads: the user's turns,
Claude's text and thinking, each tool call as its short name, the one input that matters
and a detail worth a look (an edit's diff, a file's content, an agent's prompt), tool
results clipped and marked when they failed, and the daemon's own facts (interrupted,
killed). Claude Code writes more than prompts into the transcript's user lines, and the
core makes each readable or drops it: a prompt sent over the messaging socket comes back
inside the "another session sent a message" banner and is unwrapped; slash commands and
their output, `!` shell commands and their output, background-task notices and the
interrupt marker become short notices or outputs; system reminders, skill bodies and other
`isMeta` text injected for the model are dropped; a compaction's summary (the user line
with `isCompactSummary`, after the `compact_boundary` line; [[EXP-20261128-rjdjkt]]) is its
own kind of item, never the person's prompt, and the hub leaves it out of a session's
opening (its History title) and of search; images and tool definitions in results are
named, not shown.

The session screen shows this the way the terminal does, loosely: the person's prompt as
a boxed line, Claude's text as rendered markdown, a tool call as one line with its output
folded to a count of lines (or the error's first line) until tapped, thinking and a
compaction's summary folded, notices as captions. What rows to show is the core's
(`rows.rs`, ADR-0083): a `ConversationView` holds a session's items and the turns opened or
folded by hand, pairs a tool call with its result, groups a prompt and what followed as a
turn, folds a finished turn under a header with its summary ("Worked for 2m 36s · 2 edits"),
keys each row so it keeps its place as older pages come in above, captions a row after a
long pause, and answers the prompt map and a search within the session; the app asks it for
the rows on screen, a page at a time ([[EXP-20261209-gmkec8]]: about 1 ms a change at 5 000
items), and `saarthi tui` draws from the same view. A session a client has open is the
core's too (`opened.rs`): an `OpenedSession` streams it after the last item it holds (a first
open its last 300 lines, shown in one piece once the stream is quiet, and older pages on
request), keeps the prompts sent from this client until the transcript echoes them, and the
usage; what arrives waits in it until the client calls `apply` on the thread that draws, so
a list paging rows never sees the view change between two pages, and the items never cross
to the client. It keeps the items on disk, in a file the client names, and streams only the
events after the last one it holds, so an item it converted stays as it was converted; the
cache carries the core's `ITEMS_VERSION`, raised whenever an event would become different
items, and a cache written under another is dropped and the session read again from its
start. When a session streams, how long it lingers and how many stay open are the client's. Claude's
Markdown is parsed into blocks and styled runs by the core too (`markdown.rs`), and each
client draws them. So are the session lists' rules (`lists.rs`): the sessions filter (machine,
repository, launcher, labels; its saved form and its phrases), who launched a session and its
repository, the history by the client's day with a continuing copy under the session it
continues and where its next page starts, and a request's questions, its one-line summary and
an answer typed in the prompt box by its number. The day comes from the offset the client
gives, as the core has no time zone of its own.

The Android app (`android/`) starts on a boot log: on black, in the manner of a Linux
boot, one line per real step of the start (the app, phone and core versions, the settings,
the network, the push distributor, the hub and each node), then the home screen, or on
failure Retry and Settings. Settings holds the hubs (name, address and client token each,
one of them active, kept on the phone; the active one's address and token also under the
keys the notification actions read), the display toggle and the versions; a first run
with no hub goes there. The other screens: home (requests waiting on the person first, then each
node with its live sessions), a session (its waiting requests, the conversation live, a
prompt box, interrupt when the session runs under the wrapper or was spawned, and kill)
and a node's health as charts over a chosen span, network traffic as a rate between
samples, with the keep-awake switch. *New session* on the home screen spawns a session on
a node that allows it. History lists every session newest first, titled by its first
prompt, with its tokens and cost (the hub's `History` sends the opening user lines and the
latest usage payload, the core reads them); an ended session's screen resumes it. The app
reconnects by itself with backoff when the watch stream breaks and resumes an open
session's stream after the last item it saw; a command's outcome, or the node's note,
shows briefly as a snackbar. A notification tap opens the session it is about, or for a
usage alert the node's health. A diff or a long script shows its first lines under its row
and opens whole, full screen, on a tap; one app-wide toggle, remembered, wraps monospace
text instead of scrolling it sideways.

The app's parts are workspaces (ADR-0068, ADR-0076): *Agents* (home, the sessions and
their history), *yajna* (the notebooks) and *Machines* (the open shells, then every machine,
whether it is up, the tailnet its link came over, a shell on it and its health); home keeps
one line on how many machines are up. The hub says which tailnet a client's own call came
over (`ListNodesResponse.tailnet`), shown beside the hub's name, and which one each node's
link came over, shown on each machine and on each session's line. The app's state is one
connection to the hub shared by a model per workspace (ADR-0077); a session opened on the
phone keeps its own conversation and stream, so more than one can be open at once. The code
follows: `:core` (the bindings, the native libraries and the connection), `:ui`, a module per
workspace that depends on those two only, and `:app`, the shell that routes between them.

The bar with the workspaces is on every screen, stepping aside only while the keyboard is
up, and ends in a gear that opens Settings, on the tab of the workspace in front with
*general* (hubs, notifications, versions) beside it (ADR-0076). Everything open, sessions,
notebook pages, shells, a machine's health, a session's changes, gathers in a switcher, most
recent first, opened by a drag up on the bar; a sideways swipe along the bar steps to the
previous or next one without opening it. The amber count on *agents* opens what waits on
the owner as a sheet, answered there from any workspace. On a screen 600 dp wide or more (the phone
unfolded) the app shows two panes, each with a workspace and its own screens, so two
sessions can be side by side; the bar acts on the focused pane and marks which workspace
each pane holds, a long press on a tab or a switcher entry opens it in the other, and a
pane's header swaps the two or gives one the whole width. Folded, the focused pane shows.

### Agent adapter

Claude Code is the only implementation, but the daemon talks to it through a trait with
two capability levels:

- **structured**: the harness exposes hooks or an SDK, so events are typed and decisions
  can be injected (Claude Code).
- **terminal**: the harness has no hooks, so the PTY wrapper is all there is. The
  adapter can observe process lifetime, prompt, interrupt, and kill, but cannot gate
  tool calls.

The wrapper from the first level is the whole second level, which is why it exists even
for Claude. The adapter also says how to hand the harness its credentials: for Claude
Code that is a config directory and an environment variable.

## Sandboxed sessions
A session saarthi starts runs under a **launch profile**: a named policy the node holds and
the hub catalogs, chosen at spawn time. A profile says:

- **backend**: `host` (no containment, phase 2), a process sandbox (bubblewrap on Linux,
  seatbelt on macOS), a container, or a micro VM.
- **filesystem**: read-only paths, read-write paths, denied paths. The working directory
  and the session state directory are read-write; the rest of the home directory is denied
  unless the profile says otherwise.
- **network**: none, loopback only, allowlisted hosts, or everything, optionally through
  an egress proxy the daemon runs. Per-host allowlists exist only on backends that support
  them; seatbelt offers all or nothing plus a cooperative proxy. The Claude API is reached
  through the node either way (ADR-0050).
- **secrets**: which Claude token the session runs under, and whether the agent sees
  the real token or the egress proxy injects it so the sandbox never holds it (ADR-0039);
  the token is chosen per session, not per profile.
- **resources**: CPU, memory, disk, and a wall-clock limit. Only the wall clock is
  enforceable on a process sandbox; the rest needs a container or VM.
- **persistence**: throwaway, or a provisioned container that survives across sessions
  so a workspace keeps its build cache. Not applicable to process sandboxes.

The daemon implements this through a `Containment` trait with the containment backend
behind it. The backend is mxc, Microsoft's sandboxing SDK: a pure Rust crate (`mxc-sdk`)
with one containment model over bubblewrap, LXC and micro VMs on Linux and seatbelt on
macOS, with JSON policies for filesystem, network and UI, and a lifecycle of provision,
start, exec, stop and deprovision for persistent containers. [[EXP-20261016-rq1407]] confirmed it
builds offline under Nix on macOS with no runtime download, and that `claude -p` completes
a turn inside a seatbelt profile with its hooks reaching the daemon and its transcript
readable outside. Its request types have no serde and the generated seatbelt profile cannot
be dumped, so the daemon owns its own policy format and maps it.

What a Claude session needs inside the sandbox, from the minimum policy in [[EXP-20261016-rq1407]]:
read-only `/nix/store` (or the harness closure) and the working directory; read-write the
state directory and a scratch directory, with `CLAUDE_CONFIG_DIR` and `CLAUDE_CODE_TMPDIR`
pointing at them, since claude ignores `TMPDIR` for its own temp files; a `PATH` of the
claude wrapper plus `/usr/bin:/bin`; outbound network; no home directory and no keychain.

The hook endpoint crosses the boundary as a unix socket, not as loopback TCP: on seatbelt,
allowing loopback means allowing all inbound traffic, and it is incompatible with a
proxy-only egress policy. Claude Code's HTTP hooks need a TCP URL, so the settings inside
the sandbox use a command hook, `/usr/bin/curl --unix-socket <state dir>/hooks/hook.sock
--data-binary @- http://hook/hook`, and the daemon listens on that socket. This runs
([[RUN-20261017-dssgwx]]): with `hostLoopback: deny` the TCP loopback is refused while the
unix socket carries Stop and a held PermissionRequest, with the allow applied, in about six
seconds per turn. One seatbelt subtlety matters for the policy mapping: under
`egress: allow` the profile's unfiltered outbound rule also covers AF_UNIX, so the sandbox
can connect to any host unix socket that is not under a read-only or denied path, which
includes other sessions' `/tmp/cc-socks/*.sock`; the profile therefore denies `/tmp/cc-socks`
and the daemon's own socket directory explicitly, or uses `egress: deny` plus the proxy, under
which only sockets under read-write paths connect.

As built (ADR-0038, phase 3): profiles are a TOML file the node is given
(`--profiles`), each a `host` or `seatbelt` backend with a state directory, a token file,
`PATH`, read-only, read-write and denied paths, Claude files linked from `~/.claude`, and
extra environment; a spawn names one, and the empty name is the host. Until the hub's
hub's named tokens exist (ADR-0039) a sandbox's credential is a long-lived token from
`claude setup-token` in the profile's token file ([[EXP-20261107-413q6m]]). The token
never goes inside (ADR-0050, [[EXP-20261110-g5mh89]]): claude there holds a dummy
`CLAUDE_CODE_OAUTH_TOKEN` and sends its API requests as plain HTTP over a unix socket
(`ANTHROPIC_UNIX_SOCKET`, `ANTHROPIC_BASE_URL=http://api.anthropic.com`) to a proxy the
node runs per session in `<state>/tmp`, which puts the token in the `Authorization`
header and forwards `/v1/` over TLS. Egress is open; no inbound, no
loopback TCP. Hooks come back as command hooks over `--hook-socket`
(`~/.local/state/saarthi/hook.sock`); `/private/tmp/cc-socks` and the wrappers' socket are
denied. Each profile has one config directory, `<state>/claude`, whose registry the node
scans beside its own; a resume runs under the profile whose directory holds the transcript.
A hard kill also kills the process groups claude starts its tools in, which a kill of
claude alone leaves running ([[EXP-20261107-413q82]]). The node registers its profiles
(name, description, sandboxed) beside its spawn roots, the hub hands them to clients with
the node, and the app offers them on *New session*; a session carries the profile it runs
under (`Session.profile`, stored with it), shown in its list row, header and History.

An interactive session started by hand runs on the host with your own privileges.
saarthi observes and gates it but does not confine it; confinement is only for sessions
saarthi launches, where it controls the whole environment.

## Credentials
The hub is the only long-term holder of secrets. Three kinds:

- **Claude tokens**: named long-lived tokens from `claude setup-token`, such as `work`
  or `personal` (ADR-0039).
- **Tailnets**: auth keys for the tailnets the hub joins.
- **Peers**: the pre-shared token each node and client presents to the hub.

Storage: Claude tokens and peer tokens are files of `<name> <token>` lines that agenix
provides on the hub machine through neusis (`--claude-tokens`, `--node-tokens`,
`--client-tokens`), read at start; tailnet keys will need a store of their own. The threat
model is a single trusted operator; secrets never land in the database, the event log, a
sandbox that should not see them, or a client.

Claude tokens (ADR-0039, superseding the leased slots of ADR-0018): a token from
`claude setup-token` is its own grant, lasts a year and never refreshes; given alone as
`CLAUDE_CODE_OAUTH_TOKEN` it runs and resumes sessions in an empty config directory and
writes nothing back ([[EXP-20261107-413q6m]]). Nothing rotates, so any number of sessions
and nodes can hold one token. Adding, renaming or replacing one is a change in neusis and
a hub restart. The database keeps only metadata per name: a fingerprint (a hash of the
token), when it was first seen, and an expiry, a year after first seen unless set by hand
from the app or `saarthi ctl`; a new fingerprint under a name is a renewal and restarts the
dates. The notifier reminds once, a month before a token expires. Each node has a default
token, set from the app or `ctl`. A spawn names a token, or takes the node's default, or,
with neither, runs under the node's own login, which the picker also offers by name for
host sessions; a sandboxed profile refuses to run with neither. No token's value leaves
the hub (ADR-0051, [[EXP-20261114-d82rcz]]): the spawn, resume, probe and terminal
session get the name only. The session holds a dummy `CLAUDE_CODE_OAUTH_TOKEN`, which wins
over the keychain login ([[EXP-20261111-q6sgt8]]), and sends its API requests as plain HTTP
over a unix socket to a proxy the node runs for it (in a sandbox's `tmp/`, or for host and
terminal sessions and probes in a per-user directory every sandbox is denied); the proxy
relays them over the node's own connection to the hub (`ClaudeApi`, a bidirectional
stream), which checks the node and the name, keeps only `/v1/`, adds the token and streams
Anthropic's answer back. Revoking a node's peer token cuts it off at once. The hub is in
the path of every such turn: a restart costs a retried request, an outage beyond about two
minutes ends the turns of the moment. Without the token Claude Code cannot load remote
settings or read the account's default permission mode, so these sessions start in auto
unless one is picked. Nor can the hub read them for it ([[EXP-20261124-1pg2cq]]), so each
token has a default model, set from the app, which the hub sends with a spawn or resume
that names none and `saarthi run` gives as `ANTHROPIC_MODEL` (ADR-0079). The model pickers
in the TUI and the app offer Claude Code's aliases and every active model of the session's
account, each with the efforts it takes, which the hub lists with `ListModels`: the
account's `GET /v1/models` through the relay's client, kept an hour (ADR-0093,
[[EXP-20261222-e14df0]]). A switch typed at a `saarthi run` terminal confirms Claude
Code's *Switch model?* and puts back the defaults Claude Code saves with it. Any node may use any token for now; a list of nodes per token comes
later. A running session under a token moves to another between two requests (ADR-0086,
[[EXP-20261214-rkr4j5]]): its proxy reads the token's name per request, and `SwitchAccount`
changes it, with no restart; an ended session's next resume takes the new one. The first
request under the other account writes the conversation to that account's cache once. The
hub keeps each session's accounts with the time each took over (`session_accounts`), since
the transcript names none, and its relay records the account that served each answer by the
answer's request id (`answer_accounts`, ADR-0092). Clients see names and dates, never a value. A launch profile's `token_file`
(ADR-0038) is the one token a node holds: for a sandbox under no hub token, its proxy adds
it there (ADR-0050).

Usage per token (ADR-0042): the usage endpoint refuses a setup-token
([[RUN-20261111-q60gf1]]), so the hub takes each account's 5-hour and 7-day windows from
the unified rate-limit headers of the answers it relays (ADR-0051), at most once a minute
per token unless they change, and from the `rate_limit_event`s of sessions running under
its token, which the node forwards as daemon `rate_limit` events, and alerts on them per
account as on a node's health (ADR-0032). With `--usage-probe-node`, one node also runs a throwaway Haiku turn under
each token about every half hour, in an empty config directory nothing lists, skipping an
account a session reported on lately, so idle accounts stay fresh too (ADR-0043).

Still to check against the real thing: that one token stays good used from several
machines at once ([[EXP-20261110-g5mh7g]]) and that one token can be revoked on its own
([[EXP-20261110-g5mh2z]]). How a sandboxed session reaches the proxy without TLS
interception is settled: over a unix socket, as plain HTTP ([[EXP-20261110-g5mh89]],
ADR-0050).

Why not the person's own login ([[RUN-20261017-dssg3d]]): an ordinary OAuth login is a
*grant* whose refresh rotates both tokens and revokes the previous pair at once, so two
*stores* holding it kill each other at the first refresh, including a person's own login
if it was copied from their keychain. Many *sessions* on one store are fine. saarthi
therefore never copies a refreshing login anywhere; ADR-0018 built leased slots around
this, which setup-tokens make unnecessary.

An interactive session you start by hand uses whatever credentials are already on the
node; no token is ever applied to it.

## Key flows

### Permission request
1. Claude is about to show a permission dialog; the PermissionRequest hook posts to the
   daemon and blocks. The dialog is drawn in the terminal at the same time.
2. Daemon forwards to the hub; hub records a pending request, streams it to connected
   clients, and publishes an ntfy notification.
3. You tap allow or deny on the phone. Hub forwards to the daemon, daemon answers the
   hook, Claude proceeds. The terminal shows "Allowed by PermissionRequest hook".
4. A keystroke typed at the terminal while the hook is pending is queued and applied only
   after the hook returns. So the daemon releases the hook with an empty response the moment
   the PTY wrapper sees any human keystroke; the queued keystroke then answers the dialog
   within a fraction of a second. No idle timer, no hold-time heuristic. Sessions without the
   wrapper get a fixed hold, long enough for a phone round trip, then release (120 s,
   `--hold-secs`); wrapped sessions hold until a keystroke, at most 540 s
   (`--wrapped-hold-secs`), below the hook timeout. Both end when the hub has been gone for
   10 s, long enough for a link that flaps or a hub that restarts to return, and until it is
   back a new request goes to the terminal at once; a spawned session has no terminal, so its
   requests wait for the hub. Deny carries a message the model sees
   ([[EXP-20261019-cqpw0d]]).
5. The per-hook `timeout` is enforced to the second (default 600 s); on cancel the terminal
   dialog simply stays. The daemon sets a large timeout and relies on the release rule.

Measured in [[EXP-20261016-rq1401]]. The `Notification` hook for `permission_prompt` arrives only after
the PermissionRequest hook returns, so the PermissionRequest itself is the push trigger.
PreToolUse is wired the same way for tools that would not show a dialog, so a future policy
engine can gate them too; in phase 1 it only records.

### Question from Claude
AskUserQuestion is a tool, so PreToolUse and then PermissionRequest fire with the questions in
the input. Either hook can answer it ([[EXP-20261016-rq1404]]): return allow with `updatedInput` equal to
the original input plus an `answers` map from question text to the answer: one label, an
array of labels for a multi-select question, or any free text when the person types their
own answer ([[RUN-20261017-e1d84z]], [[RUN-20261017-e35g6f]]). The tool returns at once and no
dialog is shown. saarthi uses the PermissionRequest path so the
request is held and released exactly like a permission. The tool does not exist in `-p` mode,
so spawned sessions never block on it. Once the hold has ended, Claude Code waits on its own dialog; clients
find the question still open in the transcript and send `AnswerQuestion`, and for a session
under `saarthi run` the node types the answer into the dialog through the wrapper (ADR-0091,
[[EXP-20261216-qbhtsh]]).

### Prompt and interrupt
A prompt goes hub to daemon to the session's messaging socket ([[RUN-20261017-dp90a6]]):
`~/.claude/sessions/<pid>.json` names `/tmp/cc-socks/<pid>.sock`, and one newline-delimited
JSON line `{"type":"user","message":{"role":"user","content":...}}` from a process of the
same user becomes a user turn, queued behind the current one, with no keystrokes and no
wrapper. This works for sessions started by hand as well, so prompting does not depend on
the PTY wrapper at all. A session in bypass-permissions mode holds such messages for
approval at its terminal, and the daemon reports that state instead of pretending the
prompt landed, judging it from the permission mode of the session's latest hook
(ADR-0022); `crossSessionInbound: accept` in the session's settings lifts the hold for
sessions saarthi starts.

Since ADR-0027 that is the path for sessions saarthi did not start. A session under the
wrapper gets its prompt typed into the PTY instead, text then Enter, so Claude Code sees a
typed prompt and the model answers its user, not a peer; the client says which path a
session has before sending. [[EXP-20261025-25f4bf]] checks typed prompts while idle, while a
turn runs (Claude Code queues typed input) and in bypass mode.

A prompt sent while the session works can instead be queued on the node (ADR-0062): the
node holds it, reports the session's queue as a daemon `queue` event, and delivers the
oldest when the session is next idle, one per turn; `Unqueue` sends one at once or drops
it.

An interrupt has no socket message type, so it goes hub to daemon to PTY and needs the
wrapper. The sequence that works ([[EXP-20261016-rq1403]]): Escape to interrupt, pause, Ctrl-U to
empty the input box (Claude Code refills it with the interrupted prompt), then, if a new
prompt follows, text and Enter. No Stop hook fires for an interrupted turn, so the daemon
marks the turn ended itself. Kill is a signal to the wrapped process. Sessions without the
wrapper reject interrupt with a clear reason that the client shows, unless they were
spawned: the spawner interrupts those over their input.

Every `CLAUDE*` environment variable must be stripped before the wrapper starts a session, and
the working directory must already be trusted: the trust dialog cannot be driven through the
PTY. The wrapper never parses terminal output for state; the TUI positions text with cursor
moves and the text is unreliable. Hooks and the transcript are the only sources of truth.

### Spawn (phase 2, sandboxed in phase 3)
Built so far (ADR-0034, ADR-0038, ADR-0039): steps 1 to 3 with the token choice, without
the proxy; on exit the node only reports the end.

1. Client picks a node, a directory from that node's allowed roots, a token (the node's
   default unless changed), and a launch profile. The allowed roots are configured on the node and reported to the hub.
2. Hub looks up the token by name (ADR-0039), refusing one it does not hold, sends the
   token with the spawn command, and records the token's name on the session once the
   node has started it.
3. Daemon prepares the state directory, provisions the sandbox if the profile asks for
   one, and starts `claude -p --input-format stream-json --output-format stream-json`
   with the profile's `CLAUDE_CONFIG_DIR` and the token as `CLAUDE_CODE_OAUTH_TOKEN` (or a
   dummy, when the profile's proxy adds the token). One process serves many turns, keeps
   context, idles between them and exits when stdin closes ([[EXP-20261016-rq1405]]). Permission requests
   arrive through the same PermissionRequest hook as everywhere else and an allow from the
   hook runs the tool ([[EXP-20261016-rq1401]]); no MCP permission tool is needed. Every turn re-emits
   `init` and a `rate_limit_event`.
4. On exit the daemon wipes the state directory, deprovisions a throwaway sandbox or stops
   a persistent one, drops the token from memory, and reports the end. Nothing goes back
   to the hub: the token does not change.

Resume works by session id in both directions, so a terminal session can be continued
headless and a spawned one can be attached at a terminal later. Headless, it continues
the same session in place ([[EXP-20261106-62st4b]]); the hub's `Resume` sends the node
the directory from its record, and the spawner runs it with `--resume` (ADR-0036). A node
without the transcript asks the hub for its copy with `SessionTranscript` and writes it
back first, into the launch profile the hub names (ADR-0059). `claude --bg` is the
alternative for sessions the person may want to `attach` to: Claude Code keeps the process
and offers `logs`, `stop` and `rm`, but its output is a terminal stream, so the daemon still
relies on hooks and the transcript.

## Data model

Hub tables, all keyed by hub-assigned ids with the node's own ids stored alongside. Built
so far, in `crates/hub/migrations/`: `nodes`, `sessions`, `events`, `health`, `pending`
and `claude_tokens`; the rest come with tailnets and profiles at the hub.

- `nodes`: id, name, tailnets, last seen, capabilities, allowed spawn roots, profiles.
- `claude_tokens`: name, fingerprint, first seen, expiry set by hand, reminded, the
  latest usage windows seen under it (ADR-0042), and its default model (ADR-0079); never the token (ADR-0039). Each node's
  default token is a column of `nodes`.
- `profiles`: name, node, backend, policy JSON.
- `sessions`: id, node, token name, profile, harness, cwd, started, ended, how it was
  started (wrapper, bare, spawned), transcript path.
- `events`: id, session, sequence, time, kind, payload JSON, and the line id of a
  transcript line or usage update, unique per session. Append-only. Payloads are
  redacted of any Claude token before they are written.
- `pending`: open permission requests and questions, with how each ended and the
  resolution a client sent.
- `health`: node, time, metric, value.

SQLite is the database, not one of several: search is a contentless FTS5 index (ADR-0063),
and the queries use `json_each` and triggers.

## Network and auth

The hub, the nodes and the clients may each live on a different tailnet. The end state
is that every part embeds tsnet: the hub holds one identity per tailnet it serves, and
each node and client holds an identity on the hub's tailnet, next to whatever tailnet the
host already uses for other things. Nothing relies on the host's tailscaled.

Phase 1 is simpler: everything on one tailnet through the host's tailscaled and the
Tailscale app on the phone, with pre-shared tokens read from one file for nodes and one
for clients (`--node-tokens`, `--client-tokens`), and the hub also recording each peer's
tailnet identity. The hub and daemon get a transport boundary from day one, a
listener and a dialer, so the embedded tsnet lands later without touching the services.

Phase 3 lands it for the hub and the node (ADR-0048, [[EXP-20261112-rq8kgc]]). The crate
`saarthi-tailnet` wraps one libtailscale identity: libtailscale's connections are stream
sockets, so tonic serves those accepted on the tailnet through `serve_with_incoming` and
dials through `connect_with_connector`, with the blocking C calls on threads of their own.
The hub serves on every tailnet it is given and keeps its TCP listener, which the phone,
`ctl` and the tests use; a node with `--tailnet` dials the hub only through its own
identity. A first join takes an auth key file; the state directory carries the identity
after. A start from saved state returns before the hub's name resolves, so the first dial
can fail and the link's backoff retries it.

The phone follows (ADR-0049, [[EXP-20261113-1h4ztf]]): libtailscale cross-built for arm64
Android as a shared library beside the core, with a Go file of ours that gives netmon the
interfaces from `getifaddrs` (the app sandbox denies netlink) and tsnet a directory for
its log state. A hub in the app's settings with an auth key is reached only through an
identity of the app's own on that hub's tailnet, one per hub, started on the first
connect and kept for the life of the process; the key is kept encrypted under the
Android Keystore. `saarthi ctl` and `saarthi tui` still use TCP over the host's tailnet.

The realistic libraries, checked on 2026-10-16:

- **libtailscale**: full tsnet, multiple handles per process, NAT traversal, certs via
  the local API. Costs a Go toolchain and cgo in the build. [[EXP-20261016-rq1406]] settled the shape:
  a `buildGo127Module` derivation (libtailscale needs Go 1.27) builds the static archive
  with `-buildmode=c-archive`; a hand-written sys crate reads `LIBTAILSCALE_LIB_DIR` and
  links `static=tailscale` plus the CoreFoundation and Security frameworks on Apple
  targets. The published `libtailscale-sys` crate is not used, since its build script runs
  `go build` and downloads modules. Built and run on aarch64-darwin and, through the remote
  builder, x86_64-linux; archive about 27 MB. For Android it builds only as a shared
  library, cross-built with the NDK (ADR-0049).
- **tailscale-rs**, Tailscale's pure Rust tsnet: clean build, but an experimental
  preview with no TLS certs, weaker NAT traversal, and no Android support yet.

Hub and node take libtailscale in phase 3. The phone must embed tsnet as well, decided
2026-10-17: the Tailscale app on the phone may be joined to a different tailnet than the
hub's, and the app cannot hold two. Until phase 3 it uses the Tailscale app on the hub's
tailnet. The Android path is libtailscale cross-built with the NDK inside the client core's
aar; tailscale-rs is the fallback if it gains Android support first. That cross-build is
a phase 3 spike of its own.

## Repository layout

```
saarthi/
  flake.nix              flake-parts; rust toolchain, protobuf, go, android sdk
  Cargo.toml             workspace
  crates/
    proto/               .proto files and the rust generated from them, committed so that no
                         build needs protoc; a test holds the two together
    client/              saarthi-client: the control service with a token on every call,
                         for apps, ctl and core (phase PHS-20261126-f3e51h item 14)
    tailnet/             embedded tsnet: libtailscale for the hub and node
    hub/
    node/
    core/                uniffi client core
    uniffi-bindgen/      generates the Kotlin bindings for core
    xtask/               the repository's chores: `cargo xtask bump` and `cargo xtask tokens`
  design/
    tokens.json          the colours, type, space, radii, motion and glyphs (ADR-0097)
    tokens.css           written from it, as are the app's `Tokens.kt` and `tokens.xml` and
                         the TUI's `tokens.rs`
    candidates/          four designs to choose from, each in the same roles; three go when one is
                         chosen
  android/               compose app, a module per part (ADR-0077)
    core/                the core's bindings and native libraries, the shared connection
    ui/                  theme, shared pieces, fonts
    agents/ yajna/ machines/   a workspace each
    app/                 the shell: activity, bar, switcher, panes, settings, push
  .github/workflows/     the user guide to GitHub Pages
  nix/
    hub-module.nix       nixos module, `nixosModules.saarthi-hub`
    node-module.nix      home-manager module (launchd and systemd), `homeModules.saarthi-node`
    module-tests.nix     their evaluation tests, `checks.modules`
  docs/
    guide/               the user guide (mdBook, ADR-0033), `nix build .#docs`
```

The hub, the node, the command line and the app have one version, the workspace's in
`Cargo.toml`: the crates inherit it, `flake.nix` and the app's Gradle build read it there
(the app's version code is `major * 1,000,000 + minor * 1,000 + patch`), and
`cargo xtask bump <version>` raises it with `Cargo.lock`. `checks.version` holds them to it.

A colour is to be written in one place, `design/tokens.json`, in the DTCG format (ADR-0097).
`cargo xtask tokens` writes from it `Tokens.kt` for the app, `tokens.xml` for Android's
resources, `tokens.rs` for the TUI and `tokens.css` for the web. The accent of the app and its
icon, of the TUI, of the admin page and of this guide comes from there, with a second value for
light pages; their other colours follow as each is rebuilt. All four are committed, and a
test in `checks.workspace` fails where one is not what the file says.

The project flake is a path input of the root flake with nixpkgs following the root, and
it already uses flake-parts. Its default shell has the Rust toolchain from nixpkgs; the
Android SDK, NDK, emulator and a Rust toolchain with the Android target are in
`nix develop .#android` (ADR-0024); it may add inputs of its own, such as crane or rust-overlay,
followed by `nix flake lock` at the root. Rust, protoc, Go, and the Android SDK all exist
in nixpkgs. The Android SDK needs an unfree licence accepted in the nixpkgs config. The
nix modules live here and are their source of truth (ADR-0041): neusis imports them and
keeps only what is its own, the secrets, the data volume and ntfy.

## Notebooks, a terminal and voice

The app is also the owner's lab notebook client (`docs/notebooks.md`). A node lists local
HTTP services, each on a unix socket, starting one on demand, and the hub relays a
client's requests to them over the node's link, the node dialling back a stream per
request (ADR-0052); yajna's per-user `yajna serve` is the first. The app shows notebooks
in a web view over that relay, with native screens for new projects, reviews and bench
work (ADR-0053); the web view's event streams go over a bridge the app supplies, an
`EventSource` carried over a message port (ADR-0056), which also carries requests with a
body; an answer to a range request is handed to the web view at its offset (ADR-0058). *New project*
spawns yajna's interview command in a lab notebook (ADR-0060). A spawned session asks its questions
through a tool the node serves it over MCP, held as pending questions like `AskUserQuestion`'s, and
reports how full its context is after each turn (ADR-0061). What a session changed is
yajna's to serve (ADR-0095): the app opens `/s/<session id>/changes` of a service named
`changes`, where the session's node lists one, and has no *Changes* entry otherwise. A node started with `--terminal` attaches a client's terminal stream to a
shell held on its machine (ADR-0054, ADR-0078); the hub joins the client's `Terminal` stream to the
`TerminalStream` the node dials back. The shells are kept by `saarthi-node shells serve`, a
per-user holder apart from the node (a service of its own under the node module, else
started by the node), reached over a unix socket: each a login shell under a PTY with its
screen in libghostty-vt and 10,000 lines of scrollback, until it exits or is killed. A
client attaching gets the screen as VT from libghostty-vt's formatter, then the live output;
several may be attached at once; hanging up only detaches. A client's `Terminal` stream
names the shell to attach to (`TerminalUp.shell_id`, empty for a new one) and learns the
shell's id first; `ListShells` and `KillShell` reach the node's holder as node commands.
The same node runs a client's command with no terminal (ADR-0084), as `ssh host command`
does: the hub joins the client's `Exec` stream to the `ExecStream` the node dials back after
`OpenExec`; the node runs it with `$SHELL -c` in the owner's home, in a process group of its
own, stdin down, stdout and stderr up apart, then its exit status; the client leaving hangs
the group up. `saarthi connect host` is a shell over `Terminal` in this terminal (raw mode,
resizes, `~.`); `saarthi connect host command` and `saarthi cp` (`cat` for a file, `tar` for
folders) are commands over `Exec`, so rsync and git take `saarthi connect` as their ssh. Cedar
puts `Exec` beside `Terminal` in the `shell` group. The app keeps the screen in libghostty-vt behind a
JNI shim, statically linked, and draws its cells on a canvas each frame it changed
([[EXP-20261114-raqjf0]]); the soft keyboard types into a view whose input connection
keeps no text, so each key and commit goes to the shell as it comes. Push to talk and spoken replies work in every
session (ADR-0055); dictation uses Android's recognizer, in one continuous session where it has
one, from a tap to the next or while the mic is held, and lands at the prompt's cursor
(ADR-0070, ADR-0073, ADR-0074). Photos from the phone go with a prompt: the node saves them where the session
can read them and names their paths in the text, and its hooks let that session read them
without asking (ADR-0071).

## Phases

The project page's *Progress* checklist tracks how far each phase has got.

### Phase 0: spikes
Done on 2026-10-16, one experiment page each under the project's `experiments/`; findings
are folded into the sections above. [[EXP-20261016-rq1401]] hook round trip, [[EXP-20261016-rq1402]] transcript
shapes and rate limits, [[EXP-20261016-rq1403]] PTY injection, [[EXP-20261016-rq1404]] AskUserQuestion,
[[EXP-20261016-rq1405]] headless multi-turn, resume and background sessions, [[EXP-20261016-rq1406]] libtailscale
under Nix, [[EXP-20261016-rq1407]] mxc seatbelt, [[EXP-20261016-rq1408]] credential leasing, [[EXP-20261016-rq1409]] GPU
metrics on macOS. Throwaway code is under `spikes/`. The open questions it left were closed
on 2026-10-17 with follow-up runs on [[EXP-20261016-rq1402]], [[EXP-20261016-rq1404]], [[EXP-20261016-rq1405]], [[EXP-20261016-rq1407]]
and [[EXP-20261016-rq1408]], the last of which changed the credential model to grants and slots.

### Phase 1: watch and intervene

The daemon, the hub, the proto crate, the client core, the Android app, and the nix
modules, all minimal. Done when, from the phone:

- every node and every live session is listed, with the conversation streaming live;
- a permission dialog can be allowed or denied, and falls through to the terminal when
  ignored;
- a question from Claude can be answered;
- a session under the wrapper can be prompted and interrupted;
- a notification arrives when a session blocks or finishes;
- health shows as a chart per node.

Host tailscaled, one tailnet, pre-shared tokens, SQLite. The adapter trait exists with
one implementation. The credential store exists only for peer tokens.

### Phase 1.5: fit for daily use

What using the phase 1 app for a day asked for (the owner's notes of 2026-10-25,
ADR-0027 to ADR-0030):

- the app's reconnect bug ("Hub object has already been destroyed");
- prompts typed into the PTY for wrapped sessions, the socket only for the rest
  ([[EXP-20261025-25f4bf]]);
- `saarthi-node serve --ignore-cwd <glob>`, so the live checks' throwaway sessions under
  `target/live-work-*` never reach the live hub;
- an `ended` notification and `--no-notify <kind>` on the hub;
- an alert when a rate-limit window is used too fast, nearly used up or used up
  (ADR-0032);
- time and tokens per turn, totals per session, cost from a price table in the hub
  ([[EXP-20261025-25f8mm]]), and the account's rate-limit utilisation as health metrics
  from the usage endpoint, with the access token read, never written
  ([[EXP-20261025-25f6vm]]);
- the prompt bar and the person's turns designed properly.

Done when the owner has used the app for a week against ghost001 without reaching for
`saarthi ctl` or the terminal for anything it covers.

### Phase 2: launch and own sessions

Built in the order of ADR-0034: spawn and kill under the node's own login first, then
resume and history, then named setup-tokens chosen at spawn (ADR-0039).

- Spawn a headless session on a node in a chosen directory, from the phone, under the
  `host` profile.
- Kill any session.
- Named setup-tokens from the hub's secrets, a default per node, a token chosen at
  spawn time, expiry reminders (ADR-0039).
- Resume a finished session by id.
- Session history browsing in the client: past runs, their events, cost.

### Phase 3: confinement and many networks

- Sandbox runtime through mxc: bubblewrap and seatbelt profiles with filesystem and
  secret policy; persistent workspaces.
- Embedded tsnet in hub and node through libtailscale; tailnet auth keys in the
  credential store; hub on its own tailnet.
- libtailscale cross-built for Android with the NDK and embedded in the client core, so
  the phone joins the hub's tailnet regardless of what the Tailscale app is joined to.
- Policy rules on PreToolUse: auto-allow by tool, node, and path.
- A second adapter, terminal-level, for a harness without hooks.

### Phase 4: autonomous starts and more clients

- Micro VM and container backends; network policy with an egress proxy that injects
  secrets so the sandbox never holds them.
- Triggers: inbound messages and scheduled scrape jobs that start background sessions,
  always under a sandbox profile.
- Web and iOS clients over the same core.
- Integrations into other apps through the control service.

### Notebooks, a terminal and voice

Beside the numbered phases, in the order of `docs/notebooks.md`: the service relay and
yajna's notebooks in a web view, new projects, the terminal, voice, then bench work on
yajna's run sheets.

## Open questions
None left from phase 0. New ones go here as they come up.

