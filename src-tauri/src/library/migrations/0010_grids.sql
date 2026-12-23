-- Migration 10: Beat grids table (Rekordbox-compatible anchor-based format)
-- Separate from analysis table for flexible grid storage
-- Matches Rekordbox's grids table
CREATE TABLE IF NOT EXISTS grids (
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
