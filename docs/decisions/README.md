# Decisions

One architecture decision record per file, `ADR-0001-short-title.md`, numbered in order
and never renumbered. A decision that changes an earlier one supersedes it; both stay.

ADR-0001 to ADR-0012 record the owner's answers in `../architecture-questions.md`
(2026-10-16); ADR-0013 to ADR-0018 the choices the phase 0 experiments settled; the rest
were made while building phase 1 (ADR-0024 to ADR-0026 with the owner's choices for
step 5); ADR-0027 to ADR-0032 came from using the app, with the owner's answers of
2026-10-25 (phase 1.5); ADR-0033 is the user guide (2026-10-26); ADR-0034 plans phase 2
with the owner's answers of 2026-11-06, ADR-0035 follows their first use of it,
ADR-0036 is step 2, history and resume, and ADR-0037 fixes spawned sessions' permission
requests and adds a permission mode to a spawn. ADR-0038 starts phase 3 with sandboxed
spawns, with the owner's answers of 2026-11-07.

The status is the one in the file. A decision that changes an earlier one names it under
*Amends* or *Supersedes*, and the earlier one's status names it back, from when the later one is
written: its own status says whether it is accepted. A dated *Note* at a record's head says what
has become of it since; the decision's own text is left as it was taken.

| ADR | Decision | Status |
|-----|----------|--------|
| [ADR-0001](ADR-0001-observe-through-hooks-and-transcript.md) | Observe sessions through hooks and the transcript, drive them through a PTY wrapper, and spawn headless sessions in phase 2 | accepted |
| [ADR-0002](ADR-0002-phase-1-intervention.md) | Phase 1 intervention is allow or deny, answering questions, interrupting and prompting | accepted |
| [ADR-0003](ADR-0003-node-daemons-and-one-hub.md) | One daemon per node keeps an outbound link to one hub on the tailnet; clients talk only to the hub | accepted; amended by ADR-0080 |
| [ADR-0004](ADR-0004-tailnet-and-pre-shared-tokens.md) | Tailnet only with pre-shared tokens, moving to embedded tsnet on many tailnets | accepted; amended by ADR-0109 |
| [ADR-0005](ADR-0005-grpc-with-separate-node-and-control-services.md) | gRPC and protobuf on the wire, with separate node and control services | accepted; amended by ADR-0103 |
| [ADR-0006](ADR-0006-sqlite-in-the-hub.md) | SQLite in WAL mode inside the hub keeps the full event stream, with Postgres later | accepted |
| [ADR-0007](ADR-0007-health-as-a-time-series.md) | Node health is a time series sampled every 30 seconds | accepted; amended by ADR-0101 |
| [ADR-0008](ADR-0008-push-through-ntfy.md) | Push notifications go through a self-hosted ntfy | accepted |
| [ADR-0009](ADR-0009-rust-core-under-compose.md) | A Rust client core through UniFFI under a Compose app | accepted |
| [ADR-0010](ADR-0010-agent-adapter-trait.md) | A thin agent adapter trait with Claude Code as its one implementation | accepted; not built; superseded by ADR-0100 |
| [ADR-0011](ADR-0011-humans-decide-in-phase-1.md) | Only humans decide in phase 1; policy rules come later | accepted |
| [ADR-0012](ADR-0012-nix-modules-in-the-project.md) | The hub and node Nix modules live in the project until they move to neusis | superseded by ADR-0041 |
| [ADR-0013](ADR-0013-permission-request-hook-with-keystroke-release.md) | The PermissionRequest hook is the permission callback, held and released on a keystroke | accepted |
| [ADR-0014](ADR-0014-prompts-over-the-messaging-socket.md) | Prompts go over Claude Code's messaging socket; interrupts over the PTY | accepted; amended by ADR-0027 and ADR-0034 |
| [ADR-0015](ADR-0015-libtailscale-through-a-hand-written-sys-crate.md) | libtailscale is linked through a hand-written sys crate built by Nix | accepted; amended by ADR-0098 |
| [ADR-0016](ADR-0016-the-phone-embeds-tsnet.md) | The phone embeds tsnet as well | accepted |
| [ADR-0017](ADR-0017-sandbox-through-mxc.md) | Sandboxed sessions run through mxc behind a Containment trait | accepted; the trait is not built, mxc is called directly and for seatbelt only; superseded by ADR-0105 |
| [ADR-0018](ADR-0018-credentials-as-leased-slots.md) | Agent credentials are grants the hub leases to nodes as slots | superseded by ADR-0039 |
| [ADR-0019](ADR-0019-event-seq-from-the-clock.md) | A node numbers its events from the time in microseconds | accepted; amended by ADR-0101 |
| [ADR-0020](ADR-0020-dedup-transcript-lines-by-id.md) | The hub stores a transcript line once per session by its uuid | accepted; amended by ADR-0090, ADR-0101 |
| [ADR-0021](ADR-0021-client-tokens-and-rc2s2-ctl.md) | Clients authenticate with their own token file, and `rc2s2 ctl` stands in for the phone | accepted; superseded in part by ADR-0081; amended by ADR-0082, ADR-0103 |
| [ADR-0022](ADR-0022-held-prompts-reported-from-permission-mode.md) | A prompt to a session that bypasses permissions is reported as held, from the session's permission mode | accepted |
| [ADR-0023](ADR-0023-wrapper-socket-and-terminal-replies.md) | Wrappers reach the daemon over a per-user unix socket, and terminal replies are not keystrokes | accepted; amended by ADR-0034 |
| [ADR-0024](ADR-0024-android-toolchain-through-the-project-flake.md) | The Android toolchain comes from the project flake, in a shell of its own | accepted |
| [ADR-0025](ADR-0025-push-to-a-configurable-ntfy-topic.md) | The hub pushes to a configurable ntfy topic, a local ntfy in development | accepted |
| [ADR-0026](ADR-0026-unifiedpush-through-the-ntfy-app.md) | The phone receives pushes through UnifiedPush, with the ntfy app as distributor | accepted; amended by ADR-0075 |
| [ADR-0027](ADR-0027-prompts-through-the-pty-when-wrapped.md) | A prompt is typed into the PTY when the session runs under the wrapper; the socket stays for the rest (amends ADR-0014) | accepted |
| [ADR-0028](ADR-0028-the-node-ignores-sessions-by-directory.md) | The node ignores sessions whose working directory matches a pattern | accepted |
| [ADR-0029](ADR-0029-notify-on-held-requests-finished-turns-and-ended-sessions.md) | The hub notifies on held requests, finished turns and ended sessions, each kind switchable | accepted |
| [ADR-0030](ADR-0030-usage-turn-time-rate-limits-and-cost-in-the-app.md) | Usage, turn time, rate-limit utilisation and cost come from the daemon's events and the usage endpoint | accepted |
| [ADR-0031](ADR-0031-the-node-keeps-the-machine-awake-while-a-session-is-busy.md) | The node keeps the machine from idle-sleeping while a session is busy, when asked | accepted |
| [ADR-0032](ADR-0032-the-hub-alerts-when-a-rate-limit-runs-out-early.md) | The hub pushes an alert when a rate-limit window is used too fast, nearly used up or used up | accepted |
| [ADR-0033](ADR-0033-a-user-guide-on-github-pages.md) | A user guide on GitHub Pages, built by Nix with mdBook in yajna's theme | accepted |
| [ADR-0034](ADR-0034-phase-2-spawns-headless-sessions-under-the-node-s-own-login-first.md) | Phase 2 spawns headless sessions under the node's own login first, leases last | accepted; amended by ADR-0061, ADR-0114 |
| [ADR-0035](ADR-0035-a-spawned-session-may-start-idle-and-in-a-new-directory.md) | A spawned session may start idle, and in a directory the spawn creates | accepted |
| [ADR-0036](ADR-0036-history-and-resume-in-place.md) | Session history on one screen, and finished sessions resumed in place | accepted; amended by ADR-0059 |
| [ADR-0037](ADR-0037-spawned-sessions-carry-the-node-hooks-and-a-permission-mode.md) | Spawned sessions carry the node's hooks, and a spawn picks a permission mode | accepted; amended by ADR-0114, ADR-0115 |
| [ADR-0038](ADR-0038-sandboxed-spawns-on-seatbelt-with-a-long-lived-token.md) | Sandboxed spawns on seatbelt, under launch profiles from the node's config, with a long-lived token | accepted; amended by ADR-0105 |
| [ADR-0039](ADR-0039-sessions-run-under-named-setup-tokens-the-hub-holds.md) | Sessions run under named `claude setup-token` tokens the hub holds, not leased slots | accepted; amended by ADR-0051, ADR-0079, ADR-0082, ADR-0103 and ADR-0108 |
| [ADR-0040](ADR-0040-the-project-is-renamed-saarthi.md) | The project is renamed saarthi, "Guiding agents to victory", all the way down | accepted |
| [ADR-0041](ADR-0041-the-nix-modules-live-here-as-their-source-of-truth.md) | The hub and node Nix modules live in this repo as their source of truth | accepted |
| [ADR-0042](ADR-0042-a-token-s-usage-comes-from-the-sessions-under-it.md) | A Claude token's usage comes from the sessions that run under it | accepted; amended by ADR-0043 and ADR-0051 |
| [ADR-0043](ADR-0043-usage-probes-keep-every-account-fresh.md) | Usage probes keep every account's usage fresh, half-hourly | accepted |
| [ADR-0044](ADR-0044-a-bad-optional-setting-costs-that-setting-not-the-process.md) | A bad optional setting costs that setting, not the process | accepted |
| [ADR-0045](ADR-0045-keep-awake-on-linux-holds-a-logind-inhibitor.md) | Keep-awake on Linux holds a logind inhibitor | accepted |
| [ADR-0046](ADR-0046-a-terminal-session-follows-the-node-s-default-account.md) | A terminal session follows the node's default account | accepted; amended by ADR-0051 and ADR-0079 |
| [ADR-0047](ADR-0047-a-terminal-dashboard-not-a-terminal-app.md) | A terminal dashboard, not a terminal app | superseded by ADR-0083 |
| [ADR-0048](ADR-0048-the-hub-and-the-node-embed-tsnet-beside-plain-tcp.md) | The hub and the node embed tsnet beside plain TCP | accepted; amended by ADR-0080 and ADR-0098 |
| [ADR-0049](ADR-0049-the-phone-holds-a-tailnet-identity-per-hub.md) | The phone holds a tailnet identity per hub | accepted |
| [ADR-0050](ADR-0050-a-sandbox-reaches-the-claude-api-through-the-node-holding-a-dummy.md) | A sandbox reaches the Claude API through the node, holding a dummy token | accepted; amended by ADR-0051 and ADR-0105 |
| [ADR-0051](ADR-0051-the-hub-adds-its-claude-tokens-and-never-hands-them-out.md) | The hub adds its Claude tokens and never hands them out | accepted; amended by ADR-0108 |
| [ADR-0052](ADR-0052-the-hub-relays-a-client-s-requests-to-a-node-s-local-services.md) | The hub relays a client's requests to a node's local services | accepted; amended by ADR-0057 |
| [ADR-0053](ADR-0053-notebooks-in-the-saarthi-app.md) | Notebooks in the saarthi app | accepted; amended by ADR-0056 and ADR-0060 |
| [ADR-0054](ADR-0054-a-terminal-on-a-node-through-the-node.md) | A terminal on a node through the node | accepted; amended by ADR-0078 |
| [ADR-0055](ADR-0055-push-to-talk-and-spoken-replies-in-the-app.md) | Push to talk and spoken replies in the app | accepted; amended by ADR-0070 |
| [ADR-0056](ADR-0056-the-app-carries-a-web-view-s-event-streams-over-a-bridge.md) | The app carries a web view's event streams over a bridge | accepted; amended by ADR-0058 |
| [ADR-0057](ADR-0057-the-hub-sends-the-request-s-head-with-open-service.md) | The hub sends the request's head with `OpenService` | accepted |
| [ADR-0058](ADR-0058-the-web-view-bridge-carries-request-bodies-and-ranges-are-placed.md) | The web view bridge carries request bodies, and range answers are placed at their offset | accepted |
| [ADR-0059](ADR-0059-a-node-restores-a-transcript-from-the-hub-to-resume.md) | A node restores a transcript from the hub to resume a session | accepted; amended by ADR-0066, ADR-0099 |
| [ADR-0060](ADR-0060-a-new-project-is-a-spawned-interview-in-messages.md) | A new project from the app is a spawned interview, asked in messages | accepted; amended by ADR-0061 |
| [ADR-0061](ADR-0061-spawned-sessions-ask-through-a-question-tool-the-node-serves.md) | Spawned sessions ask through a question tool the node serves | accepted |
| [ADR-0062](ADR-0062-the-node-holds-prompts-queued-while-a-session-works.md) | The node holds prompts queued while a session works | accepted |
| [ADR-0063](ADR-0063-search-across-sessions-with-a-contentless-fts5-index-at-the-hub.md) | Search across sessions with a contentless FTS5 index at the hub, and paged sessions | accepted; amended by ADR-0101 |
| [ADR-0064](ADR-0064-pairing-through-a-link-the-phone-camera-opens.md) | Pairing through a link the phone's camera opens, and a recorded demo | accepted; amended by ADR-0109 |
| [ADR-0065](ADR-0065-deleted-sessions-stay-deleted-and-old-transcripts-can-be-dropped.md) | Deleted sessions stay deleted, and old transcripts can be dropped | accepted; amended by ADR-0099, ADR-0101 |
| [ADR-0066](ADR-0066-a-resume-catches-up-or-forks-never-merges.md) | A resume catches up or forks, never merges | accepted; amended by ADR-0099 |
| [ADR-0067](ADR-0067-a-node-serves-a-session-s-changes-through-yajna-serve.md) | A node serves a session's changes through yajna-serve | superseded by ADR-0095 |
| [ADR-0068](ADR-0068-workspaces-in-a-dark-blue-flame-app.md) | Workspaces in a dark, blue-flame app | accepted; amended by ADR-0069, ADR-0076 and ADR-0102 |
| [ADR-0069](ADR-0069-a-terminal-look.md) | A terminal look | accepted; amended by ADR-0072 and ADR-0102 |
| [ADR-0070](ADR-0070-dictation-with-android-s-recognizer.md) | Dictation with Android's recognizer | accepted; amended by ADR-0073 |
| [ADR-0071](ADR-0071-photos-saved-on-the-node.md) | Photos saved on the node | accepted |
| [ADR-0072](ADR-0072-the-prompt-box-holds-its-tools.md) | The prompt box holds its tools | accepted; amended by ADR-0102 |
| [ADR-0073](ADR-0073-push-to-talk-after-all.md) | Push to talk after all | accepted; amended by ADR-0074 |
| [ADR-0074](ADR-0074-tap-or-hold-and-a-continuous-session.md) | Tap or hold, and a continuous session | accepted |
| [ADR-0075](ADR-0075-notifications-held-from-the-hub.md) | Notifications held from the hub | accepted |
| [ADR-0076](ADR-0076-workspaces-that-stay-live.md) | Workspaces that stay live | accepted; amended by ADR-0102 |
| [ADR-0077](ADR-0077-the-app-in-modules.md) | The app in modules | accepted |
| [ADR-0078](ADR-0078-shells-that-persist.md) | Shells that persist | accepted |
| [ADR-0079](ADR-0079-a-default-model-per-claude-account.md) | A default model per Claude account | accepted; amended by ADR-0108 |
| [ADR-0080](ADR-0080-the-node-as-a-library.md) | The node as a library | accepted; amended by ADR-0094, ADR-0110 |
| [ADR-0081](ADR-0081-authorization-with-cedar.md) | Authorization with Cedar | accepted; amended by ADR-0110, ADR-0113, ADR-0120 |
| [ADR-0082](ADR-0082-identity-and-secrets.md) | Identity and secrets | accepted; amended by ADR-0109, ADR-0110 |
| [ADR-0083](ADR-0083-a-terminal-app-sharing-the-app-s-logic-through-the-core.md) | A terminal app with conversations, sharing the app's logic through the core | accepted |
| [ADR-0084](ADR-0084-ssh-and-scp-through-the-hub.md) | ssh and scp through the hub: `saarthi connect` and `saarthi cp`, over the terminal relay and a new `Exec` relay | accepted |
| [ADR-0085](ADR-0085-the-cli-through-an-agent-on-the-tailnet.md) | The CLI reaches the hub through an agent holding its own tailnet identity, by default; `--direct` for the local network | accepted; amended by ADR-0109 |
| [ADR-0086](ADR-0086-a-session-switches-account-between-requests.md) | A session switches Claude account between two requests, through the hub's relay; the hub records each account's span | accepted |
| [ADR-0087](ADR-0087-a-session-forks-onto-another-machine.md) | A session forks onto another machine from the hub's copy, its directory and home moved in every line and its project memory carried | accepted; amended by ADR-0096; superseded by ADR-0099 |
| [ADR-0088](ADR-0088-labels-as-tags-and-statistics-from-the-hubs-record.md) | Labels are the tags, set on any session and given by directory rules; statistics by project, account, model and more from per-message rows the hub keeps | accepted; amended by ADR-0101, ADR-0104, ADR-0117 |
| [ADR-0089](ADR-0089-drafts-kept-on-the-hub.md) | A session's draft prompt is kept on the hub, one per session, shared live by every client, the last write winning; Ctrl-E edits it in `$EDITOR` in the TUI | accepted |
| [ADR-0090](ADR-0090-a-node-resends-only-the-transcript-lines-the-hub-lacks.md) | A node remembers how far the hub has acknowledged each transcript and, restarted, resends only the lines past it | accepted; amended by ADR-0099, ADR-0101 |
| [ADR-0091](ADR-0091-an-open-question-is-answered-by-keys-at-a-wrapped-terminal.md) | A question whose hold has ended is found in the transcript and answered from the TUI and the app by the node typing into Claude Code's dialog at a `saarthi run` terminal | accepted |
| [ADR-0092](ADR-0092-each-answer-is-charged-to-the-account-the-relay-saw-serve-it.md) | The hub's relay records the account that served each answer by its request id, which the transcript names too; statistics charge answers by it, switch times as the fallback | accepted; amended by ADR-0108 |
| [ADR-0093](ADR-0093-the-model-pickers-follow-each-account-s-models-api-list.md) | The hub serves each account's models from the Models API; the pickers offer the aliases and every active model with its efforts; a typed switch is confirmed and leaves the user's default alone | accepted; amended by ADR-0108; amended 2026-12-28 for agents whose models are their own |
| [ADR-0094](ADR-0094-the-node-s-heavy-parts-are-cargo-features.md) | libtailscale, yajna-serve, the sandbox and libghostty-vt are features of `saarthi-node`, all on for the daemon; an app embeds the node with `default-features = false` and names what it wants | accepted; amended by ADR-0095, ADR-0110 |
| [ADR-0095](ADR-0095-the-changes-view-leaves-saarthi.md) | The changes view leaves saarthi: the app opens the service a node lists as `changes`, yajna's to serve, and has no entry without one | proposed |
| [ADR-0096](ADR-0096-what-a-fork-takes-and-how-its-paths-move.md) | A fork finds the memory where the repository keeps it, moves paths string by string and leaves the recorded prompt and environment behind; it waits for the last line and may cut a turn, and its note says so | proposed; amended by ADR-0099 |
| [ADR-0097](ADR-0097-one-file-of-design-tokens.md) | One file of design tokens, `design/tokens.json`, from which `cargo xtask tokens` writes the app's, the TUI's and the web's copies; a test holds them together | proposed; amended by ADR-0102 |
| [ADR-0098](ADR-0098-one-tailnet-crate-in-sandhi.md) | One tailnet crate and one libtailscale build, sandhi's, for saarthi too, which keeps only tonic's part; its own stays until sandhi has the phone's | proposed |
| [ADR-0099](ADR-0099-one-restore-and-a-fork-that-inherits.md) | One restore writes every resumed or forked transcript, and a fork reads its parent's lines instead of copying them | proposed; amended by ADR-0100 |
| [ADR-0100](ADR-0100-one-harness-trait-with-its-parts-behind-options.md) | A harness is one trait in a crate with no IO, what it may lack behind options, and a session is controlled in one of three ways by how it came to be | proposed; amended by ADR-0108, and for Pi, ADR-0114, ADR-0116 |
| [ADR-0101](ADR-0101-events-v2-facts-and-records.md) | A node sends facts, each an upsert, with the harness's own lines beside them as records; `seq` numbers arrivals; a turn's end follows every item of its own thread | proposed; amended by ADR-0104 |
| [ADR-0102](ADR-0102-one-design-for-phone-terminal-and-hub.md) | One design for the phone, the terminal and the hub, chosen by the owner in seven rounds: four themes, a colour for each meaning, one signature; `docs/design` describes it and tools measure its limits | proposed |
| [ADR-0103](ADR-0103-control-v2.md) | Control v2: a session by its one id, one way to fail with a typed reason, one filter, a watch that begins with all there is, what each caller may do, starts made once, and a node that can answer it while the hub is away | proposed; amended by ADR-0104, ADR-0109, ADR-0110 |
| [ADR-0104](ADR-0104-agents-within-a-session.md) | Agents within a session are facts with a state and a conversation of their own; a line says who sent it, and only a person's is a prompt; a session is not ready while its agents work | proposed |
| [ADR-0105](ADR-0105-confinement-as-three-properties.md) | Confinement is three properties, named apart; each session has a box and a state directory of its own behind one trait, seatbelt through mxc with a profile of ours and `bwrap` directly; egress is decided by rules of ours, by the node's sockets in the box's namespace on Linux and a proxy on macOS; a list does not come with the Nix daemon | proposed |
| [ADR-0106](ADR-0106-the-terminal-ui-in-the-design.md) | The TUI has the design in its cells, on the terminal's own ground unless a theme is asked for; it asks the terminal once what it can draw | proposed |
| [ADR-0107](ADR-0107-a-tag-makes-a-draft-release.md) | A tag makes a draft release: static programs for Linux, ad hoc signed ones for macOS, the app under the owner's key, checksums and where each file was built; the owner publishes it | proposed |
| [ADR-0108](ADR-0108-accounts-by-provider.md) | An account is one provider's, of one kind; what a provider needs is a row of a table at the hub; a harness says which accounts it takes, and a Claude subscription's token goes to Claude Code alone; a default account is a harness's at a node | proposed; amended 2026-12-28: a server of one's own, whose address is in the hub's file |
| [ADR-0109](ADR-0109-invites-and-the-machine-s-own-socket.md) | An invite makes every credential, and whoever joins makes the secret itself; the hub's own machine makes the first; a machine keeps its two in one file, `saarthi join`'s or `identityFile`; its node answers `control.v2` on a socket of the user's, through the hub or, while that is away, by itself | proposed |
| [ADR-0110](ADR-0110-apps-and-sessions-as-principals.md) | An app acts within its grant and a session on itself and those it started, by a socket and with no credential; every call is asked of all whom the caller acts for; a session starts another only as it is itself, and answers no request; who holds what, and what a leak costs | proposed; amended by ADR-0113 |
| [ADR-0111](ADR-0111-quotas-on-an-account.md) | A quota gives a label, a project or a client so much of an account, in points of its window or in fresh tokens; the relay counts each answer as it passes, refuses the next request with a 402, and lets requests take turns near the end | proposed; amended by ADR-0113, ADR-0117 |
| [ADR-0112](ADR-0112-the-command-line-s-verbs.md) | The command line has a verb for each thing beside `ctl`, JSON whose keys do not change, and exit codes that a script can go by; `saarthi mcp` keeps to the sessions that it started | proposed |
| [ADR-0113](ADR-0113-an-account-is-shared-with-a-person.md) | An account is shared with a person by its owner or an admin; each request is asked of the machine and of the person whom its session is for, and refused with words from the moment that it ends; they see how full it is and the quotas that hold them; a quota can be a person's, and an account's owner sets quotas on it | proposed; amended by ADR-0117 |
| [ADR-0114](ADR-0114-a-repository-that-nobody-trusted.md) | A session without a terminal follows a repository's settings, hooks and servers only where its person trusted the folder, in Claude Code or from the phone after seeing what it would run; what was trusted is remembered by its content and asked again when it changes; our hooks stay | proposed |
| [ADR-0115](ADR-0115-the-hook-port-hears-its-own-user.md) | The hook port hears the programs of the node's own user and no web page, by what the system says of the other end of a connection; no hook changes; who takes the port while the node is away is not kept out | proposed |
| [ADR-0116](ADR-0116-codex-by-its-own-protocol-in-a-sandbox.md) | Codex runs by its own app-server and not over ACP, under a sandboxed profile alone, in a folder that is always untrusted, and asks before every command and every change; an API key is given on its stream; what a ChatGPT login at the hub would take is asked and not answered | proposed |
| [ADR-0117](ADR-0117-a-label-says-who-set-it.md) | A label says who set it, a rule names a home or a repository and is somebody's, and no label takes a session out of a quota | proposed |
| [ADR-0118](ADR-0118-what-one-touches-becomes-what-comes.md) | What one touches becomes what comes: a title, a pane's border and a row travel and nothing else; a sheet is a part of the page and no window of its own; a touch that sends is felt | proposed |
| [ADR-0119](ADR-0119-a-session-says-which-commands-it-takes.md) | A session says which commands it takes: its agent is asked as the menu at a slash opens, what does not work is left out, and all of it is text to show | proposed |
| [ADR-0120](ADR-0120-a-command-that-is-the-persons-own-is-taken-from-them-alone.md) | A prompt that acts as the person themselves is taken from the person whose session it is, and from nobody else | proposed |

Each record:

```markdown
# ADR-0001: <the decision, as a sentence>

Status: proposed | accepted[; amended by ADR-xxxx] | superseded by ADR-xxxx
Date: YYYY-MM-DD
Amends: ADR-xxxx            (or Supersedes, where it does)

## Context
What forced the decision, and the alternatives considered.

## Decision
What was chosen.

## Consequences
What follows, good and bad.
```
