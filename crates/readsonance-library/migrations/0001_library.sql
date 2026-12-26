-- This device. The clock and the revision grow with every write.
CREATE TABLE this_device (
    only INTEGER PRIMARY KEY CHECK (only = 1),
    device TEXT NOT NULL,
    clock INTEGER NOT NULL,
    revision INTEGER NOT NULL
) STRICT;

INSERT INTO this_device VALUES (1, lower(hex(randomblob(16))), 0, 0);

-- Everything that a person changes and that travels between their devices. The latest clock wins
-- for each field. The revision belongs to this device only: it says what a peer has not seen.
CREATE TABLE fields (
    kind TEXT NOT NULL,
    record TEXT NOT NULL,
    field TEXT NOT NULL,
    value TEXT NOT NULL,
    clock INTEGER NOT NULL,
    device TEXT NOT NULL,
    revision INTEGER NOT NULL,
    PRIMARY KEY (kind, record, field)
) STRICT, WITHOUT ROWID;

CREATE UNIQUE INDEX fields_by_revision ON fields (revision);

-- The books whose file is on this device. This never travels, so a missing file is not a deletion.
CREATE TABLE book_files (
    book TEXT PRIMARY KEY,
    bytes INTEGER NOT NULL,
    sections TEXT NOT NULL,
    chapters TEXT NOT NULL,
    cover TEXT
) STRICT, WITHOUT ROWID;

-- Choices about this device only, such as the size of the text.
CREATE TABLE preferences (
    name TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT, WITHOUT ROWID;
