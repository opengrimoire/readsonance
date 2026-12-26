-- What the text model said about each passage of a book, until its cue sheet is complete.
CREATE TABLE impressions (
    book TEXT NOT NULL,
    method INTEGER NOT NULL,
    passage INTEGER NOT NULL,
    impression BLOB NOT NULL,
    PRIMARY KEY (book, method, passage)
) STRICT, WITHOUT ROWID;

-- The finished cue sheets. They have places and tags, and no text.
CREATE TABLE cue_sheets (
    book TEXT PRIMARY KEY,
    method INTEGER NOT NULL,
    sheet TEXT NOT NULL
) STRICT, WITHOUT ROWID;
