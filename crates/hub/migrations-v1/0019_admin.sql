-- The admin page's sign-in (ADR-0082, phase PHS-20261126-f3e51h item 18): each person's
-- passkeys, the one-time links that register one, and the sessions signing in gives. A
-- link's code and a session's cookie are kept only as their SHA-256.
CREATE TABLE passkeys (
    id TEXT PRIMARY KEY,               -- the credential id, base64url
    person TEXT NOT NULL,
    user_id TEXT NOT NULL,             -- the WebAuthn user handle, one per person
    passkey TEXT NOT NULL,             -- webauthn-rs's Passkey as JSON: public key and counter
    created_ms INTEGER NOT NULL,
    last_used_ms INTEGER
);
CREATE INDEX passkeys_person ON passkeys (person);

CREATE TABLE enrolments (
    hash TEXT PRIMARY KEY,
    person TEXT NOT NULL,
    created_by TEXT NOT NULL,          -- Saarthi::Client::"phone", Saarthi::Person::"owner"
    created_ms INTEGER NOT NULL,
    expires_ms INTEGER NOT NULL,
    used_ms INTEGER
);

CREATE TABLE admin_sessions (
    hash TEXT PRIMARY KEY,
    person TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    expires_ms INTEGER NOT NULL
);
