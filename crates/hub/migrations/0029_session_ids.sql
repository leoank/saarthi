-- A session's one id is no longer its harness's (docs/cleanup-plan.md, section 4 rule 1), which
-- has a column of its own; what a client may offer for it comes with it (ADR-0100), a
-- saarthi.event.v2.Caps.
ALTER TABLE sessions ADD COLUMN harness_session TEXT NOT NULL DEFAULT '';
ALTER TABLE sessions ADD COLUMN caps BLOB NOT NULL DEFAULT X'';
ALTER TABLE deleted_sessions ADD COLUMN harness_session TEXT NOT NULL DEFAULT '';
UPDATE sessions SET harness_session = id;
UPDATE deleted_sessions SET harness_session = session_id;
CREATE UNIQUE INDEX sessions_by_harness ON sessions (node_id, harness, harness_session) WHERE harness_session <> '';
