-- What per-project statistics are computed from (phase PHS-20261214-rk9bm8 item 3, ADR-0088,
-- EXP-20261214-rkr6pb), kept as transcript lines arrive so a query reads small rows and not
-- every line's JSON: one row per API message, its usage counted once though Claude Code
-- repeats it on every line of the message (tool calls added up over its lines), and one row
-- per prompt a person typed, which starts a turn. An answer counts once across sessions,
-- under the first that reported it: a fork or a resume that forked copies the conversation,
-- and its node sends the copied lines again under the new session (the API's message ids
-- are unique). Kept when old transcripts are dropped
-- (ADR-0065), so statistics outlive them; removed with a deleted session.
CREATE TABLE usage_messages (
  node_id      TEXT NOT NULL,
  session_id   TEXT NOT NULL,
  message_id   TEXT NOT NULL,
  time_ms      INTEGER NOT NULL,
  model        TEXT NOT NULL,
  effort       TEXT NOT NULL,
  sidechain    INTEGER NOT NULL,          -- a subagent's
  input        INTEGER NOT NULL,
  output       INTEGER NOT NULL,
  cache_read   INTEGER NOT NULL,
  cache_write  INTEGER NOT NULL,
  tool_uses    INTEGER NOT NULL,
  PRIMARY KEY (node_id, session_id, message_id)
);
CREATE INDEX usage_messages_by_time ON usage_messages (time_ms);
CREATE INDEX usage_messages_by_message ON usage_messages (message_id);

CREATE TABLE session_prompts (
  node_id     TEXT NOT NULL,
  session_id  TEXT NOT NULL,
  line_id     TEXT NOT NULL,
  time_ms     INTEGER NOT NULL,
  PRIMARY KEY (node_id, session_id, line_id)
);
CREATE INDEX session_prompts_by_time ON session_prompts (time_ms);

-- An assistant line with usage: the message's row, or its tool calls added to it.
CREATE TRIGGER usage_message_from_line AFTER INSERT ON events
WHEN new.source = 'EVENT_SOURCE_TRANSCRIPT' AND new.kind = 'assistant'
  AND json_valid(new.payload)
  AND json_extract(new.payload, '$.message.usage') IS NOT NULL
  AND json_extract(new.payload, '$.message.id') IS NOT NULL
  AND coalesce(json_extract(new.payload, '$.message.model'), '') NOT LIKE '<%'
  -- not a copy of another session's answer
  AND NOT EXISTS (SELECT 1 FROM usage_messages u WHERE u.message_id = json_extract(new.payload, '$.message.id')
                  AND (u.node_id <> new.node_id OR u.session_id <> new.session_id))
BEGIN
  INSERT INTO usage_messages (node_id, session_id, message_id, time_ms, model, effort, sidechain,
                              input, output, cache_read, cache_write, tool_uses)
  VALUES (
    new.node_id, new.session_id, json_extract(new.payload, '$.message.id'),
    coalesce(CAST(round((julianday(json_extract(new.payload, '$.timestamp')) - 2440587.5) * 86400000) AS INTEGER), new.time_ms),
    coalesce(json_extract(new.payload, '$.message.model'), ''),
    coalesce(json_extract(new.payload, '$.effort'), ''),
    coalesce(json_extract(new.payload, '$.isSidechain'), 0),
    coalesce(json_extract(new.payload, '$.message.usage.input_tokens'), 0),
    coalesce(json_extract(new.payload, '$.message.usage.output_tokens'), 0),
    coalesce(json_extract(new.payload, '$.message.usage.cache_read_input_tokens'), 0),
    coalesce(json_extract(new.payload, '$.message.usage.cache_creation_input_tokens'), 0),
    (SELECT count(*) FROM json_each(new.payload, '$.message.content') WHERE json_extract(value, '$.type') = 'tool_use')
  )
  ON CONFLICT (node_id, session_id, message_id) DO UPDATE SET
    tool_uses = tool_uses + excluded.tool_uses,
    -- the last line of a message carries its final output count
    output = max(output, excluded.output);
END;

-- A prompt a person typed: a main-thread user line whose content is text, not a tool's
-- result, a meta line or a command's echo.
CREATE TRIGGER session_prompt_from_line AFTER INSERT ON events
WHEN new.source = 'EVENT_SOURCE_TRANSCRIPT' AND new.kind = 'user' AND new.line_id IS NOT NULL
  AND json_valid(new.payload)
  AND json_type(new.payload, '$.message.content') = 'text'
  AND coalesce(json_extract(new.payload, '$.isMeta'), 0) = 0
  AND coalesce(json_extract(new.payload, '$.isSidechain'), 0) = 0
  AND json_extract(new.payload, '$.message.content') NOT LIKE '<%'
BEGIN
  INSERT OR IGNORE INTO session_prompts (node_id, session_id, line_id, time_ms)
  VALUES (new.node_id, new.session_id, new.line_id,
    coalesce(CAST(round((julianday(json_extract(new.payload, '$.timestamp')) - 2440587.5) * 86400000) AS INTEGER), new.time_ms));
END;

-- What the hub already holds: every stored line, as the triggers would have taken it.
INSERT INTO usage_messages (node_id, session_id, message_id, time_ms, model, effort, sidechain,
                            input, output, cache_read, cache_write, tool_uses)
  SELECT node_id, session_id, json_extract(payload, '$.message.id'),
    coalesce(CAST(round((julianday(json_extract(payload, '$.timestamp')) - 2440587.5) * 86400000) AS INTEGER), time_ms),
    coalesce(json_extract(payload, '$.message.model'), ''),
    coalesce(json_extract(payload, '$.effort'), ''),
    coalesce(json_extract(payload, '$.isSidechain'), 0),
    coalesce(json_extract(payload, '$.message.usage.input_tokens'), 0),
    coalesce(json_extract(payload, '$.message.usage.output_tokens'), 0),
    coalesce(json_extract(payload, '$.message.usage.cache_read_input_tokens'), 0),
    coalesce(json_extract(payload, '$.message.usage.cache_creation_input_tokens'), 0),
    (SELECT count(*) FROM json_each(payload, '$.message.content') WHERE json_extract(value, '$.type') = 'tool_use')
  FROM events
  WHERE source = 'EVENT_SOURCE_TRANSCRIPT' AND kind = 'assistant' AND json_valid(payload)
    AND json_extract(payload, '$.message.usage') IS NOT NULL
    AND json_extract(payload, '$.message.id') IS NOT NULL
    AND coalesce(json_extract(payload, '$.message.model'), '') NOT LIKE '<%'
  ORDER BY rowid
  ON CONFLICT (node_id, session_id, message_id) DO UPDATE SET
    tool_uses = tool_uses + excluded.tool_uses,
    output = max(output, excluded.output);
-- An answer copied into another session counts under the session stored first.
DELETE FROM usage_messages WHERE rowid NOT IN (SELECT min(rowid) FROM usage_messages GROUP BY message_id);

INSERT OR IGNORE INTO session_prompts (node_id, session_id, line_id, time_ms)
  SELECT node_id, session_id, line_id,
    coalesce(CAST(round((julianday(json_extract(payload, '$.timestamp')) - 2440587.5) * 86400000) AS INTEGER), time_ms)
  FROM events
  WHERE source = 'EVENT_SOURCE_TRANSCRIPT' AND kind = 'user' AND line_id IS NOT NULL AND json_valid(payload)
    AND json_type(payload, '$.message.content') = 'text'
    AND coalesce(json_extract(payload, '$.isMeta'), 0) = 0
    AND coalesce(json_extract(payload, '$.isSidechain'), 0) = 0
    AND json_extract(payload, '$.message.content') NOT LIKE '<%';

-- Labels given by directory (ADR-0088): every session whose directory is `cwd_prefix` or
-- under it gets `labels` for the keys it has none of, when the hub first stores it, and the
-- sessions already stored when the rule is set.
CREATE TABLE label_rules (
  id          TEXT PRIMARY KEY,
  cwd_prefix  TEXT NOT NULL,
  labels      TEXT NOT NULL,              -- a JSON object of strings
  set_by      TEXT NOT NULL,
  set_ms      INTEGER NOT NULL
);
