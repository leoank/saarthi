-- A session's draft prompt, what is typed in its box and not sent yet, kept so the app and
-- every TUI show the same box (phase PHS-20261214-rk9bm8 item 7): one per session, the last
-- write winning; a person's new-session form under node '' and session 'new:<person>'.
-- Cleared when a prompt is sent to the session; gone with a deleted session.
CREATE TABLE drafts (
  node_id     TEXT NOT NULL,
  session_id  TEXT NOT NULL,
  text        TEXT NOT NULL,
  updated_ms  INTEGER NOT NULL,
  updated_by  TEXT NOT NULL,
  PRIMARY KEY (node_id, session_id)
);
