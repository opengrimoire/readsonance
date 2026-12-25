-- How loud each track feels, in LUFS, to play them all equally loud. The analysis must hear each
-- track again to know it, so the older results leave.
DROP TABLE track_analyses;

-- What the analysis heard. It belongs to the sound and not to the file, so a copy, a new name or
-- new labels do not need another analysis.
CREATE TABLE track_analyses (
    sound TEXT PRIMARY KEY,
    method INTEGER NOT NULL,
    seconds REAL NOT NULL,
    volume REAL NOT NULL,
    signal TEXT NOT NULL,
    vector BLOB NOT NULL
) STRICT, WITHOUT ROWID;
