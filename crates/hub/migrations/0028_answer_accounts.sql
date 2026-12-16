-- Which of the hub's Claude tokens served each API answer (phase PHS-20261214-rk9bm8 item 22,
-- EXP-20261216-jz81e0): the relay records each answer's `request-id` response header as it
-- passes, which is the `requestId` Claude Code writes on the answer's transcript lines.
-- Statistics charge an answer to the account recorded for it, and fall back to the switch
-- times in `session_accounts` for an answer from before, or under the machine's own login,
-- which does not pass the relay.
CREATE TABLE answer_accounts (
  request_id   TEXT PRIMARY KEY,
  node_id      TEXT NOT NULL,
  claude_token TEXT NOT NULL,
  time_ms      INTEGER NOT NULL
);

-- Each answer's request id, from its transcript lines, to look its account up by.
ALTER TABLE usage_messages ADD COLUMN request_id TEXT NOT NULL DEFAULT '';
CREATE INDEX usage_messages_by_request ON usage_messages (request_id);

-- The trigger of 0026, now keeping the request id too.
DROP TRIGGER usage_message_from_line;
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
                              input, output, cache_read, cache_write, tool_uses, request_id)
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
    (SELECT count(*) FROM json_each(new.payload, '$.message.content') WHERE json_extract(value, '$.type') = 'tool_use'),
    coalesce(json_extract(new.payload, '$.requestId'), '')
  )
  ON CONFLICT (node_id, session_id, message_id) DO UPDATE SET
    tool_uses = tool_uses + excluded.tool_uses,
    -- the last line of a message carries its final output count
    output = max(output, excluded.output),
    request_id = CASE WHEN request_id = '' THEN excluded.request_id ELSE request_id END;
END;
