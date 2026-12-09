-- A session's permission mode in force, as its node last heard it (phase PHS-20261209-gmam6v
-- item 18, EXP-20261209-m72qhj); kept when a restarted node reports the session before a hook
-- has told it again.
ALTER TABLE sessions ADD COLUMN permission_mode TEXT NOT NULL DEFAULT '';
