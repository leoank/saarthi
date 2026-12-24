-- The app a node is embedded in (phase PHS-20261126-f3e51h item 16), as the hub's node-token
-- file says (`app=<client>` on its line), as a launcher: `client:<name>`; empty for a
-- person's machine. Set at each registration, so editing the file moves it.
ALTER TABLE nodes ADD COLUMN app TEXT NOT NULL DEFAULT '';
