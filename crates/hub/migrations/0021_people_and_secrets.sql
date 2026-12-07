-- People and secrets (ADR-0082, phase PHS-20261126-f3e51h item 20).

-- The people the hub knows besides the owner, who always is. An offboarded person stays,
-- for their sessions' history, holding nothing.
CREATE TABLE people (
    name TEXT PRIMARY KEY,
    role TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    created_by TEXT NOT NULL,
    offboarded_ms INTEGER,
    offboarded_by TEXT
);

-- Client and node tokens, as the SHA-256 of the token: those added from the admin page, and
-- the token files' lines (`bootstrap`), whose revocation holds while the line stays.
CREATE TABLE tokens (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    person TEXT NOT NULL,
    -- A node embedded in an app: the app's client name.
    app TEXT NOT NULL DEFAULT '',
    hash TEXT NOT NULL UNIQUE,
    bootstrap INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    created_by TEXT NOT NULL,
    revoked_ms INTEGER,
    revoked_by TEXT
);
CREATE INDEX tokens_person ON tokens (person);

-- Claude tokens added from the admin page, sealed with XChaCha20-Poly1305 under the key in
-- `--secrets-key-file`, the name as associated data; and the revocations of the Claude-token
-- file's, by fingerprint, which hold until the file has another token under the name.
CREATE TABLE claude_secrets (
    name TEXT PRIMARY KEY,
    person TEXT NOT NULL,
    bootstrap INTEGER NOT NULL,
    fingerprint TEXT NOT NULL,
    nonce BLOB NOT NULL,
    sealed BLOB NOT NULL,
    created_ms INTEGER NOT NULL,
    created_by TEXT NOT NULL,
    revoked_ms INTEGER,
    revoked_by TEXT
);
