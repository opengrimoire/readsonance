-- The folders with music that the person chose. The app only reads them.
CREATE TABLE music_folders (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE
) STRICT;

-- The tracks that have or had a file on this device. The identity finds the same recording in
-- another file, and it is empty when the texts of the file are not enough for that.
CREATE TABLE tracks (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    artist TEXT,
    album TEXT,
    genre TEXT,
    number INTEGER,
    seconds REAL,
    recording TEXT,
    lyrics INTEGER NOT NULL,
    identity TEXT
) STRICT;

CREATE INDEX tracks_by_identity ON tracks (identity);

-- The music files. A missing file stays here, because a disk or a folder can come back.
CREATE TABLE music_files (
    id INTEGER PRIMARY KEY,
    folder INTEGER NOT NULL REFERENCES music_folders (id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    modified INTEGER NOT NULL,
    missing INTEGER NOT NULL DEFAULT 0,
    problem TEXT,
    track TEXT REFERENCES tracks (id),
    sound TEXT,
    UNIQUE (folder, path)
) STRICT;

CREATE INDEX music_files_by_track ON music_files (track);
CREATE INDEX music_files_by_sound ON music_files (sound);

-- What the analysis heard. It belongs to the sound and not to the file, so a copy, a new name or
-- new labels do not need another analysis.
CREATE TABLE track_analyses (
    sound TEXT PRIMARY KEY,
    method INTEGER NOT NULL,
    seconds REAL NOT NULL,
    signal TEXT NOT NULL,
    vector BLOB NOT NULL
) STRICT, WITHOUT ROWID;
