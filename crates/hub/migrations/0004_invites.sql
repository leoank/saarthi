-- Invites of devices and machines (ADR-0109), and which credentials came of them. A person's to the admin page stay in
-- `enrolments`. Only tables are added; and they may be there already, of a hub that went back to 0.30 and forward again:
-- without `invited` a machine's client would be as any other.

CREATE TABLE IF NOT EXISTS invites (
  id           TEXT PRIMARY KEY,             -- by which it is listed and withdrawn; it opens nothing
  hash         TEXT NOT NULL UNIQUE,         -- the SHA-256 of its code, which the hub does not keep
  kind         TEXT NOT NULL,                -- client, or machine: a node and its person's client there
  person       TEXT NOT NULL,                -- whose it will be
  name         TEXT NOT NULL,                -- what it will be called; empty: as whoever joins says
  device       TEXT NOT NULL,                -- what a client is, as in `tokens`
  replaces     INTEGER NOT NULL,             -- in place of the machine that has the name
  created_by   TEXT NOT NULL,                -- Saarthi::Person::"owner", Saarthi::Client::"laptop", hub:socket
  by_token     TEXT NOT NULL,                -- the credential that made it, with which it dies; empty for none
  created_ms   INTEGER NOT NULL,
  expires_ms   INTEGER NOT NULL,
  withdrawn_ms INTEGER,
  -- What came of it. The hashes tell whoever joined, and asks again as the answer was lost, from anybody else.
  used_ms      INTEGER,
  used_as      TEXT NOT NULL DEFAULT '',
  used_from    TEXT NOT NULL DEFAULT '',
  client_hash  TEXT NOT NULL DEFAULT '',
  node_hash    TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS invites_by_token ON invites (by_token) WHERE by_token <> '';

-- The credentials that an invite made.
CREATE TABLE IF NOT EXISTS invited (
  token   TEXT PRIMARY KEY,                  -- its row in `tokens`
  invite  TEXT NOT NULL,
  machine INTEGER NOT NULL,                  -- a machine's, whose client does no admin work
  waits   INTEGER NOT NULL                   -- in place of another, which holds until this is first used
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS invited_of ON invited (invite);
