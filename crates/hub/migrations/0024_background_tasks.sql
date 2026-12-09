-- The shells Claude runs in the background for a session, as its node last reported them
-- (phase PHS-20261209-gmam6v item 17, EXP-20261209-m72qv9): each a length-delimited
-- saarthi.event.v1.BackgroundTask, one after another; empty when there are none.
ALTER TABLE sessions ADD COLUMN background_tasks BLOB NOT NULL DEFAULT X'';
