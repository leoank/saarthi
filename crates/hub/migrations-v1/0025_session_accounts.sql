-- Which of the hub's Claude tokens served a session from when (ADR-0086): a row when the
-- hub first knows the session's token, and one at each switch or resume under another, so
-- usage and statistics can be told by account (EXP-20261214-rkr4j5: the transcript names
-- none). The machine's own login is an empty name, with a row only after a hub token.
CREATE TABLE session_accounts (
  node_id      TEXT NOT NULL,
  session_id   TEXT NOT NULL,
  claude_token TEXT NOT NULL,
  from_ms      INTEGER NOT NULL
);
CREATE INDEX session_accounts_by_session ON session_accounts (node_id, session_id, from_ms);

-- What the hub already knew: each session's token since it started.
INSERT INTO session_accounts (node_id, session_id, claude_token, from_ms)
  SELECT node_id, id, claude_token, started_ms FROM sessions WHERE claude_token <> '';
