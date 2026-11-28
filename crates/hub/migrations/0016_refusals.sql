-- Calls the policies refused (phase PHS-20261126-f3e51h item 11), for the admin page: who
-- asked, what, on what, and why. The hub keeps the latest 10 000.
CREATE TABLE refusals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    time_ms INTEGER NOT NULL,
    principal TEXT NOT NULL,
    action TEXT NOT NULL,
    resource TEXT NOT NULL,
    reason TEXT NOT NULL
);
