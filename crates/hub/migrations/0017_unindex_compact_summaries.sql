-- A compaction's summary is Claude Code's own, not the person's (EXP-20261128-rjdjkt): the
-- indexer leaves it out from now on, and the ones it already indexed go.
DELETE FROM search_text WHERE rowid IN (
  SELECT rowid FROM events
  WHERE source = 'EVENT_SOURCE_TRANSCRIPT' AND kind = 'user' AND json_valid(payload)
    AND json_extract(payload, '$.isCompactSummary') = 1
);
