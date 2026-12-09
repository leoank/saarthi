-- The next prompt Claude Code suggests after a session's turn, as its node last reported it
-- (phase PHS-20261209-gmam6v item 16, EXP-20261209-krtvaq); empty when there is none.
ALTER TABLE sessions ADD COLUMN prompt_suggestion TEXT NOT NULL DEFAULT '';
