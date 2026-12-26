-- The size in `bytes` is the one of the file that the person added.
ALTER TABLE book_files ADD COLUMN format TEXT NOT NULL DEFAULT 'epub';
-- The version of the converter that made the EPUB. An EPUB has none.
ALTER TABLE book_files ADD COLUMN converter INTEGER;
-- What the conversion could not keep.
ALTER TABLE book_files ADD COLUMN warnings TEXT NOT NULL DEFAULT '[]';
