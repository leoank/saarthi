-- What the hub refused of a session at a quota (ADR-0111). Its harness hands back the words alone, so that a turn or an
-- agent that failed with them is known by them, though the hub began anew in between. Only a table is added.
CREATE TABLE refused (
  session_id TEXT NOT NULL,
  words      TEXT NOT NULL,                  -- as they were sent
  quota      TEXT NOT NULL,
  account    TEXT NOT NULL,
  until_ms   INTEGER NOT NULL,               -- when it starts anew; 0 when that is not known
  PRIMARY KEY (session_id, words)
) WITHOUT ROWID;
