-- What the hub's first person is called, whom it knows before anybody is onboarded: `owner`, unless it was started with
-- another name (`--owner`). `was` is the name before that. Only a table is added; where 0.30 ran in between it may be there.
CREATE TABLE IF NOT EXISTS owner (
  one  INTEGER PRIMARY KEY CHECK (one = 1),
  name TEXT NOT NULL,
  was  TEXT NOT NULL
);
