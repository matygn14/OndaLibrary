-- Migration 3: FTS5 for full-text search
CREATE VIRTUAL TABLE tracks_fts USING fts5(
    title,
    artist,
    album,
    genre,
    path,
    content='tracks',
    content_rowid='id'
);

-- Triggers to keep FTS in sync
CREATE TRIGGER tracks_fts_insert AFTER INSERT ON tracks BEGIN
    INSERT INTO tracks_fts(rowid, title, artist, album, genre, path)
    VALUES (new.id, new.title, new.artist, new.album, new.genre, new.path);
END;

CREATE TRIGGER tracks_fts_delete AFTER DELETE ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, genre, path)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.genre, old.path);
END;

CREATE TRIGGER tracks_fts_update AFTER UPDATE ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, genre, path)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.genre, old.path);
    INSERT INTO tracks_fts(rowid, title, artist, album, genre, path)
    VALUES (new.id, new.title, new.artist, new.album, new.genre, new.path);
END;