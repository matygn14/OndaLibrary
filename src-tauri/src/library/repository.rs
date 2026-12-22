use crate::library::types::{
    AnalysisData, CuePoint, CueType, ExportJob, ExportStatus, NewTrack, Page, PagedResult,
    Playlist, Track, TrackFilter, TrackWithAnalysis,
};
use crate::utils::error::AppResult;
use chrono::{TimeZone, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::sync::{Arc, Mutex};

/// Columns shared by every SELECT that builds a [Track] (order matters:
/// positional reads in `row_to_track`).
const TRACK_COLUMNS: &str = "id, path, hash, title, artist, album, genre, bpm, key, duration_ms, \
     sample_rate, channels, date_added, date_modified, bitrate, comment, composer, year, label, \
     track_number, disc_number, album_artist, remixer, original_artist, release_date, file_size, \
     created_date, rating, artwork, mix_dj, bit_depth, message, color, my_label, attribute, \
     preview, publish_track_info, dj_play";

/// Same column list with a `t.` alias prefix (for joined SELECTs).
fn track_columns_t() -> String {
    TRACK_COLUMNS
        .split(',')
        .map(|c| format!("t.{}", c.trim()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Row to Track conversion
fn row_to_track(row: &Row) -> rusqlite::Result<Track> {
    let date_added_ts: i64 = row.get(12)?;
    let date_modified_ts: i64 = row.get(13)?;
    Ok(Track {
        id: row.get(0)?,
        path: row.get(1)?,
        hash: row.get(2)?,
        title: row.get(3)?,
        artist: row.get(4)?,
        album: row.get(5)?,
        genre: row.get(6)?,
        bpm: row.get(7)?,
        key: row.get(8)?,
        duration_ms: row.get(9)?,
        sample_rate: row.get(10)?,
        channels: row.get(11)?,
        bitrate: row.get(14)?,
        comment: row.get(15)?,
        composer: row.get(16)?,
        year: row.get(17)?,
        label: row.get(18)?,
        track_number: row.get(19)?,
        disc_number: row.get(20)?,
        album_artist: row.get(21)?,
        remixer: row.get(22)?,
        original_artist: row.get(23)?,
        release_date: row.get(24)?,
        file_size: row.get(25)?,
        created_date: row.get(26)?,
        rating: row.get(27)?,
        artwork: row.get(28)?,
        mix_dj: row.get(29)?,
        bit_depth: row.get(30)?,
        message: row.get(31)?,
        color: row.get(32)?,
        my_label: row.get(33)?,
        attribute: row.get(34)?,
        preview: row.get(35)?,
        publish_track_info: row.get(36)?,
        dj_play: row.get(37)?,
        date_added: Utc
            .timestamp_millis_opt(date_added_ts)
            .single()
            .unwrap_or_else(Utc::now),
        date_modified: Utc
            .timestamp_millis_opt(date_modified_ts)
            .single()
            .unwrap_or_else(Utc::now),
    })
}

/// Track repository for database operations
pub struct TrackRepository {
    pool: Arc<Mutex<Connection>>,
}

impl TrackRepository {
    pub fn new(pool: Arc<Mutex<Connection>>) -> Self {
        Self { pool }
    }

    /// List tracks with filtering and pagination
    pub fn list(&self, filter: TrackFilter, page: Page) -> AppResult<PagedResult<Track>> {
        let conn = self.pool.lock().unwrap();
        let mut where_clauses = Vec::new();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        // Build WHERE clause
        if let Some(query) = &filter.query {
            where_clauses.push("(title LIKE ? OR artist LIKE ? OR album LIKE ?)");
            let like = format!("%{}%", query);
            params_vec.push(Box::new(like.clone()));
            params_vec.push(Box::new(like.clone()));
            params_vec.push(Box::new(like));
        }
        if let Some(artist) = &filter.artist {
            where_clauses.push("artist = ?");
            params_vec.push(Box::new(artist.clone()));
        }
        if let Some(album) = &filter.album {
            where_clauses.push("album = ?");
            params_vec.push(Box::new(album.clone()));
        }
        if let Some(genre) = &filter.genre {
            where_clauses.push("genre = ?");
            params_vec.push(Box::new(genre.clone()));
        }
        if let Some(bpm_min) = filter.bpm_min {
            where_clauses.push("bpm >= ?");
            params_vec.push(Box::new(bpm_min));
        }
        if let Some(bpm_max) = filter.bpm_max {
            where_clauses.push("bpm <= ?");
            params_vec.push(Box::new(bpm_max));
        }
        if let Some(key) = &filter.key {
            where_clauses.push("key = ?");
            params_vec.push(Box::new(key.clone()));
        }
        if let Some(playlist_id) = filter.playlist_id {
            where_clauses
                .push("id IN (SELECT track_id FROM playlist_tracks WHERE playlist_id = ?)");
            params_vec.push(Box::new(playlist_id));
        }
        if let Some(has_analysis) = filter.has_analysis {
            if has_analysis {
                where_clauses.push("bpm IS NOT NULL AND key IS NOT NULL");
            } else {
                where_clauses.push("(bpm IS NULL OR key IS NULL)");
            }
        }

        let where_clause = if where_clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", where_clauses.join(" AND "))
        };

        // Count total
        let count_sql = format!("SELECT COUNT(*) FROM tracks {}", where_clause);
        let total: i64 = conn.query_row(
            &count_sql,
            rusqlite::params_from_iter(params_vec.iter().map(|p| p.as_ref())),
            |row| row.get(0),
        )?;

        // Get paged results
        let sql = format!(
            "SELECT {} FROM tracks {} ORDER BY date_added DESC LIMIT ? OFFSET ?",
            TRACK_COLUMNS, where_clause
        );

        let mut stmt = conn.prepare(&sql)?;
        let mut params_with_page = params_vec;
        params_with_page.push(Box::new(page.limit));
        params_with_page.push(Box::new(page.offset));

        let tracks = stmt
            .query_map(
                rusqlite::params_from_iter(params_with_page.iter().map(|p| p.as_ref())),
                row_to_track,
            )?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(PagedResult {
            items: tracks,
            total,
            offset: page.offset,
            limit: page.limit,
        })
    }

    /// Get all tracks in the library (no filtering or pagination)
    pub fn list_all(&self) -> AppResult<Vec<Track>> {
        let conn = self.pool.lock().unwrap();
        let sql = format!("SELECT {} FROM tracks ORDER BY id", TRACK_COLUMNS);
        let mut stmt = conn.prepare(&sql)?;
        let tracks = stmt
            .query_map([], row_to_track)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(tracks)
    }

    /// Get a single track by ID
    pub fn get(&self, id: i64) -> AppResult<Option<Track>> {
        let conn = self.pool.lock().unwrap();
        let sql = format!("SELECT {} FROM tracks WHERE id = ?", TRACK_COLUMNS);
        let track = conn.query_row(&sql, params![id], row_to_track).optional()?;
        Ok(track)
    }

    /// Get track with analysis data
    pub fn get_with_analysis(&self, id: i64) -> AppResult<Option<TrackWithAnalysis>> {
        let conn = self.pool.lock().unwrap();
        // Fetch the track directly (not via self.get, which would deadlock
        // the same std::sync::Mutex a second time).
        let track: Option<Track> = conn
            .query_row(
                &format!("SELECT {} FROM tracks WHERE id = ?", TRACK_COLUMNS),
                params![id],
                row_to_track,
            )
            .optional()?;
        if let Some(track) = track {
            let analysis: Option<AnalysisData> = conn.query_row(
                "SELECT track_id, bpm, bpm_confidence, key, key_is_minor, camelot, key_confidence, beatgrid_json, waveform_json, band_energy_json, loudness_lufs, loudness_true_peak, analyzed_at FROM analysis WHERE track_id = ?",
                params![id],
                |row| {
                    let analyzed_at_ts: i64 = row.get(12)?;
                    let is_minor_i: i64 = row.get(4)?;
                    Ok(AnalysisData {
                        track_id: row.get(0)?,
                        bpm: row.get(1)?,
                        bpm_confidence: row.get(2)?,
                        key: row.get(3)?,
                        is_minor: is_minor_i != 0,
                        camelot: row.get(5)?,
                        key_confidence: row.get(6)?,
                        beatgrid_json: row.get(7)?,
                        waveform_json: row.get(8)?,
                        band_energy_json: row.get(9)?,
                        loudness_lufs: row.get(10)?,
                        loudness_true_peak: row.get(11)?,
                        analyzed_at: Utc.timestamp_millis_opt(analyzed_at_ts).single().unwrap_or_else(Utc::now),
                    })
                },
            ).optional()?;

            Ok(Some(TrackWithAnalysis { track, analysis }))
        } else {
            Ok(None)
        }
    }

    /// Insert a new track
    pub fn insert(&self, track: &NewTrack) -> AppResult<i64> {
        let conn = self.pool.lock().unwrap();
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO tracks (path, hash, title, artist, album, genre, duration_ms, sample_rate, channels, bitrate,
                date_added, date_modified, comment, composer, year, label, track_number, disc_number,
                album_artist, remixer, original_artist, release_date, file_size, created_date,
                rating, artwork, mix_dj, bit_depth, message, color, my_label, attribute, preview,
                publish_track_info, dj_play)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                    ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                track.path.display().to_string(),
                track.hash,
                track.title,
                track.artist,
                track.album,
                track.genre,
                track.duration_ms,
                track.sample_rate,
                track.channels,
                track.bitrate,
                now,
                now,
                track.comment,
                track.composer,
                track.year,
                track.label,
                track.track_number,
                track.disc_number,
                track.album_artist,
                track.remixer,
                track.original_artist,
                track.release_date,
                track.file_size,
                track.created_date,
                track.rating,
                track.artwork,
                track.mix_dj,
                track.bit_depth,
                track.message,
                track.color,
                track.my_label,
                track.attribute,
                track.preview,
                track.publish_track_info,
                track.dj_play
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Update track metadata
    pub fn update(&self, track: &Track) -> AppResult<()> {
        let conn = self.pool.lock().unwrap();
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE tracks SET title = ?, artist = ?, album = ?, genre = ?, bpm = ?, key = ?,
                comment = ?, composer = ?, year = ?, label = ?, track_number = ?, disc_number = ?,
                album_artist = ?, remixer = ?, original_artist = ?, release_date = ?,
                rating = ?, artwork = ?, mix_dj = ?, message = ?, color = ?, my_label = ?,
                attribute = ?, preview = ?, publish_track_info = ?, dj_play = ?, date_modified = ?
             WHERE id = ?",
            params![
                track.title,
                track.artist,
                track.album,
                track.genre,
                track.bpm,
                track.key,
                track.comment,
                track.composer,
                track.year,
                track.label,
                track.track_number,
                track.disc_number,
                track.album_artist,
                track.remixer,
                track.original_artist,
                track.release_date,
                track.rating,
                track.artwork,
                track.mix_dj,
                track.message,
                track.color,
                track.my_label,
                track.attribute,
                track.preview,
                track.publish_track_info,
                track.dj_play,
                now,
                track.id
            ],
        )?;
        Ok(())
    }

    /// Update track analysis data
    pub fn update_analysis(&self, track_id: i64, analysis: &AnalysisData) -> AppResult<()> {
        let conn = self.pool.lock().unwrap();
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "INSERT OR REPLACE INTO analysis (track_id, bpm, bpm_confidence, key, key_is_minor, camelot, key_confidence, beatgrid_json, waveform_json, band_energy_json, loudness_lufs, loudness_true_peak, analyzed_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                track_id, analysis.bpm, analysis.bpm_confidence, analysis.key,
                analysis.is_minor as i64, analysis.camelot, analysis.key_confidence,
                analysis.beatgrid_json, analysis.waveform_json, analysis.band_energy_json,
                analysis.loudness_lufs, analysis.loudness_true_peak, now
            ],
        )?;
        // Also update track table with basic analysis
        conn.execute(
            "UPDATE tracks SET bpm = ?, key = ?, date_modified = ? WHERE id = ?",
            params![analysis.bpm, analysis.key, now, track_id],
        )?;
        Ok(())
    }

    /// Update cue points for a track
    pub fn update_cues(&self, track_id: i64, cues: &[CuePoint]) -> AppResult<()> {
        let conn = self.pool.lock().unwrap();
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM cue_points WHERE track_id = ?",
            params![track_id],
        )?;
        for cue in cues {
            tx.execute(
                "INSERT INTO cue_points (track_id, cue_type, position_beats, position_ms, color, label, hotkey)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
                params![track_id, cue.cue_type.to_string(), cue.position_beats, cue.position_ms, cue.color, cue.label, cue.hotkey],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Get cue points for a track
    pub fn get_cues(&self, track_id: i64) -> AppResult<Vec<CuePoint>> {
        let conn = self.pool.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, track_id, cue_type, position_beats, position_ms, color, label, hotkey FROM cue_points WHERE track_id = ? ORDER BY position_ms"
        )?;
        let cues = stmt
            .query_map(params![track_id], |row| {
                let cue_type_str: String = row.get(2)?;
                let cue_type = match cue_type_str.as_str() {
                    "hot" => CueType::Hot,
                    "memory" => CueType::Memory,
                    "load" => CueType::Load,
                    "fade_in" => CueType::FadeIn,
                    "fade_out" => CueType::FadeOut,
                    _ => CueType::Memory,
                };
                Ok(CuePoint {
                    id: row.get(0)?,
                    track_id: row.get(1)?,
                    cue_type,
                    position_beats: row.get(3)?,
                    position_ms: row.get(4)?,
                    color: row.get(5)?,
                    label: row.get(6)?,
                    hotkey: row.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(cues)
    }

    /// Delete a track
    pub fn delete(&self, id: i64) -> AppResult<()> {
        let conn = self.pool.lock().unwrap();
        conn.execute("DELETE FROM tracks WHERE id = ?", params![id])?;
        Ok(())
    }

    /// Search tracks using FTS5
    pub fn search_fts(&self, query: &str, page: Page) -> AppResult<PagedResult<Track>> {
        let conn = self.pool.lock().unwrap();
        let fts_query = query
            .split_whitespace()
            .map(|w| format!("{}*", w))
            .collect::<Vec<_>>()
            .join(" ");

        // Count total
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM tracks_fts WHERE tracks_fts MATCH ?",
            params![fts_query.clone()],
            |row| row.get(0),
        )?;

        // Get paged results
        let sql = format!(
            "SELECT {}
            FROM tracks t
            JOIN tracks_fts f ON t.id = f.rowid
            WHERE f MATCH ?
            ORDER BY t.date_added DESC
            LIMIT ? OFFSET ?
        ",
            track_columns_t()
        );

        let mut stmt = conn.prepare(&sql)?;
        let tracks = stmt
            .query_map(params![fts_query, page.limit, page.offset], row_to_track)?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(PagedResult {
            items: tracks,
            total,
            offset: page.offset,
            limit: page.limit,
        })
    }

    /// Get track by hash (for duplicate detection)
    pub fn get_by_hash(&self, hash: &str) -> AppResult<Option<Track>> {
        let conn = self.pool.lock().unwrap();
        let sql = format!("SELECT {} FROM tracks WHERE hash = ?", TRACK_COLUMNS);
        let track = conn
            .query_row(&sql, params![hash], row_to_track)
            .optional()?;
        Ok(track)
    }

    /// Get track by file path
    pub fn get_by_path(&self, path: &str) -> AppResult<Option<Track>> {
        let conn = self.pool.lock().unwrap();
        let sql = format!("SELECT {} FROM tracks WHERE path = ?", TRACK_COLUMNS);
        let track = conn
            .query_row(&sql, params![path], row_to_track)
            .optional()?;
        Ok(track)
    }
}

/// Playlist repository
pub struct PlaylistRepository {
    pool: Arc<Mutex<Connection>>,
}

impl PlaylistRepository {
    pub fn new(pool: Arc<Mutex<Connection>>) -> Self {
        Self { pool }
    }

    pub fn list(&self) -> AppResult<Vec<Playlist>> {
        let conn = self.pool.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, parent_id, order_index FROM playlists ORDER BY order_index",
        )?;
        let playlists = stmt
            .query_map([], |row| {
                Ok(Playlist {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    parent_id: row.get(2)?,
                    order_index: row.get(3)?,
                    children: vec![],
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        // Build tree
        Ok(build_playlist_tree(playlists))
    }

    pub fn get(&self, id: i64) -> AppResult<Option<Playlist>> {
        let conn = self.pool.lock().unwrap();
        let playlist = conn
            .query_row(
                "SELECT id, name, parent_id, order_index FROM playlists WHERE id = ?",
                params![id],
                |row| {
                    Ok(Playlist {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        parent_id: row.get(2)?,
                        order_index: row.get(3)?,
                        children: vec![],
                    })
                },
            )
            .optional()?;
        Ok(playlist)
    }

    pub fn create(&self, name: &str, parent_id: Option<i64>) -> AppResult<i64> {
        let conn = self.pool.lock().unwrap();
        let order_index: i32 = conn
            .query_row(
                "SELECT COALESCE(MAX(order_index), -1) + 1 FROM playlists WHERE parent_id = ?",
                params![parent_id],
                |row| row.get(0),
            )
            .unwrap_or(0);
        conn.execute(
            "INSERT INTO playlists (name, parent_id, order_index) VALUES (?, ?, ?)",
            params![name, parent_id, order_index],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn add_tracks(&self, playlist_id: i64, track_ids: &[i64]) -> AppResult<()> {
        let conn = self.pool.lock().unwrap();
        let tx = conn.unchecked_transaction()?;
        let mut max_order: i32 = tx
            .query_row(
                "SELECT COALESCE(MAX(order_index), -1) FROM playlist_tracks WHERE playlist_id = ?",
                params![playlist_id],
                |row| row.get(0),
            )
            .unwrap_or(-1);

        for track_id in track_ids {
            max_order += 1;
            tx.execute(
                "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, order_index) VALUES (?, ?, ?)",
                params![playlist_id, track_id, max_order],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove_tracks(&self, playlist_id: i64, track_ids: &[i64]) -> AppResult<()> {
        let conn = self.pool.lock().unwrap();
        let placeholders = track_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = format!(
            "DELETE FROM playlist_tracks WHERE playlist_id = ? AND track_id IN ({})",
            placeholders
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(playlist_id)];
        for id in track_ids {
            params.push(Box::new(*id));
        }
        conn.execute(
            &sql,
            rusqlite::params_from_iter(params.iter().map(|p| p.as_ref())),
        )?;
        Ok(())
    }

    pub fn get_tracks(&self, playlist_id: i64, page: Page) -> AppResult<PagedResult<Track>> {
        let conn = self.pool.lock().unwrap();
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM playlist_tracks WHERE playlist_id = ?",
            params![playlist_id],
            |row| row.get(0),
        )?;

        let sql = format!(
            "
            SELECT {}
            FROM tracks t
            JOIN playlist_tracks pt ON t.id = pt.track_id
            WHERE pt.playlist_id = ?
            ORDER BY pt.order_index
            LIMIT ? OFFSET ?
        ",
            track_columns_t()
        );

        let mut stmt = conn.prepare(&sql)?;
        let tracks = stmt
            .query_map(params![playlist_id, page.limit, page.offset], row_to_track)?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(PagedResult {
            items: tracks,
            total,
            offset: page.offset,
            limit: page.limit,
        })
    }

    pub fn delete(&self, id: i64) -> AppResult<()> {
        let conn = self.pool.lock().unwrap();
        conn.execute("DELETE FROM playlists WHERE id = ?", params![id])?;
        Ok(())
    }
}

fn build_playlist_tree(mut playlists: Vec<Playlist>) -> Vec<Playlist> {
    let mut map = std::collections::HashMap::new();
    for p in &playlists {
        map.insert(p.id, p.clone());
    }

    let mut roots = Vec::new();
    for p in playlists.drain(..) {
        if let Some(parent_id) = p.parent_id {
            if let Some(parent) = map.get_mut(&parent_id) {
                parent.children.push(p);
            } else {
                roots.push(p);
            }
        } else {
            roots.push(p);
        }
    }
    roots
}

/// Grid repository for beatgrid anchors (Rekordbox-compatible)
pub struct GridRepository {
    pool: Arc<Mutex<Connection>>,
}

impl GridRepository {
    pub fn new(pool: Arc<Mutex<Connection>>) -> Self {
        Self { pool }
    }

    /// Save beatgrid anchors to database
    pub fn save_grid(
        &self,
        track_id: i64,
        anchors_json: &str,
        grid_mode: &str,
        avg_bpm_centi: i32,
        beat_list_signature: Option<i64>,
    ) -> AppResult<()> {
        let conn = self.pool.lock().unwrap();
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "INSERT OR REPLACE INTO grids (track_id, anchors_json, beat_list_signature, grid_mode, avg_bpm_centi, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?,
                COALESCE((SELECT created_at FROM grids WHERE track_id = ?), ?),
                ?)",
            params![track_id, anchors_json, beat_list_signature, grid_mode, avg_bpm_centi, track_id, now, now],
        )?;
        Ok(())
    }

    /// Get beatgrid anchors for a track
    pub fn get_grid(&self, track_id: i64) -> AppResult<Option<GridData>> {
        let conn = self.pool.lock().unwrap();
        let grid = conn.query_row(
            "SELECT track_id, anchors_json, beat_list_signature, grid_mode, avg_bpm_centi, created_at, updated_at FROM grids WHERE track_id = ?",
            params![track_id],
            |row| self.row_to_grid(row),
        ).optional()?;
        Ok(grid)
    }

    fn row_to_grid(&self, row: &Row) -> rusqlite::Result<GridData> {
        let created_ts: i64 = row.get(5)?;
        let updated_ts: i64 = row.get(6)?;
        Ok(GridData {
            track_id: row.get(0)?,
            anchors_json: row.get(1)?,
            beat_list_signature: row.get(2)?,
            grid_mode: row.get(3)?,
            avg_bpm_centi: row.get(4)?,
            created_at: Utc
                .timestamp_millis_opt(created_ts)
                .single()
                .unwrap_or_else(Utc::now),
            updated_at: Utc
                .timestamp_millis_opt(updated_ts)
                .single()
                .unwrap_or_else(Utc::now),
        })
    }
}

/// Grid data from database
#[derive(Debug, Clone)]
pub struct GridData {
    pub track_id: i64,
    pub anchors_json: String,
    pub beat_list_signature: Option<i64>,
    pub grid_mode: String,
    pub avg_bpm_centi: i32,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

/// Export job repository
pub struct ExportJobRepository {
    pool: Arc<Mutex<Connection>>,
}

impl ExportJobRepository {
    pub fn new(pool: Arc<Mutex<Connection>>) -> Self {
        Self { pool }
    }

    pub fn create(&self, job: &ExportJob) -> AppResult<i64> {
        let conn = self.pool.lock().unwrap();
        conn.execute(
            "INSERT INTO export_jobs (job_type, target_path, source_type, source_id, status, progress, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![job.job_type, job.target_path, job.source_type, job.source_id, job.status.to_string(), job.progress, job.created_at.timestamp_millis()],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn update(&self, job: &ExportJob) -> AppResult<()> {
        let conn = self.pool.lock().unwrap();
        conn.execute(
            "UPDATE export_jobs SET status = ?, progress = ?, error_message = ?, started_at = ?, completed_at = ? WHERE id = ?",
            params![job.status.to_string(), job.progress, job.error_message, job.started_at.map(|d| d.timestamp_millis()), job.completed_at.map(|d| d.timestamp_millis()), job.id],
        )?;
        Ok(())
    }

    pub fn get(&self, id: i64) -> AppResult<Option<ExportJob>> {
        let conn = self.pool.lock().unwrap();
        let job = conn.query_row(
            "SELECT id, job_type, target_path, source_type, source_id, status, progress, error_message, created_at, started_at, completed_at FROM export_jobs WHERE id = ?",
            params![id],
            |row| self.row_to_job(row),
        ).optional()?;
        Ok(job)
    }

    pub fn list(&self, status: Option<ExportStatus>) -> AppResult<Vec<ExportJob>> {
        let conn = self.pool.lock().unwrap();
        let (sql, params): (String, Vec<Box<dyn rusqlite::ToSql>>) = if let Some(s) = status {
            ("SELECT id, job_type, target_path, source_type, source_id, status, progress, error_message, created_at, started_at, completed_at FROM export_jobs WHERE status = ? ORDER BY created_at DESC".into(), vec![Box::new(s.to_string())])
        } else {
            ("SELECT id, job_type, target_path, source_type, source_id, status, progress, error_message, created_at, started_at, completed_at FROM export_jobs ORDER BY created_at DESC".into(), vec![])
        };
        let mut stmt = conn.prepare(&sql)?;
        let jobs = stmt
            .query_map(
                rusqlite::params_from_iter(params.iter().map(|p| p.as_ref())),
                |row| self.row_to_job(row),
            )?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(jobs)
    }

    fn row_to_job(&self, row: &Row) -> rusqlite::Result<ExportJob> {
        let status_str: String = row.get(5)?;
        let status = match status_str.as_str() {
            "pending" => ExportStatus::Pending,
            "running" => ExportStatus::Running,
            "completed" => ExportStatus::Completed,
            "failed" => ExportStatus::Failed,
            "cancelled" => ExportStatus::Cancelled,
            _ => ExportStatus::Pending,
        };
        let created_ts: i64 = row.get(8)?;
        let started_ts: Option<i64> = row.get(9)?;
        let completed_ts: Option<i64> = row.get(10)?;

        Ok(ExportJob {
            id: row.get(0)?,
            job_type: row.get(1)?,
            target_path: row.get(2)?,
            source_type: row.get(3)?,
            source_id: row.get(4)?,
            status,
            progress: row.get(6)?,
            error_message: row.get(7)?,
            created_at: Utc
                .timestamp_millis_opt(created_ts)
                .single()
                .unwrap_or_else(Utc::now),
            started_at: started_ts.and_then(|ts| Utc.timestamp_millis_opt(ts).single()),
            completed_at: completed_ts.and_then(|ts| Utc.timestamp_millis_opt(ts).single()),
        })
    }
}
