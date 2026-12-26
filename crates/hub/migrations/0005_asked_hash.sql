-- What was asked for by an id of a client's own, hashed, so that the same id with something else is refused and not answered
-- as the first was (ADR-0103). Of what 0.30 wrote down there is none, and it is let through. Only a table is added; where 0.30
-- ran in between it may be there already.
CREATE TABLE IF NOT EXISTS asked_hash (
  client   TEXT NOT NULL,
  request  TEXT NOT NULL,
  asked_ms INTEGER NOT NULL,                 -- the row of `asked` that it is of: 0.30 deletes those and not these
  hash     BLOB NOT NULL,
  PRIMARY KEY (client, request)
) WITHOUT ROWID;
