-- How much of an account whom is given, and what went through each account that has such a quota (ADR-0111). Only
-- tables are added.

-- Counts the sessions with a label, with none of its key, or launched by a client.
CREATE TABLE quotas (
  id       TEXT PRIMARY KEY,
  account  TEXT NOT NULL,
  label    TEXT NOT NULL,                    -- a label's key; empty for a client's
  value    TEXT,                             -- NULL: the sessions that have none of the key
  client   TEXT NOT NULL,                    -- its name; empty for a label's
  period   TEXT NOT NULL,                    -- five_hour, seven_day: points of that window; day, week, month: fresh tokens
  most     REAL NOT NULL,
  zone     TEXT NOT NULL,                    -- where a day begins, by its IANA name
  warns    INTEGER NOT NULL,                 -- it refuses nothing
  set_by   TEXT NOT NULL,
  set_ms   INTEGER NOT NULL
);

-- One row an answer: as the relay read it, there once its input is known and whole at its end; or of before the
-- account had a quota, as the transcripts and the readings told of it. It outlives its session.
CREATE TABLE spent (
  id             INTEGER PRIMARY KEY,
  account        TEXT NOT NULL,
  session_id     TEXT NOT NULL,              -- as its node says; empty for one that it does not know, or a probe
  told           INTEGER NOT NULL DEFAULT 0, -- by a transcript or a reading, and not read by the relay
  model          TEXT NOT NULL DEFAULT '',
  began_ms       INTEGER NOT NULL,           -- when its headers came
  ended_ms       INTEGER,                    -- NULL while it is under way, or for good when the hub was killed
  input          INTEGER NOT NULL DEFAULT 0,
  output         INTEGER NOT NULL DEFAULT 0, -- of one broken off, by its length
  cache_read     INTEGER NOT NULL DEFAULT 0,
  cache_write    INTEGER NOT NULL DEFAULT 0,
  cache_write_1h INTEGER NOT NULL DEFAULT 0, -- the part of it kept for an hour
  unread         INTEGER NOT NULL DEFAULT 0, -- it cost something, and the hub could not read what
  whole          INTEGER NOT NULL DEFAULT 0, -- it said itself how much it was at its end, or its transcript did since
  request_id     TEXT NOT NULL DEFAULT '',   -- the API's, by which its transcript names it
  -- What the account's windows said in its headers.
  five_hour_pct      REAL,
  five_hour_resets_s INTEGER,
  seven_day_pct      REAL,
  seven_day_resets_s INTEGER
);
CREATE INDEX spent_by_account ON spent (account, began_ms);
CREATE INDEX spent_not_whole ON spent (began_ms) WHERE NOT whole AND request_id <> '';

-- Whose the answers in `spent` are of sessions that were deleted: what was used stays used.
CREATE TABLE spenders (
  session_id  TEXT PRIMARY KEY,
  labels      TEXT NOT NULL,
  launched_by TEXT NOT NULL
);
