-- Who set each label, and rules that go by a home or a repository and are somebody's (ADR-0117). The labels as they stand are
-- in `sessions` as before. Only tables are added; where 0.31 ran in between they are there, with what it did not know.
CREATE TABLE IF NOT EXISTS rules (
  person   TEXT NOT NULL,          -- whose sessions it labels; empty for everybody's
  id       TEXT NOT NULL,
  cwd      TEXT NOT NULL,          -- a directory, whole or from `~`, or
  remote   TEXT NOT NULL,          -- a repository, `github.com/some/app`
  node_id  TEXT NOT NULL,          -- on this machine alone; empty for every one
  labels   TEXT NOT NULL,          -- JSON
  set_by   TEXT NOT NULL,
  set_ms   INTEGER NOT NULL,
  decided  INTEGER NOT NULL,       -- by somebody who may set one for everybody: its person cannot change or leave it
  PRIMARY KEY (person, id)
);
-- A label that no row is of was set by a person, before it was written down who.
CREATE TABLE IF NOT EXISTS label_sources (
  session_id TEXT NOT NULL,
  key        TEXT NOT NULL,
  -- As its person, their apps and their own rules have it who may make no rule for everybody, over what is there without them.
  own        INTEGER NOT NULL,
  value      TEXT,                 -- none: it was taken off
  kind       TEXT NOT NULL,        -- 'rule', 'person' or 'app'
  by         TEXT NOT NULL,        -- the rule's id, or a launcher, `client:phone`
  person     TEXT NOT NULL,        -- whose the rule is
  PRIMARY KEY (session_id, key, own)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS label_sources_by_rule ON label_sources (by, person) WHERE kind = 'rule';
-- Where a session began.
CREATE TABLE IF NOT EXISTS session_places (
  session_id TEXT PRIMARY KEY,
  node_id    TEXT NOT NULL,
  cwd        TEXT NOT NULL,        -- empty until its node says so
  remote     TEXT NOT NULL,        -- the name of the repository; empty for none that is known
  top        TEXT NOT NULL         -- of the checkout
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS session_places_by_cwd ON session_places (node_id, cwd);
-- The account that sessions of a harness run under on a machine when none is picked (ADR-0108); of `claude-code` it is on the
-- machine's own row, where 0.31 has it.
CREATE TABLE IF NOT EXISTS node_accounts (
  node_id TEXT NOT NULL,
  harness TEXT NOT NULL,
  account TEXT NOT NULL,
  PRIMARY KEY (node_id, harness)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS node_homes (
  node_id TEXT PRIMARY KEY,
  home    TEXT NOT NULL
) WITHOUT ROWID;

-- What is there: every rule is everybody's, and a label that the rule which wins it still gives is that rule's.
-- Of those that 0.31 can hold what it says is the last word.
DELETE FROM rules WHERE person = '' AND node_id = '' AND cwd LIKE '/%';
INSERT OR REPLACE INTO rules (person, id, cwd, remote, node_id, labels, set_by, set_ms, decided)
  SELECT '', id, cwd_prefix, '', '', labels, set_by, set_ms, 1 FROM label_rules;
-- What one gave that was deleted there stays, as 0.31 left it, and is nobody's rule any more: another of its name takes it over
-- for no reason.
UPDATE label_sources SET kind = 'person', by = '', person = ''
  WHERE kind = 'rule' AND NOT EXISTS (SELECT 1 FROM rules r WHERE r.person = label_sources.person AND r.id = label_sources.by);
INSERT OR IGNORE INTO label_sources (session_id, key, own, value, kind, by, person)
  SELECT session, key, 0, value, 'rule', rule, '' FROM (
    SELECT s.id AS session, l.key AS key, l.value AS value,
      (SELECT r.id FROM label_rules r
       WHERE (s.cwd = r.cwd_prefix OR substr(s.cwd, 1, length(r.cwd_prefix) + 1) = r.cwd_prefix || '/')
         AND json_extract(r.labels, '$."' || l.key || '"') IS NOT NULL
       ORDER BY length(r.cwd_prefix) DESC, r.id LIMIT 1) AS rule
    FROM sessions s, json_each(s.labels) l) held
  WHERE value = (SELECT json_extract(r.labels, '$."' || held.key || '"') FROM label_rules r WHERE r.id = held.rule);
