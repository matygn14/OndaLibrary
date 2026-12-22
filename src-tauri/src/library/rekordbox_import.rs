//! Rekordbox XML import routine
//!
//! Parses Rekordbox XML export format (DJ_PLAYLISTS) and imports tracks,
//! playlists, cue points, and beatgrid data into the masterdb SQLite database.

use crate::analysis::types::{BeatGrid, BeatGridBeat};
use crate::library::repository::{PlaylistRepository, TrackRepository};
use crate::library::types::{CueType, RekordboxImportResult};
use crate::utils::error::{AppError, AppResult, LibraryError};
use chrono::{NaiveDate, TimeZone, Utc};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashMap;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use url::Url;
use uuid::Uuid;

/// Import a Rekordbox XML file into the library database
pub fn import_rekordbox_xml(
    xml_path: &str,
    track_repo: Arc<TrackRepository>,
    playlist_repo: Arc<PlaylistRepository>,
    db_pool: Arc<Mutex<Connection>>,
) -> AppResult<RekordboxImportResult> {
    let mut result = RekordboxImportResult::default();

    // Parse the XML file
    let file = std::fs::File::open(xml_path).map_err(|e| {
        AppError::Library(LibraryError::ImportError(format!(
            "Failed to open XML file: {}",
            e
        )))
    })?;

    let buf_reader = BufReader::new(file);
    let mut reader = Reader::from_reader(buf_reader);
    reader.trim_text(true);
    reader.expand_empty_elements(true);

    let mut in_collection = false;
    let mut in_playlists = false;
    let mut current_track: Option<RekordboxTrack> = None;
    let mut tracks: HashMap<u32, RekordboxTrack> = HashMap::new(); // TrackID -> Track
    let mut playlists: Vec<RekordboxPlaylist> = Vec::new();
    let mut playlist_hierarchy: HashMap<u32, Vec<u32>> = HashMap::new(); // parent_id -> child_ids
    let mut playlist_tracks: HashMap<u32, Vec<u32>> = HashMap::new(); // playlist_id -> track_ids
    let mut track_id_to_location: HashMap<u32, String> = HashMap::new(); // TrackID -> location URL
    let mut location_to_track_id: HashMap<String, u32> = HashMap::new(); // location -> TrackID

    let mut buf = Vec::new();
    let mut node_stack: Vec<u32> = Vec::new();
    let mut next_node_id: u32 = 1;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name_bytes = e.name();
                let name = name_bytes.as_ref();
                match name {
                    b"COLLECTION" => {
                        in_collection = true;
                    }
                    b"TRACK" if in_collection => {
                        current_track = Some(parse_track_element(&e)?);
                    }
                    b"TEMPO" => {
                        if let Some(track) = current_track.as_mut() {
                            track.tempos.push(parse_tempo_element(&e)?);
                        }
                    }
                    b"POSITION_MARK" => {
                        if let Some(track) = current_track.as_mut() {
                            track.position_marks.push(parse_position_mark_element(&e)?);
                        }
                    }
                    b"PLAYLISTS" => {
                        in_playlists = true;
                    }
                    b"NODE" if in_playlists => {
                        let (node_id, name, node_type, parent_id) =
                            parse_node_element(&e, &node_stack, &mut next_node_id)?;
                        if node_type == 1 {
                            // It's a playlist
                            playlists.push(RekordboxPlaylist {
                                id: node_id,
                                name,
                                parent_id,
                                _track_ids: Vec::new(),
                            });
                        } else if node_type == 0 {
                            // It's a folder
                            if let Some(parent) = parent_id {
                                playlist_hierarchy.entry(parent).or_default().push(node_id);
                            }
                        }
                        node_stack.push(node_id);
                    }
                    b"TRACK" if in_playlists => {
                        // Track reference inside a playlist
                        if let Some(track_key) = parse_track_ref_element(&e)?
                            && let Some(current_node) = node_stack.last().copied()
                        {
                            playlist_tracks
                                .entry(current_node)
                                .or_default()
                                .push(track_key);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                let name_bytes = e.name();
                let name = name_bytes.as_ref();
                match name {
                    b"COLLECTION" => {
                        in_collection = false;
                    }
                    b"TRACK" if in_collection => {
                        if let Some(track) = current_track.take() {
                            track_id_to_location.insert(track.track_id, track.location.clone());
                            location_to_track_id.insert(track.location.clone(), track.track_id);
                            tracks.insert(track.track_id, track);
                        }
                    }
                    b"PLAYLISTS" => {
                        in_playlists = false;
                    }
                    b"NODE" if in_playlists => {
                        node_stack.pop();
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                result.errors.push(format!("XML parse error: {}", e));
                break;
            }
            _ => {}
        }
        buf.clear();
    }

    // Now import tracks into database
    import_tracks(&tracks, &track_repo, &db_pool, &mut result)?;

    // Import playlists
    import_playlists(
        &playlists,
        &playlist_tracks,
        &track_id_to_location,
        &location_to_track_id,
        &track_repo,
        &playlist_repo,
        &db_pool,
        &mut result,
    )?;

    Ok(result)
}

/// Rekordbox TRACK element parsed data
#[derive(Debug, Clone)]
struct RekordboxTrack {
    track_id: u32,
    name: String,
    artist: Option<String>,
    composer: Option<String>,
    album: Option<String>,
    grouping: Option<String>,
    genre: Option<String>,
    kind: Option<String>,
    size: Option<i64>,
    total_time: Option<f64>,
    disc_number: Option<i32>,
    track_number: Option<i32>,
    year: Option<i32>,
    average_bpm: Option<f64>,
    date_modified: Option<String>,
    date_added: Option<String>,
    bit_rate: Option<i32>,
    sample_rate: Option<f64>,
    comments: Option<String>,
    play_count: Option<i32>,
    last_played: Option<String>,
    rating: Option<i32>,
    location: String,
    remixer: Option<String>,
    tonality: Option<String>,
    label: Option<String>,
    mix: Option<String>,
    colour: Option<String>,
    tempos: Vec<RekordboxTempo>,
    position_marks: Vec<RekordboxPositionMark>,
}

/// Rekordbox TEMPO element (beatgrid)
#[derive(Debug, Clone)]
struct RekordboxTempo {
    inizio: f64,
    bpm: f64,
    metro: String,
    battito: u32,
}

/// Rekordbox POSITION_MARK element (cue points)
#[derive(Debug, Clone)]
struct RekordboxPositionMark {
    name: Option<String>,
    mark_type: u8, // 0=Cue, 1=Fade-In, 2=Fade-Out, 3=Load, 4=Loop
    start: f64,
    end: Option<f64>,
    num: i32, // Hot cue 0=A, 1=B, 2=C... or -1 for Memory cue
}

/// Rekordbox PLAYLIST NODE element
#[derive(Debug, Clone)]
struct RekordboxPlaylist {
    id: u32,
    name: String,
    parent_id: Option<u32>,
    _track_ids: Vec<u32>,
}

/// Parse a TRACK element attributes
fn parse_track_element(e: &BytesStart) -> AppResult<RekordboxTrack> {
    let mut track = RekordboxTrack {
        track_id: 0,
        name: String::new(),
        artist: None,
        composer: None,
        album: None,
        grouping: None,
        genre: None,
        kind: None,
        size: None,
        total_time: None,
        disc_number: None,
        track_number: None,
        year: None,
        average_bpm: None,
        date_modified: None,
        date_added: None,
        bit_rate: None,
        sample_rate: None,
        comments: None,
        play_count: None,
        last_played: None,
        rating: None,
        location: String::new(),
        remixer: None,
        tonality: None,
        label: None,
        mix: None,
        colour: None,
        tempos: Vec::new(),
        position_marks: Vec::new(),
    };

    for attr in e.attributes().flatten() {
        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
        let value = std::str::from_utf8(&attr.value).unwrap_or("");

        match key {
            "TrackID" => track.track_id = value.parse().unwrap_or(0),
            "Name" => track.name = value.to_string(),
            "Artist" => track.artist = Some(value.to_string()),
            "Composer" => track.composer = Some(value.to_string()),
            "Album" => track.album = Some(value.to_string()),
            "Grouping" => track.grouping = Some(value.to_string()),
            "Genre" => track.genre = Some(value.to_string()),
            "Kind" => track.kind = Some(value.to_string()),
            "Size" => track.size = value.parse().ok(),
            "TotalTime" => track.total_time = value.parse().ok(),
            "DiscNumber" => track.disc_number = value.parse().ok(),
            "TrackNumber" => track.track_number = value.parse().ok(),
            "Year" => track.year = value.parse().ok(),
            "AverageBpm" => track.average_bpm = value.parse().ok(),
            "DateModified" => track.date_modified = Some(value.to_string()),
            "DateAdded" => track.date_added = Some(value.to_string()),
            "BitRate" => track.bit_rate = value.parse().ok(),
            "SampleRate" => track.sample_rate = value.parse().ok(),
            "Comments" => track.comments = Some(value.to_string()),
            "PlayCount" => track.play_count = value.parse().ok(),
            "LastPlayed" => track.last_played = Some(value.to_string()),
            "Rating" => track.rating = value.parse().ok(),
            "Location" => track.location = value.to_string(),
            "Remixer" => track.remixer = Some(value.to_string()),
            "Tonality" => track.tonality = Some(value.to_string()),
            "Label" => track.label = Some(value.to_string()),
            "Mix" => track.mix = Some(value.to_string()),
            "Colour" => track.colour = Some(value.to_string()),
            _ => {}
        }
    }

    Ok(track)
}

/// Parse a TEMPO element (beatgrid entry)
fn parse_tempo_element(e: &BytesStart) -> AppResult<RekordboxTempo> {
    let mut tempo = RekordboxTempo {
        inizio: 0.0,
        bpm: 0.0,
        metro: "4/4".to_string(),
        battito: 1,
    };

    for attr in e.attributes().flatten() {
        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
        let value = std::str::from_utf8(&attr.value).unwrap_or("");

        match key {
            "Inizio" => tempo.inizio = value.parse().unwrap_or(0.0),
            "Bpm" => tempo.bpm = value.parse().unwrap_or(0.0),
            "Metro" => tempo.metro = value.to_string(),
            "Battito" => tempo.battito = value.parse().unwrap_or(1),
            _ => {}
        }
    }

    Ok(tempo)
}

/// Parse a POSITION_MARK element (cue point)
fn parse_position_mark_element(e: &BytesStart) -> AppResult<RekordboxPositionMark> {
    let mut mark = RekordboxPositionMark {
        name: None,
        mark_type: 0,
        start: 0.0,
        end: None,
        num: -1,
    };

    for attr in e.attributes().flatten() {
        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
        let value = std::str::from_utf8(&attr.value).unwrap_or("");

        match key {
            "Name" => mark.name = Some(value.to_string()),
            "Type" => mark.mark_type = value.parse().unwrap_or(0),
            "Start" => mark.start = value.parse().unwrap_or(0.0),
            "End" => mark.end = value.parse().ok(),
            "Num" => mark.num = value.parse().unwrap_or(-1),
            _ => {}
        }
    }

    Ok(mark)
}

/// Parse a NODE element (playlist or folder)
fn parse_node_element(
    e: &BytesStart,
    node_stack: &[u32],
    next_node_id: &mut u32,
) -> AppResult<(u32, String, u8, Option<u32>)> {
    let mut name = String::new();
    let mut node_type = 0;

    for attr in e.attributes().flatten() {
        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
        let value = std::str::from_utf8(&attr.value).unwrap_or("");

        match key {
            "Name" => name = value.to_string(),
            "Type" => node_type = value.parse().unwrap_or(0),
            _ => {}
        }
    }

    // Parent is the last item in the stack
    let parent_id = node_stack.last().copied();

    let node_id = *next_node_id;
    *next_node_id += 1;

    Ok((node_id, name, node_type, parent_id))
}

/// Parse a TRACK reference element inside a playlist
fn parse_track_ref_element(e: &BytesStart) -> AppResult<Option<u32>> {
    for attr in e.attributes().flatten() {
        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
        let value = std::str::from_utf8(&attr.value).unwrap_or("");

        if key == "Key" {
            return Ok(Some(value.parse().unwrap_or(0)));
        }
    }
    Ok(None)
}

/// Convert file:// URL to local path
fn location_to_path(location: &str) -> AppResult<PathBuf> {
    let url = Url::parse(location).map_err(|e| {
        AppError::Library(LibraryError::ImportError(format!(
            "Invalid location URL: {}",
            e
        )))
    })?;

    if url.scheme() != "file" {
        return Err(AppError::Library(LibraryError::ImportError(format!(
            "Non-file URL scheme: {}",
            location
        ))));
    }

    let path_str = url.path();
    // Remove leading slash on Windows if present
    let path = if cfg!(windows) && path_str.starts_with('/') {
        &path_str[1..]
    } else {
        path_str
    };

    // URL decode
    let decoded = urlencoding::decode(path).map_err(|e| {
        AppError::Library(LibraryError::ImportError(format!(
            "Failed to decode URL: {}",
            e
        )))
    })?;

    Ok(PathBuf::from(decoded.as_ref()))
}

/// Import tracks into the database
fn import_tracks(
    tracks: &HashMap<u32, RekordboxTrack>,
    _track_repo: &TrackRepository,
    db_pool: &Arc<Mutex<Connection>>,
    result: &mut RekordboxImportResult,
) -> AppResult<()> {
    let conn = db_pool.lock().unwrap();

    // Prepare statements
    let mut insert_track = conn.prepare(
        "INSERT OR IGNORE INTO tracks (
            path, hash, title, artist, album, genre, duration_ms, sample_rate, channels, bitrate,
            date_added, date_modified, comment, composer, year, label, track_number, disc_number,
            album_artist, remixer, original_artist, release_date, file_size, created_date,
            rating, artwork, mix_dj, bit_depth, message, color, my_label, attribute, preview,
            publish_track_info, dj_play
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
    )?;

    let mut insert_analysis = conn.prepare(
        "INSERT OR REPLACE INTO analysis (track_id, bpm, bpm_confidence, key, key_confidence, beatgrid_json, loudness_lufs, loudness_true_peak, analyzed_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"
    )?;

    let mut insert_cue = conn.prepare(
        "INSERT INTO cue_points (track_id, cue_type, position_beats, position_ms, color, label, hotkey)
         VALUES (?, ?, ?, ?, ?, ?, ?)"
    )?;

    // First pass: insert tracks
    for rb_track in tracks.values() {
        let path = match location_to_path(&rb_track.location) {
            Ok(p) => p,
            Err(e) => {
                result
                    .errors
                    .push(format!("Track {}: invalid location: {}", rb_track.name, e));
                result.tracks_failed += 1;
                continue;
            }
        };

        // Check if track already exists (by path)
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM tracks WHERE path = ?",
                params![path.to_string_lossy().to_string()],
                |row| row.get(0),
            )
            .optional()?;

        if existing.is_some() {
            result.tracks_skipped += 1;
            continue;
        }

        // Compute file hash (for duplicate detection in future)
        let hash = compute_file_hash(&path).unwrap_or_else(|_| Uuid::new_v4().to_string());

        // Parse dates
        let date_added =
            parse_date(&rb_track.date_added).unwrap_or_else(|| Utc::now().timestamp_millis());
        let date_modified =
            parse_date(&rb_track.date_modified).unwrap_or_else(|| Utc::now().timestamp_millis());

        // Duration in milliseconds
        let duration_ms = rb_track
            .total_time
            .map(|t| (t * 1000.0) as i64)
            .unwrap_or(0);

        // Sample rate
        let sample_rate = rb_track.sample_rate.map(|s| s as i32);

        // Channels (default to 2)
        let channels = 2;

        // Bitrate in kbps
        let bitrate = rb_track.bit_rate;

        // File size
        let file_size = rb_track.size;

        // Rating: Rekordbox uses 0, 51, 102, 153, 204, 255 -> normalize to 0-100
        let rating = rb_track.rating.map(|r| ((r as f32 / 255.0) * 100.0) as i32);

        // Color from Rekordbox colour field
        let color = rb_track.colour.clone();

        match insert_track.execute(params![
            path.to_string_lossy().to_string(),
            hash,
            Some(rb_track.name.clone()),
            rb_track.artist.clone(),
            rb_track.album.clone(),
            rb_track.genre.clone(),
            duration_ms,
            sample_rate,
            Some(channels),
            bitrate,
            date_added,
            date_modified,
            rb_track.comments.clone(),
            rb_track.composer.clone(),
            rb_track.year,
            rb_track.label.clone(),
            rb_track.track_number,
            rb_track.disc_number,
            rb_track.artist.clone(), // album_artist - use artist as fallback
            rb_track.remixer.clone(),
            None::<String>, // original_artist
            rb_track.date_added.clone(),
            file_size,
            None::<i64>, // created_date
            rating,
            None::<String>, // artwork
            rb_track.mix.clone(),
            None::<i32>,    // bit_depth
            None::<String>, // message
            color,
            rb_track.grouping.clone(), // my_label
            rb_track.kind.clone(),     // attribute
            None::<bool>,              // preview
            None::<bool>,              // publish_track_info
            None::<bool>,              // dj_play
        ]) {
            Ok(_) => {
                let track_id = conn.last_insert_rowid();
                result.tracks_imported += 1;

                // Import beatgrid (TEMPO data) as analysis
                if !rb_track.tempos.is_empty() {
                    if let Err(e) = import_beatgrid(
                        &mut insert_analysis,
                        track_id,
                        &rb_track.tempos,
                        rb_track.average_bpm,
                    ) {
                        result.errors.push(format!(
                            "Track {}: failed to import beatgrid: {}",
                            rb_track.name, e
                        ));
                    } else {
                        result.beatgrids_imported += 1;
                    }
                }

                // Import cue points (POSITION_MARK data)
                if !rb_track.position_marks.is_empty() {
                    if let Err(e) =
                        import_cue_points(&mut insert_cue, track_id, &rb_track.position_marks)
                    {
                        result.errors.push(format!(
                            "Track {}: failed to import cues: {}",
                            rb_track.name, e
                        ));
                    } else {
                        result.cues_imported += rb_track.position_marks.len();
                    }
                }
            }
            Err(e) => {
                result
                    .errors
                    .push(format!("Track {}: failed to insert: {}", rb_track.name, e));
                result.tracks_failed += 1;
            }
        }
    }

    Ok(())
}

/// Import beatgrid data from TEMPO elements
fn import_beatgrid(
    stmt: &mut rusqlite::Statement,
    track_id: i64,
    tempos: &[RekordboxTempo],
    average_bpm: Option<f64>,
) -> AppResult<()> {
    let mut beats = Vec::new();
    let mut downbeats = Vec::new();
    let mut beat_details = Vec::new();

    // Sort tempos by position
    let mut sorted_tempos = tempos.to_vec();
    sorted_tempos.sort_by(|a, b| a.inizio.partial_cmp(&b.inizio).unwrap());

    for tempo in &sorted_tempos {
        let time_sec = tempo.inizio;
        let beat_number = tempo.battito as u8;
        let bpm = tempo.bpm as f32;
        let tempo_centi = (bpm * 100.0).round().clamp(6000.0, 20000.0) as u16;
        let _time_sig = parse_time_signature(&tempo.metro);

        beats.push(time_sec);
        if beat_number == 1 {
            downbeats.push(time_sec);
        }

        beat_details.push(BeatGridBeat {
            beat_number,
            tempo: tempo_centi,
            time: time_sec,
        });
    }

    let bpm = average_bpm.map(|b| b as f32).unwrap_or_else(|| {
        if !sorted_tempos.is_empty() {
            sorted_tempos[0].bpm as f32
        } else {
            120.0
        }
    });

    let time_signature = if !sorted_tempos.is_empty() {
        parse_time_signature(&sorted_tempos[0].metro)
    } else {
        (4, 4)
    };

    let first_beat_offset = beats.first().copied().unwrap_or(0.0);

    let beatgrid = BeatGrid {
        beats,
        downbeats,
        bpm,
        time_signature,
        first_beat_offset,
        beat_details,
        anchors: Vec::new(), // Empty anchors for imported constant tempo grids
    };

    let beatgrid_json = serde_json::to_string(&beatgrid).map_err(|e| {
        AppError::Library(LibraryError::ImportError(format!(
            "Failed to serialize beatgrid: {}",
            e
        )))
    })?;

    let analyzed_at = Utc::now().timestamp_millis();

    stmt.execute(params![
        track_id,
        beatgrid.bpm,
        0.9,       // bpm_confidence
        "Unknown", // key - not available from TEMPO
        0.0,       // key_confidence
        beatgrid_json,
        -60.0, // loudness_lufs placeholder
        -1.0,  // loudness_true_peak placeholder
        analyzed_at,
    ])?;

    Ok(())
}

/// Import cue points from POSITION_MARK elements
fn import_cue_points(
    stmt: &mut rusqlite::Statement,
    track_id: i64,
    marks: &[RekordboxPositionMark],
) -> AppResult<()> {
    for mark in marks {
        let cue_type = match mark.mark_type {
            0 => CueType::Hot,
            1 => CueType::FadeIn,
            2 => CueType::FadeOut,
            3 => CueType::Load,
            4 => CueType::Hot, // Loop -> treat as hot cue
            _ => CueType::Memory,
        };

        // Hot cues have Num >= 0 (0=A, 1=B, 2=C...), Memory cues have Num = -1
        let hotkey = if mark.num >= 0 && mark.num <= 7 {
            Some(mark.num)
        } else {
            None
        };

        let position_ms = (mark.start * 1000.0) as i64;
        // Approximate beats (assuming 120 BPM for now, will be updated when analyzed)
        let position_beats = position_ms as f64 / 500.0; // 120 BPM = 500ms per beat

        stmt.execute(params![
            track_id,
            cue_type.to_string(),
            position_beats,
            position_ms,
            None::<String>, // color
            mark.name.clone(),
            hotkey,
        ])?;
    }
    Ok(())
}

/// Import playlists and their track associations
#[allow(clippy::too_many_arguments)]
fn import_playlists(
    playlists: &[RekordboxPlaylist],
    playlist_tracks: &HashMap<u32, Vec<u32>>,
    track_id_to_location: &HashMap<u32, String>,
    _location_to_track_id: &HashMap<String, u32>,
    _track_repo: &TrackRepository,
    playlist_repo: &PlaylistRepository,
    db_pool: &Arc<Mutex<Connection>>,
    result: &mut RekordboxImportResult,
) -> AppResult<()> {
    let conn = db_pool.lock().unwrap();

    // Map from Rekordbox NODE ID to our database playlist ID
    let mut node_id_to_db_id: HashMap<u32, i64> = HashMap::new();

    // First, create all playlists (folders and playlists)
    for rb_playlist in playlists {
        let parent_db_id = rb_playlist
            .parent_id
            .and_then(|pid| node_id_to_db_id.get(&pid).copied());

        match playlist_repo.create(&rb_playlist.name, parent_db_id) {
            Ok(db_id) => {
                node_id_to_db_id.insert(rb_playlist.id, db_id);
                result.playlists_imported += 1;
            }
            Err(e) => {
                result.errors.push(format!(
                    "Failed to create playlist '{}': {}",
                    rb_playlist.name, e
                ));
            }
        }
    }

    // Now add tracks to playlists
    for (node_id, track_keys) in playlist_tracks {
        if let Some(&db_playlist_id) = node_id_to_db_id.get(node_id) {
            let mut db_track_ids = Vec::new();

            for track_key in track_keys {
                // Find the location URL for this track key
                if let Some(location) = track_id_to_location.get(track_key) {
                    // Now find the track in our database by path
                    let path = match location_to_path(location) {
                        Ok(p) => p,
                        Err(_) => continue,
                    };

                    // Look up the track by path - we need to add get_by_path to TrackRepository
                    // For now, search by path using a direct query
                    let track = conn.query_row(
                        "SELECT id, path, hash, title, artist, album, genre, bpm, key, duration_ms, sample_rate, channels, date_added, date_modified, bitrate, comment, composer, year, label, track_number, disc_number, album_artist, remixer, original_artist, release_date, file_size, created_date, rating, artwork, mix_dj, bit_depth, message, color, my_label, attribute, preview, publish_track_info, dj_play FROM tracks WHERE path = ?",
                        params![path.to_string_lossy().to_string()],
                        |row| {
                            let date_added_ts: i64 = row.get(12)?;
                            let date_modified_ts: i64 = row.get(13)?;
                            Ok(crate::library::types::Track {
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
                                date_added: chrono::Utc.timestamp_millis_opt(date_added_ts).single().unwrap_or_else(chrono::Utc::now),
                                date_modified: chrono::Utc.timestamp_millis_opt(date_modified_ts).single().unwrap_or_else(chrono::Utc::now),
                            })
                        },
                    ).optional()?;

                    if let Some(track) = track {
                        db_track_ids.push(track.id);
                    }
                }
            }

            if !db_track_ids.is_empty()
                && let Err(e) = playlist_repo.add_tracks(db_playlist_id, &db_track_ids)
            {
                result.errors.push(format!(
                    "Failed to add tracks to playlist {}: {}",
                    node_id, e
                ));
            }
        }
    }

    Ok(())
}

/// Parse date string (yyyy-mm-dd) to timestamp millis
fn parse_date(date_str: &Option<String>) -> Option<i64> {
    date_str.as_ref().and_then(|s| {
        NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .ok()
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|dt| dt.and_utc().timestamp_millis())
    })
}

/// Parse time signature string (e.g., "4/4", "3/4")
fn parse_time_signature(s: &str) -> (u8, u8) {
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() == 2 {
        (parts[0].parse().unwrap_or(4), parts[1].parse().unwrap_or(4))
    } else {
        (4, 4)
    }
}

/// Compute file hash
fn compute_file_hash(path: &PathBuf) -> AppResult<String> {
    use std::fs::File;
    use std::io::{BufReader, Read};

    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut buffer = vec![0u8; 8192];
    let mut hasher = xxhash_rust::xxh3::Xxh3::new();

    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }

    Ok(format!("{:016x}", hasher.digest()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_time_signature() {
        assert_eq!(parse_time_signature("4/4"), (4, 4));
        assert_eq!(parse_time_signature("3/4"), (3, 4));
        assert_eq!(parse_time_signature("6/8"), (6, 8));
        assert_eq!(parse_time_signature("invalid"), (4, 4));
    }

    #[test]
    fn test_parse_date() {
        assert!(parse_date(&Some("2024-01-15".to_string())).is_some());
        assert!(parse_date(&None).is_none());
        assert!(parse_date(&Some("invalid".to_string())).is_none());
    }
}
