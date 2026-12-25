-- A table without row IDs keeps only small rows together. An analysis is larger, so each one took a
-- page of its own.
ALTER TABLE track_analyses RENAME TO old_track_analyses;

-- What the analysis heard. It belongs to the sound and not to the file, so a copy, a new name or
-- new labels do not need another analysis.
CREATE TABLE track_analyses (
    sound TEXT PRIMARY KEY,
    method INTEGER NOT NULL,
    seconds REAL NOT NULL,
    volume REAL NOT NULL,
    signal TEXT NOT NULL,
    vector BLOB NOT NULL
) STRICT;

INSERT INTO track_analyses SELECT * FROM old_track_analyses;
DROP TABLE old_track_analyses;
