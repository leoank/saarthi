-- Apps, each with its grant, and whose the sessions are that an app or a session started (ADR-0110). Only tables are added;
-- where 0.30 ran in between they may be there already.

CREATE TABLE IF NOT EXISTS apps (
  id         TEXT PRIMARY KEY,               -- its name and random digits, notes.3f9c21ab, so that none is ever another
  name       TEXT NOT NULL,
  person     TEXT NOT NULL,                  -- its owner
  may        TEXT NOT NULL,                  -- its grant, as JSON, with the machines by their ids
  created_ms INTEGER NOT NULL,
  granted_ms INTEGER NOT NULL,
  granted_by TEXT NOT NULL                   -- Saarthi::Person::"owner"
) WITHOUT ROWID;

-- What an invite of an app gives it.
CREATE TABLE IF NOT EXISTS app_invites (
  invite TEXT PRIMARY KEY,
  may    TEXT NOT NULL
) WITHOUT ROWID;

-- Whose a session is that an app or another session started, written down before its machine is asked. It stays when the
-- session is deleted, for those below it: there is nothing in it but ids.
CREATE TABLE IF NOT EXISTS begun (
  session  TEXT PRIMARY KEY,
  person   TEXT NOT NULL,                    -- whom it is for
  app      TEXT NOT NULL,                    -- by its id; empty for none
  above    TEXT NOT NULL,                    -- the sessions above it, the first of all first, as a JSON array
  launcher TEXT NOT NULL                     -- who launched that first one, or this when none is above it
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS begun_below ON begun (above ->> 0);
