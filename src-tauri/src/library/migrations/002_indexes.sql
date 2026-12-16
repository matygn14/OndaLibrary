-- Migration 2: Indexes for performance
CREATE INDEX idx_tracks_artist ON tracks(artist);
CREATE INDEX idx_tracks_album ON tracks(album);
CREATE INDEX idx_tracks_genre ON tracks(genre);
CREATE INDEX idx_tracks_bpm ON tracks(bpm);
CREATE INDEX idx_tracks_key ON tracks(key);
CREATE INDEX idx_tracks_date_added ON tracks(date_added);
CREATE INDEX idx_tracks_hash ON tracks(hash);
CREATE INDEX idx_tracks_path ON tracks(path);

CREATE INDEX idx_playlists_parent ON playlists(parent_id);
CREATE INDEX idx_playlists_order ON playlists(order_index);

CREATE INDEX idx_playlist_tracks_track ON playlist_tracks(track_id);
CREATE INDEX idx_playlist_tracks_order ON playlist_tracks(order_index);

CREATE INDEX idx_cue_points_track ON cue_points(track_id);
CREATE INDEX idx_cue_points_type ON cue_points(cue_type);

CREATE INDEX idx_export_jobs_status ON export_jobs(status);
CREATE INDEX idx_export_jobs_created ON export_jobs(created_at);