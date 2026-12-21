//! Library-related Tauri commands

use crate::library::Library;
use crate::library::scanner::Scanner;
use crate::library::types::RekordboxImportResult;
use crate::library::types::{
    AnalysisData, CuePoint, ImportProgress, ImportResult, Page, PagedResult, Playlist, Track,
    TrackFilter, TrackWithAnalysis,
};
use crate::utils::error::AppResult;
use std::path::PathBuf;
use tauri::{Emitter, State};

/// Normalize a path received from Tauri dialog on Windows.
/// Handles file:// URLs, percent-encoding, and extended-length paths.
fn normalize_windows_path(path: &str) -> String {
    let mut normalized = path.to_string();

    // Handle file:// URL scheme
    if normalized.starts_with("file://") {
        // Remove file:// prefix
        normalized = normalized["file://".len()..].to_string();

        // On Windows, file:// URLs can be:
        // file:///C:/path (3 slashes) -> C:/path
        // file://localhost/C:/path -> C:/path
        if normalized.starts_with('/') {
            // Remove leading slash for Windows absolute paths
            normalized = normalized[1..].to_string();
        }
        if normalized.starts_with("localhost/") {
            normalized = normalized["localhost/".len()..].to_string();
        }
    }

    // Percent-decode (handle spaces as %20, etc.)
    normalized = percent_decode(&normalized);

    // Replace forward slashes with backslashes on Windows
    #[cfg(windows)]
    {
        normalized = normalized.replace('/', "\\");
    }

    // Handle Windows extended-length path prefix (\\?\)
    // Not adding it automatically since the path might already work without it

    normalized
}

/// Simple percent-decoding for URL-encoded paths
fn percent_decode(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '%' {
            let hex1 = chars.next();
            let hex2 = chars.next();
            if let (Some(h1), Some(h2)) = (hex1, hex2)
                && let Ok(byte) = u8::from_str_radix(&format!("{}{}", h1, h2), 16)
            {
                result.push(byte as char);
                continue;
            }
            // If decoding failed, keep the original % and continue
            result.push('%');
            if let Some(h1) = hex1 {
                result.push(h1);
            }
            if let Some(h2) = hex2 {
                result.push(h2);
            }
        } else {
            result.push(c);
        }
    }
    result
}

// ===== Track Commands =====

/// List tracks with filtering and pagination
#[tauri::command]
pub fn list_tracks(
    filter: TrackFilter,
    page: Page,
    library: State<'_, Library>,
) -> AppResult<PagedResult<Track>> {
    library.list_tracks(filter, page)
}

/// Get single track by ID
#[tauri::command]
pub fn get_track(id: i64, library: State<'_, Library>) -> AppResult<Option<Track>> {
    library.get_track(id)
}

/// Get track with analysis data
#[tauri::command]
pub fn get_track_with_analysis(
    id: i64,
    library: State<'_, Library>,
) -> AppResult<Option<TrackWithAnalysis>> {
    library.get_track_with_analysis(id)
}

/// Import folder (scan and add tracks)
#[tauri::command]
pub async fn import_folder(
    path: String,
    library: State<'_, Library>,
    app_handle: tauri::AppHandle,
) -> AppResult<ImportResult> {
    use tauri::Manager;

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ImportProgress>();

    // Load config and derive library folder options (MutexGuard scoped to this block
    // so it never crosses an await point, keeping the future Send).
    let config = app_handle.state::<std::sync::Mutex<crate::utils::config::AppConfig>>();
    let (copy_to_library, keep_library_organized, library_base_path) = {
        let lock = config.lock().unwrap();
        let library_config = lock.library.clone();
        // Derive the library base path from masterdb_path (parent directory of the masterdb file)
        // If masterdb_path is not set, fall back to the Documents/OndaLibrary folder
        let library_base_path: Option<std::path::PathBuf> = library_config
            .masterdb_path
            .as_ref()
            .map(|p| {
                std::path::Path::new(p)
                    .parent()
                    .map(|parent| parent.to_path_buf())
                    .unwrap_or_default()
            })
            .or_else(|| {
                directories::UserDirs::new().map(|dirs| {
                    dirs.document_dir()
                        .map(|d| d.join("OndaLibrary"))
                        .unwrap_or_default()
                })
            });
        (
            library_config.copy_to_library,
            library_config.keep_library_organized,
            library_base_path,
        )
    };

    // Clone the repo handle; the spawned task owns a local Scanner so it never
    // holds a std MutexGuard across an await (which would make the future !Send).
    let track_repo = library.tracks().clone();
    let path_buf = PathBuf::from(path);
    let (result_tx, result_rx) = tokio::sync::oneshot::channel();

    tokio::spawn(async move {
        let mut scanner = Scanner::new(track_repo);
        scanner.set_library_options(library_base_path, copy_to_library, keep_library_organized);
        let result = scanner.scan_folder(&path_buf, tx).await;
        let _ = result_tx.send(result);
    });

    // Emit progress events
    while let Some(progress) = rx.recv().await {
        let _ = app_handle.emit("import-progress", &progress);
    }

    // Wait for the import to complete
    match result_rx.await {
        Ok(Ok(import_result)) => Ok(import_result),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(crate::utils::error::AppError::Library(
            crate::utils::error::LibraryError::ImportError("Import task was cancelled".into()),
        )),
    }
}

/// Create a new playlist
#[tauri::command]
pub fn create_playlist(
    name: String,
    parent_id: Option<i64>,
    library: State<'_, Library>,
) -> AppResult<i64> {
    library.create_playlist(&name, parent_id)
}

/// Add tracks to playlist
#[tauri::command]
pub fn add_to_playlist(
    playlist_id: i64,
    track_ids: Vec<i64>,
    library: State<'_, Library>,
) -> AppResult<()> {
    library.add_to_playlist(playlist_id, &track_ids)
}

/// Remove tracks from playlist
#[tauri::command]
pub fn remove_from_playlist(
    playlist_id: i64,
    track_ids: Vec<i64>,
    library: State<'_, Library>,
) -> AppResult<()> {
    library.remove_from_playlist(playlist_id, &track_ids)
}

/// Get playlist tracks
#[tauri::command]
pub fn get_playlist_tracks(
    playlist_id: i64,
    page: Page,
    library: State<'_, Library>,
) -> AppResult<PagedResult<Track>> {
    library.get_playlist_tracks(playlist_id, page)
}

/// List all playlists
#[tauri::command]
pub fn list_playlists(library: State<'_, Library>) -> AppResult<Vec<Playlist>> {
    library.list_playlists()
}

/// Delete a playlist
#[tauri::command]
pub fn delete_playlist(id: i64, library: State<'_, Library>) -> AppResult<()> {
    library.delete_playlist(id)
}

/// Update track metadata
#[tauri::command]
pub fn update_track(track: Track, library: State<'_, Library>) -> AppResult<()> {
    library.update_track(&track)
}

/// Update track analysis data
#[tauri::command]
pub fn update_analysis(
    track_id: i64,
    analysis: AnalysisData,
    library: State<'_, Library>,
) -> AppResult<()> {
    library.update_analysis(track_id, &analysis)
}

/// Update cue points for a track
#[tauri::command]
pub fn update_cues(
    track_id: i64,
    cues: Vec<CuePoint>,
    library: State<'_, Library>,
) -> AppResult<()> {
    library.update_cues(track_id, &cues)
}

/// Get cue points for a track
#[tauri::command]
pub fn get_cues(track_id: i64, library: State<'_, Library>) -> AppResult<Vec<CuePoint>> {
    library.get_cues(track_id)
}

/// Delete a track from library
#[tauri::command]
pub fn delete_track(id: i64, library: State<'_, Library>) -> AppResult<()> {
    library.delete_track(id)
}

/// Remove a track from the collection: always drops the library record, and
/// when `also_delete_file` is set, also deletes the audio file from disk.
#[tauri::command]
pub fn remove_track_from_collection(
    id: i64,
    also_delete_file: bool,
    library: State<'_, Library>,
) -> AppResult<()> {
    library.remove_track(id, also_delete_file)
}

/// Search tracks using FTS5
#[tauri::command]
pub fn search_tracks(
    query: String,
    page: Page,
    library: State<'_, Library>,
) -> AppResult<PagedResult<Track>> {
    library.search_tracks(&query, page)
}

/// Import Rekordbox XML file
#[tauri::command]
pub fn import_rekordbox_xml(
    xml_path: String,
    library: State<'_, Library>,
) -> AppResult<RekordboxImportResult> {
    library.import_rekordbox_xml(&xml_path)
}

/// Import a single track file into the library
#[tauri::command]
pub async fn import_track(
    path: String,
    library: State<'_, Library>,
    app_handle: tauri::AppHandle,
) -> AppResult<Option<Track>> {
    use tauri::Manager;
    let normalized_path = normalize_windows_path(&path);

    // Load config and derive library folder options (MutexGuard scoped to this block
    // so it never crosses an await point, keeping the future Send).
    let (copy_to_library, keep_library_organized, library_base_path) = {
        let config = app_handle.state::<std::sync::Mutex<crate::utils::config::AppConfig>>();
        let lock = config.lock().unwrap();
        let library_config = lock.library.clone();
        // Derive the library base path from masterdb_path (parent directory of the masterdb file)
        // If masterdb_path is not set, fall back to the Documents/OndaLibrary folder
        let library_base_path: Option<std::path::PathBuf> = library_config
            .masterdb_path
            .as_ref()
            .map(|p| {
                std::path::Path::new(p)
                    .parent()
                    .map(|parent| parent.to_path_buf())
                    .unwrap_or_default()
            })
            .or_else(|| {
                directories::UserDirs::new().map(|dirs| {
                    dirs.document_dir()
                        .map(|d| d.join("OndaLibrary"))
                        .unwrap_or_default()
                })
            });
        (
            library_config.copy_to_library,
            library_config.keep_library_organized,
            library_base_path,
        )
    };

    let track_repo = library.tracks().clone();
    let path_buf = PathBuf::from(&normalized_path);

    let (result_tx, result_rx) = tokio::sync::oneshot::channel();

    tokio::spawn(async move {
        let mut scanner = Scanner::new(track_repo.clone());
        scanner.set_library_options(library_base_path, copy_to_library, keep_library_organized);

        let res = match scanner.scan_single_file(&path_buf).await {
            Ok(Some(new_track)) => match track_repo.insert(&new_track) {
                Ok(track_id) => track_repo.get(track_id),
                Err(e) => Err(e),
            },
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        };
        let _ = result_tx.send(res);
    });

    match result_rx.await {
        Ok(res) => res,
        Err(_) => Err(crate::utils::error::AppError::Library(
            crate::utils::error::LibraryError::ImportError("Import task was cancelled".into()),
        )),
    }
}
