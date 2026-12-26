-- The hub's record since `saarthi.event.v2` (ADR-0099, ADR-0101). A database from before it, whose
-- history is in `migrations-v1/`, is read once, by `saarthi-hub migrate-v1`, into a new file made here.
-- What a payload says is read out of it as it arrives (`record.rs`); no trigger and no query does.

CREATE TABLE nodes (
  id                   TEXT PRIMARY KEY,     -- hub-assigned
  name                 TEXT NOT NULL UNIQUE, -- from the node's token, not its own claim
  version              TEXT NOT NULL,
  first_seen_ms        INTEGER NOT NULL,
  last_seen_ms         INTEGER NOT NULL,
  -- The node's own numbering on its link (ADR-0019): what it sends again up to here is passed over.
  last_seq             INTEGER NOT NULL DEFAULT 0,
  -- The account its spawned sessions run under when none is picked; empty for its own login.
  default_account      TEXT NOT NULL DEFAULT '',
  tailnet              TEXT NOT NULL DEFAULT '',
  tailnet_peer         TEXT NOT NULL DEFAULT '',
  app                  TEXT NOT NULL DEFAULT '' -- `client:<name>` for one embedded in an app
);

CREATE TABLE sessions (
  n                 INTEGER PRIMARY KEY AUTOINCREMENT, -- names its events and records, below
  id                TEXT NOT NULL UNIQUE,    -- its one id, `s_…`
  node_id           TEXT NOT NULL REFERENCES nodes(id),
  harness           TEXT NOT NULL,
  harness_session   TEXT NOT NULL,           -- the harness's own id for it
  cwd               TEXT NOT NULL,
  transcript_path   TEXT NOT NULL,
  launch            TEXT NOT NULL,
  pid               INTEGER NOT NULL,
  account_label     TEXT NOT NULL,
  status            TEXT NOT NULL,
  started_ms        INTEGER NOT NULL,
  ended_ms          INTEGER,
  profile           TEXT NOT NULL DEFAULT '', -- the launch profile (ADR-0038); empty for the host
  account           TEXT NOT NULL DEFAULT '',
  permission_mode   TEXT NOT NULL DEFAULT '',
  prompt_suggestion TEXT NOT NULL DEFAULT '',
  background_tasks  BLOB NOT NULL DEFAULT X'', -- length-delimited saarthi.event.v1.BackgroundTask
  caps              BLOB NOT NULL DEFAULT X'', -- a saarthi.event.v2.Caps
  at_dialog         INTEGER NOT NULL DEFAULT 0, -- one waits for the person at its terminal
  -- The hub's own.
  launched_by       TEXT NOT NULL DEFAULT '', -- `client:<name>` or `node:<name>` (ADR-0082)
  labels            TEXT NOT NULL DEFAULT '{}',
  bounds            BLOB NOT NULL DEFAULT X'', -- what it is held to at every start, a saarthi.control.v2.Bounds
  lent              TEXT NOT NULL DEFAULT '[]', -- what it was lent, by the names alone
  -- Kept as facts arrive.
  title             TEXT NOT NULL DEFAULT '',
  title_source      TEXT NOT NULL DEFAULT '',
  git_branch        TEXT NOT NULL DEFAULT '',
  first_prompt      TEXT NOT NULL DEFAULT '', -- its opening
  last_reply        TEXT NOT NULL DEFAULT '', -- the opening of the latest
  model             TEXT NOT NULL DEFAULT '', -- as an answer or a switch last said, and the effort with it
  effort            TEXT NOT NULL DEFAULT '',
  last_turn         BLOB NOT NULL DEFAULT X'', -- how the last that ended did, a saarthi.control.v2.LastTurn
  usage             TEXT NOT NULL DEFAULT '', -- token totals by model and length of prompt, JSON; outlive its lines
  state             BLOB NOT NULL DEFAULT X'', -- the saarthi.event.v2.State its patches add up to
  thinned_ms        INTEGER NOT NULL DEFAULT 0, -- its lines up to then were dropped by retention, and are not taken again
  lines             INTEGER NOT NULL DEFAULT 0, -- how many it ever had: none, and History leaves it out
  reading           INTEGER NOT NULL DEFAULT 0, -- how often `reindex` changed its events since they were first read
  last_seq          INTEGER NOT NULL DEFAULT 0, -- the last given to one of its events; none is given twice
  -- Lineage: `parent_id` is what History shows and outlives the rest. A fork reads its first events
  -- and records through `inherits`, up to the seq `upto`, and its own come after.
  parent_id         TEXT NOT NULL DEFAULT '',
  inherits          INTEGER,
  upto              INTEGER NOT NULL DEFAULT 0,
  -- Of a fork the hub made: the point, and the node its parent was on. 0 for any other, whose parent
  -- is what its node read out of its lines.
  forked_at         INTEGER NOT NULL DEFAULT 0,
  forked_from       TEXT NOT NULL DEFAULT '',
  -- Which of its agents worked when a hook last listed them, and when it last ended, they with it.
  agents_listed_ms  INTEGER NOT NULL DEFAULT 0,
  agents_listed     TEXT NOT NULL DEFAULT '[]',
  agents_gone_ms    INTEGER NOT NULL DEFAULT 0,
  -- What it works on that somebody waits to hear the end of (`finished.rs`), JSON; and whether time alone may
  -- bring that.
  work              TEXT NOT NULL DEFAULT '',
  waits             INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX sessions_by_harness ON sessions (node_id, harness, harness_session) WHERE harness_session <> '';
CREATE INDEX sessions_by_start ON sessions (started_ms, id);
CREATE INDEX sessions_live ON sessions (started_ms) WHERE ended_ms IS NULL;
CREATE INDEX sessions_that_wait ON sessions (waits) WHERE waits;
CREATE INDEX sessions_by_inherits ON sessions (inherits) WHERE inherits IS NOT NULL;

-- Where the lines were written that a session was given when the one it was forked from went: those
-- up to `upto`, and after the row before. A restore moves their paths from there.
CREATE TABLE given (
  session         INTEGER NOT NULL,          -- a session's n
  upto            INTEGER NOT NULL,
  node_id         TEXT NOT NULL,
  harness_session TEXT NOT NULL,
  cwd             TEXT NOT NULL,
  transcript_path TEXT NOT NULL,
  PRIMARY KEY (session, upto)
) WITHOUT ROWID;

-- A session's `n` and an event's `seq` in one number, `n << 32 | seq`: a session's lie together and
-- in order.
CREATE TABLE events (
  id      INTEGER PRIMARY KEY,
  time_ms INTEGER NOT NULL,
  body    BLOB NOT NULL,                     -- a saarthi.event.v2.Event, for its record's id and its facts
  agent   TEXT NOT NULL DEFAULT ''           -- the agent in whose conversation it is; empty for the session's own
);
CREATE INDEX events_by_agent ON events (agent, id) WHERE agent <> '';

-- What a harness itself wrote, under the id of the event that has the facts read from it. No client
-- is sent one.
CREATE TABLE records (
  id      INTEGER PRIMARY KEY,
  kind    INTEGER NOT NULL,                  -- a saarthi.event.v2.RecordKind
  name    TEXT NOT NULL,                     -- the record's own id
  body    BLOB NOT NULL
);
CREATE UNIQUE INDEX records_by_name ON records (id >> 32, kind, name);

-- What a node sent that could not be stored, whole, so that it stops nothing that comes after it and can
-- be looked at: `saarthi-hub set-aside` lists it.
CREATE TABLE set_aside (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  node_id    TEXT NOT NULL,
  session_id TEXT NOT NULL,
  time_ms    INTEGER NOT NULL,               -- when it was set aside
  why        TEXT NOT NULL,
  body       BLOB NOT NULL                   -- a saarthi.node.v2.Arrival
);

-- A session's turns, by seq: what waiting for one reads.
CREATE TABLE turns (
  session    INTEGER NOT NULL,               -- a session's n
  id         TEXT NOT NULL,
  started    INTEGER NOT NULL,
  started_ms INTEGER NOT NULL,
  ended      INTEGER,                        -- where its end was first said
  early      INTEGER NOT NULL DEFAULT 0,     -- said without a sure word, so it may be said again
  PRIMARY KEY (session, id)
) WITHOUT ROWID;
CREATE INDEX turns_by_end ON turns (session, ended);

-- The agents within a session (ADR-0104), each as the latest of every kind of word on it: `agents.rs`
-- says what it is by those. One started by a call whose agent is not known yet is `call:<the call's id>`.
CREATE TABLE agents (
  session      INTEGER NOT NULL,             -- a session's n
  id           TEXT NOT NULL,                -- the harness's
  call         TEXT NOT NULL,                -- the item that started it
  name         TEXT NOT NULL,
  kind         TEXT NOT NULL,
  model        TEXT NOT NULL,
  parent       TEXT NOT NULL,                -- the agent that started it; empty for the session
  started_ms   INTEGER NOT NULL,
  active_ms    INTEGER NOT NULL,             -- the last of its own lines, or when it was woken
  woke_ms      INTEGER NOT NULL,
  waiting_ms   INTEGER NOT NULL,             -- when it was last said to wait for its own background work
  end_ms       INTEGER NOT NULL,
  end_state    INTEGER NOT NULL,             -- a saarthi.event.v2.AgentState
  failed_ms    INTEGER NOT NULL,             -- the last error in its own lines
  failed_state INTEGER NOT NULL,
  error        TEXT NOT NULL,
  seen         INTEGER NOT NULL,             -- a line or a file of its own was read: it is no other session's
  last_ms      INTEGER NOT NULL,             -- its latest call, a saarthi.event.v2.Tool
  last         BLOB NOT NULL,
  report_ms    INTEGER NOT NULL,
  report       TEXT NOT NULL,                -- the opening of its latest report
  silent_ms    INTEGER NOT NULL DEFAULT 0,   -- since when it is called silent, unless it was heard of since
  PRIMARY KEY (session, id)
) WITHOUT ROWID;
CREATE INDEX agents_by_call ON agents (session, call);

-- Permission requests and questions a node holds, and how each ended.
CREATE TABLE requests (
  id         TEXT PRIMARY KEY,               -- the node's
  node_id    TEXT NOT NULL,
  session_id TEXT NOT NULL,
  kind       TEXT NOT NULL,
  tool       TEXT NOT NULL,
  input      TEXT NOT NULL,
  created_ms INTEGER NOT NULL,
  closed_ms  INTEGER,                        -- open while NULL
  reason     TEXT NOT NULL DEFAULT '',
  by         TEXT NOT NULL DEFAULT '',       -- the client that decided, once the node took it
  decision   TEXT NOT NULL DEFAULT '',       -- allow, deny or answers; withdrawn, by who asked
  -- Of a question that an app put (`Sessions.Ask`), which the hub holds and no node does: the app, `client:<name>`,
  -- until when it stays, and a saarthi.event.v1.Answers once it has them.
  asked_by   TEXT NOT NULL DEFAULT '',
  closes_ms  INTEGER NOT NULL DEFAULT 0,
  answers    BLOB
);
CREATE INDEX requests_open ON requests (closed_ms) WHERE closed_ms IS NULL;
CREATE INDEX requests_by_session ON requests (session_id);

-- Prompts sent to a session that takes them as another session's message, until they arrive: then
-- they count as what the person asked. Each is for one message of its session, with its very words, from
-- the day after it was sent.
CREATE TABLE sent_prompts (
  session_id TEXT NOT NULL,
  text       TEXT NOT NULL,
  photos     INTEGER NOT NULL,               -- its node adds their paths after the text
  time_ms    INTEGER NOT NULL
);
CREATE INDEX sent_prompts_by_session ON sent_prompts (session_id);

-- Who launched a session the hub starts, its labels and what it is to run under, until the node first reports it: one
-- that was killed meanwhile knows it by its transcript alone, which says none of that.
CREATE TABLE launches (
  node_id     TEXT NOT NULL,
  session_id  TEXT NOT NULL,
  launched_by TEXT NOT NULL,
  labels      TEXT NOT NULL DEFAULT '{}',
  bounds      BLOB NOT NULL DEFAULT X'',
  lent        TEXT NOT NULL DEFAULT '[]',
  account     TEXT NOT NULL DEFAULT '',
  profile     TEXT NOT NULL DEFAULT '',
  permission_mode TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (node_id, session_id)
);

-- What a client asked for under an id of its own (ADR-0103), for a day: asked again, it is answered as it was
-- then, or gone on with, and never done twice.
CREATE TABLE asked (
  client     TEXT NOT NULL,
  request    TEXT NOT NULL,                  -- the call and the client's id for it
  command    TEXT NOT NULL,                  -- the id its node was asked by
  session_id TEXT NOT NULL,                  -- the one it starts, if it does
  asked_ms   INTEGER NOT NULL,
  cursor     BLOB,                           -- where its session stood before; NULL until its node is asked
  failed     INTEGER NOT NULL DEFAULT 0,
  answer     BLOB,                           -- the call's answer, or the status it failed with; NULL until then
  PRIMARY KEY (client, request)
) WITHOUT ROWID;

-- So nothing a node sends for one later brings it back (ADR-0065).
CREATE TABLE deleted_sessions (
  node_id         TEXT NOT NULL,
  session_id      TEXT NOT NULL,
  deleted_ms      INTEGER NOT NULL,
  harness_session TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (node_id, session_id)
);

-- What is typed in a session's box and not sent; a person's new-session form under node '' and
-- session 'new:<person>'.
CREATE TABLE drafts (
  node_id    TEXT NOT NULL,
  session_id TEXT NOT NULL,
  text       TEXT NOT NULL,
  updated_ms INTEGER NOT NULL,
  updated_by TEXT NOT NULL,
  PRIMARY KEY (node_id, session_id)
);

CREATE TABLE label_rules (
  id         TEXT PRIMARY KEY,
  cwd_prefix TEXT NOT NULL,
  labels     TEXT NOT NULL,                  -- a JSON object of strings
  set_by     TEXT NOT NULL,
  set_ms     INTEGER NOT NULL
);

-- What the statistics are computed from (ADR-0088). They outlive the lines they came from.

-- One row a model's message, once, for the session that first had it: a fork made before forks
-- inherited (ADR-0099) has its parent's again.
CREATE TABLE usage_messages (
  node_id     TEXT NOT NULL,
  session_id  TEXT NOT NULL,
  message_id  TEXT NOT NULL,
  seq         INTEGER NOT NULL,              -- of its first line
  copy        INTEGER NOT NULL DEFAULT 0,    -- another session's already: in this one's totals alone
  time_ms     INTEGER NOT NULL,
  model       TEXT NOT NULL,
  effort      TEXT NOT NULL,
  agent       TEXT NOT NULL,                 -- the agent whose it is; empty for the session's own
  input       INTEGER NOT NULL,
  output      INTEGER NOT NULL,
  cache_read  INTEGER NOT NULL,
  cache_write INTEGER NOT NULL,
  cache_write_1h INTEGER NOT NULL DEFAULT 0, -- the part of it kept for an hour, not five minutes, where it is known
  tool_uses   INTEGER NOT NULL,
  request_id  TEXT NOT NULL DEFAULT '',
  account     TEXT,                       -- from `answer_accounts`, which keeps a week
  PRIMARY KEY (session_id, message_id)
);
CREATE INDEX usage_messages_by_time ON usage_messages (time_ms);
CREATE INDEX usage_messages_by_message ON usage_messages (message_id);
CREATE INDEX usage_messages_by_request ON usage_messages (request_id);
CREATE INDEX usage_messages_by_agent ON usage_messages (session_id, agent) WHERE agent <> '';

-- One row a prompt that starts a turn; one that came during a turn is part of it and has none.
CREATE TABLE session_prompts (
  node_id    TEXT NOT NULL,
  session_id TEXT NOT NULL,
  line_id    TEXT NOT NULL,
  time_ms    INTEGER NOT NULL,
  peer       INTEGER NOT NULL DEFAULT 0,     -- 1 another session's message, 2 an agent's: counted apart
  PRIMARY KEY (session_id, line_id)
);
CREATE INDEX session_prompts_by_time ON session_prompts (time_ms);

-- Which account a session ran under, from when (ADR-0086); the machine's own login is an empty name.
CREATE TABLE session_accounts (
  node_id      TEXT NOT NULL,
  session_id   TEXT NOT NULL,
  account      TEXT NOT NULL,
  from_ms      INTEGER NOT NULL
);
CREATE INDEX session_accounts_by_session ON session_accounts (session_id, from_ms);

-- Which account the relay saw serve each API answer, by the answer's `request-id` (ADR-0092), and of which
-- session, as its node says, until the account is written on the answer's own row.
CREATE TABLE answer_accounts (
  request_id   TEXT PRIMARY KEY,
  node_id      TEXT NOT NULL,
  session_id   TEXT NOT NULL DEFAULT '',    -- empty for one that is not known, as a probe's
  account      TEXT NOT NULL,
  time_ms      INTEGER NOT NULL
);

-- Search (ADR-0063): FTS5 that keeps no text of its own. `search_text` has a row for each event with
-- a prompt or a reply, under the event's id; `search_title` one a session, under its n.
CREATE VIRTUAL TABLE search_text USING fts5(
  body, content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 2'
);
CREATE VIRTUAL TABLE search_title USING fts5(
  title, cwd, content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TABLE health (
  node_id TEXT NOT NULL REFERENCES nodes(id),
  time_ms INTEGER NOT NULL,
  metric  TEXT NOT NULL,
  value   REAL NOT NULL
);
CREATE INDEX health_by_node ON health (node_id, time_ms);

-- The accounts sessions run under (ADR-0039, ADR-0103): those of the `--accounts` file, whose tokens are
-- in it alone, and those added on the admin page. One that is revoked keeps its row, with no token.
CREATE TABLE accounts (
  name               TEXT PRIMARY KEY,
  provider           TEXT NOT NULL DEFAULT 'anthropic',
  kind               TEXT NOT NULL DEFAULT 'oauth-token',
  person             TEXT NOT NULL DEFAULT '', -- whose one from the page is; the file's are the owner's
  fingerprint        TEXT NOT NULL,          -- of its token
  first_seen_ms      INTEGER NOT NULL,       -- restarts when the fingerprint changes
  expires_ms         INTEGER,                -- set by hand; NULL for a year after first seen
  reminded_ms        INTEGER,                -- when the expiry reminder went out
  default_model      TEXT NOT NULL DEFAULT '', -- empty for the harness's own default (ADR-0079)
  windows_ms         INTEGER,                -- when a session last reported its windows
  five_hour_pct      REAL,
  five_hour_resets_s INTEGER,
  seven_day_pct      REAL,
  seven_day_resets_s INTEGER,
  -- One from the page: its token, sealed with XChaCha20-Poly1305 under `--secrets-key-file`, the name as
  -- associated data; and who added it when.
  nonce              BLOB,
  sealed             BLOB,
  added_ms           INTEGER,
  added_by           TEXT,
  -- For one of the file's this holds while the file has the same token.
  revoked_ms         INTEGER,
  revoked_by         TEXT
);

-- What the windows of an account said over time, for what is to be worked out of how they rise: a row when a whole
-- percent or the reset of one changed, and whose answer brought it. Kept as long as the usage is.
CREATE TABLE readings (
  account    TEXT NOT NULL,
  window     TEXT NOT NULL,                  -- five_hour, seven_day
  time_ms    INTEGER NOT NULL,
  pct        INTEGER NOT NULL,
  resets_s   INTEGER,                        -- which window of its kind it is
  session_id TEXT NOT NULL,                  -- empty for a probe's, or one that was not known
  PRIMARY KEY (account, window, time_ms)
) WITHOUT ROWID;

-- Rate-limit alerts sent, so each goes out once (ADR-0032).
CREATE TABLE usage_alerts (
  key        TEXT PRIMARY KEY,               -- <window>:<reset minute>:<rule>
  node_id    TEXT NOT NULL,
  created_ms INTEGER NOT NULL
);

-- People besides the owner, who always is (ADR-0082). An offboarded one stays, for their sessions'
-- history, holding nothing.
CREATE TABLE people (
  name          TEXT PRIMARY KEY,
  role          TEXT NOT NULL,
  created_ms    INTEGER NOT NULL,
  created_by    TEXT NOT NULL,
  offboarded_ms INTEGER,
  offboarded_by TEXT
);

-- Client and node tokens, as SHA-256: those added on the admin page, and the token files' lines
-- (`bootstrap`), whose revocation holds while the line stays.
CREATE TABLE tokens (
  id         TEXT PRIMARY KEY,
  kind       TEXT NOT NULL,
  name       TEXT NOT NULL,
  person     TEXT NOT NULL,
  app        TEXT NOT NULL DEFAULT '',       -- a node embedded in an app: the app's client name
  device     TEXT NOT NULL DEFAULT '',       -- what a client is: phone, terminal, web or app; '' not said
  hash       TEXT NOT NULL UNIQUE,
  bootstrap  INTEGER NOT NULL,
  created_ms INTEGER NOT NULL,
  created_by TEXT NOT NULL,
  revoked_ms INTEGER,
  revoked_by TEXT
);
CREATE INDEX tokens_person ON tokens (person);

-- The admin page's sign-in: passkeys, the one-time links that register one, and the sessions signing
-- in gives. A link's code and a cookie are kept as their SHA-256 alone.
CREATE TABLE passkeys (
  id           TEXT PRIMARY KEY,             -- the credential id, base64url
  person       TEXT NOT NULL,
  user_id      TEXT NOT NULL,                -- the WebAuthn user handle, one a person
  passkey      TEXT NOT NULL,                -- webauthn-rs's Passkey as JSON: public key and counter
  created_ms   INTEGER NOT NULL,
  last_used_ms INTEGER
);
CREATE INDEX passkeys_person ON passkeys (person);
CREATE TABLE enrolments (
  hash       TEXT PRIMARY KEY,
  person     TEXT NOT NULL,
  created_by TEXT NOT NULL,                  -- Saarthi::Client::"phone", Saarthi::Person::"owner"
  created_ms INTEGER NOT NULL,
  expires_ms INTEGER NOT NULL,
  used_ms    INTEGER
);
CREATE TABLE admin_sessions (
  hash       TEXT PRIMARY KEY,
  person     TEXT NOT NULL,
  created_ms INTEGER NOT NULL,
  expires_ms INTEGER NOT NULL
);

-- Cedar policies stored beside the bootstrap set (ADR-0081), and the latest calls refused.
CREATE TABLE policies (
  id         TEXT PRIMARY KEY,
  text       TEXT NOT NULL,
  updated_ms INTEGER NOT NULL,
  updated_by TEXT NOT NULL
);
CREATE TABLE refusals (
  id        INTEGER PRIMARY KEY AUTOINCREMENT,
  time_ms   INTEGER NOT NULL,
  principal TEXT NOT NULL,
  action    TEXT NOT NULL,
  resource  TEXT NOT NULL,
  reason    TEXT NOT NULL
);

-- Who calls the hub: each caller's last call, and its calls an hour for 30 days. `principal` is
-- `client:<name>` or `node:<name>`.
CREATE TABLE activity (
  principal TEXT PRIMARY KEY,
  last_ms   INTEGER NOT NULL,
  last_call TEXT NOT NULL,
  address   TEXT NOT NULL
);
CREATE TABLE calls (
  principal TEXT NOT NULL,
  hour_ms   INTEGER NOT NULL,
  count     INTEGER NOT NULL,
  PRIMARY KEY (principal, hour_ms)
);

-- UnifiedPush endpoints, by the client that registered each.
CREATE TABLE push_endpoints (
  endpoint   TEXT PRIMARY KEY,
  client     TEXT NOT NULL,
  created_ms INTEGER NOT NULL
);
