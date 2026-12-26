-- With whom an account is shared beside its owner (ADR-0113). Only a table is added; where 0.30 ran in between it may be there
-- already.
CREATE TABLE IF NOT EXISTS shares (
  account  TEXT NOT NULL,
  person   TEXT NOT NULL,
  since_ms INTEGER NOT NULL,
  by       TEXT NOT NULL,                    -- Saarthi::Person::"owner"
  PRIMARY KEY (account, person)
) WITHOUT ROWID;
