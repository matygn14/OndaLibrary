-- Migration 1: Core tables
CREATE TABLE tracks (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    hash TEXT NOT NULL,
    title TEXT,
    artist TEXT,
    album TEXT,
    genre TEXT,
    bpm REAL,
    key TEXT,
    duration_ms INTEGER NOT NULL,
    sample_rate INTEGER,
    channels INTEGER,
    bitrate INTEGER,
    date_added INTEGER NOT NULL,
    date_modified INTEGER NOT NULL
);

CREATE TABLE playlists (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    parent_id INTEGER REFERENCES playlists(id) ON DELETE CASCADE,
    order_index INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE playlist_tracks (
    playlist_id INTEGER REFERENCES playlists(id) ON DELETE CASCADE,
    track_id INTEGER REFERENCES tracks(id) ON DELETE CASCADE,
    order_index INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, track_id)
);

CREATE TABLE cue_points (
    id INTEGER PRIMARY KEY,
    track_id INTEGER REFERENCES tracks(id) ON DELETE CASCADE,
    cue_type TEXT NOT NULL,
    position_beats REAL NOT NULL,
    position_ms INTEGER NOT NULL,
    color TEXT,
    label TEXT,
    hotkey INTEGER
);

CREATE TABLE analysis (
    track_id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    bpm REAL,
    bpm_confidence REAL,
    key TEXT,
    key_confidence REAL,
    beatgrid_json TEXT NOT NULL,
    loudness_lufs REAL,
    loudness_true_peak REAL,
    analyzed_at INTEGER NOT NULL
);

CREATE TABLE export_jobs (
    id INTEGER PRIMARY KEY,
    job_type TEXT NOT NULL,
    target_path TEXT NOT NULL,
    source_type TEXT NOT NULL,
    source_id TEXT,
    status TEXT NOT NULL,
    progress REAL DEFAULT 0.0,
    error_message TEXT,
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    completed_at INTEGER
);

-- Beat grids table (Rekordbox-compatible anchor-based format)
-- Separate from analysis table for flexible grid storage
-- Matches Rekordbox's grids table from db.rs
CREATE TABLE grids (
    track_id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    -- JSON array of GridAnchor objects: [{"time_us": int, "bpm_centi": int, "beat_number": int}, ...]
    anchors_json TEXT NOT NULL,
    -- Beat list signature (FNV hash) for listed-beat grids (optional)
    beat_list_signature INTEGER,
    -- Grid mode: 'constant' or 'variable'
    grid_mode TEXT NOT NULL DEFAULT 'constant',
    -- Average BPM in centi-BPM
    avg_bpm_centi INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_grids_mode ON grids(grid_mode);