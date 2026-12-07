-- Who calls the hub (phase PHS-20261126-f3e51h item 19), for the admin page: each client's
-- and node's last call, and its calls per hour, kept 30 days. `principal` is
-- `client:<name>` or `node:<name>`, the names of the token files.
CREATE TABLE activity (
    principal TEXT PRIMARY KEY,
    last_ms INTEGER NOT NULL,
    last_call TEXT NOT NULL,
    address TEXT NOT NULL
);

CREATE TABLE calls (
    principal TEXT NOT NULL,
    hour_ms INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (principal, hour_ms)
);
