-- The other devices of the person. The cursor is the last revision of that device that this one
-- has. A migration that adds a field sets it back to 0, because this device refused that field
-- before.
CREATE TABLE peers (
    device TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    -- The hash of its certificate. It is what this device trusts.
    fingerprint TEXT NOT NULL UNIQUE,
    -- Where it was the last time.
    address TEXT,
    cursor INTEGER NOT NULL DEFAULT 0,
    -- When both devices had the same data, in milliseconds since 1970.
    synced INTEGER
) STRICT, WITHOUT ROWID;
