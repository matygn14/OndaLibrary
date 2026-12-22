//! Library module: track management, playlists, scanning, persistence

pub mod db;
pub mod library_xml;
pub mod migrations;
pub mod rekordbox_import;
pub mod repository;
pub mod scanner;
pub mod types;

use crate::library::db::{open_connection, run_migrations};
use crate::library::repository::{
    ExportJobRepository, GridRepository, PlaylistRepository, TrackRepository,
};
use crate::library::scanner::Scanner;
use crate::library::types::{
    AnalysisData, CuePoint, ExportJob, ImportProgress, ImportResult, Page, PagedResult, Playlist,
    Track, TrackFilter, TrackWithAnalysis,
};
use crate::utils::error::{AppError, AppResult, LibraryError};
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::Manager;

/// Main library struct managing all library operations
#[derive(Clone)]
#[allow(dead_code)]
pub struct Library {
    conn: Arc<Mutex<Connection>>,
    track_repo: Arc<TrackRepository>,
    playlist_repo: Arc<PlaylistRepository>,
    export_job_repo: Arc<ExportJobRepository>,
    grid_repo: Arc<GridRepository>,
    scanner: Arc<Mutex<Scanner>>,
}

impl Library {
    /// Initialize library with database at given path
    pub fn new(db_path: PathBuf) -> AppResult<Self> {
        let mut conn = open_connection(&db_path)?;
        run_migrations(&mut conn)?;

        let conn = Arc::new(Mutex::new(conn));
        let track_repo = Arc::new(TrackRepository::new(conn.clone()));
        let playlist_repo = Arc::new(PlaylistRepository::new(conn.clone()));
        let export_job_repo = Arc::new(ExportJobRepository::new(conn.clone()));
        let grid_repo = Arc::new(GridRepository::new(conn.clone()));
        let scanner = Arc::new(Mutex::new(Scanner::new(track_repo.clone())));

        Ok(Self {
            conn,
            track_repo,
            playlist_repo,
            export_job_repo,
            grid_repo,
            scanner,
        })
    }

    /// Get track repository
    pub fn tracks(&self) -> Arc<TrackRepository> {
        self.track_repo.clone()
    }

    /// Get playlist repository
    pub fn playlists(&self) -> Arc<PlaylistRepository> {
        self.playlist_repo.clone()
    }

    /// Get export job repository
    pub fn export_jobs(&self) -> Arc<ExportJobRepository> {
        self.export_job_repo.clone()
    }

    /// Get grid repository
    pub fn grids(&self) -> Arc<GridRepository> {
        self.grid_repo.clone()
    }

    /// Get scanner
    pub fn scanner(&self) -> Arc<Mutex<Scanner>> {
        self.scanner.clone()
    }

    /// List tracks with filtering and pagination
    pub fn list_tracks(&self, filter: TrackFilter, page: Page) -> AppResult<PagedResult<Track>> {
        self.track_repo.list(filter, page)
    }

    /// Get single track by ID
    pub fn get_track(&self, id: i64) -> AppResult<Option<Track>> {
        self.track_repo.get(id)
    }

    /// Get track with analysis data
    pub fn get_track_with_analysis(&self, id: i64) -> AppResult<Option<TrackWithAnalysis>> {
        self.track_repo.get_with_analysis(id)
    }

    /// Import folder (scan and add tracks)
    #[allow(clippy::await_holding_lock)]
    pub async fn import_folder(
        &self,
        path: PathBuf,
        progress_tx: tokio::sync::mpsc::UnboundedSender<ImportProgress>,
    ) -> AppResult<ImportResult> {
        self.scanner
            .lock()
            .unwrap()
            .scan_folder(&path, progress_tx)
            .await
    }

    /// Start watching a folder for changes
    pub fn start_watch(&self, path: PathBuf) -> AppResult<()> {
        self.scanner.lock().unwrap().start_watch(&path)
    }

    /// Stop watching folders
    pub fn stop_watch(&self) {
        self.scanner.lock().unwrap().stop_watch()
    }

    /// Create a new playlist
    pub fn create_playlist(&self, name: &str, parent_id: Option<i64>) -> AppResult<i64> {
        self.playlist_repo.create(name, parent_id)
    }

    /// Add tracks to playlist
    pub fn add_to_playlist(&self, playlist_id: i64, track_ids: &[i64]) -> AppResult<()> {
        self.playlist_repo.add_tracks(playlist_id, track_ids)
    }

    /// Remove tracks from playlist
    pub fn remove_from_playlist(&self, playlist_id: i64, track_ids: &[i64]) -> AppResult<()> {
        self.playlist_repo.remove_tracks(playlist_id, track_ids)
    }

    /// Get playlist tracks
    pub fn get_playlist_tracks(
        &self,
        playlist_id: i64,
        page: Page,
    ) -> AppResult<PagedResult<Track>> {
        self.playlist_repo.get_tracks(playlist_id, page)
    }

    /// List all playlists
    pub fn list_playlists(&self) -> AppResult<Vec<Playlist>> {
        self.playlist_repo.list()
    }

    /// Delete a playlist
    pub fn delete_playlist(&self, id: i64) -> AppResult<()> {
        self.playlist_repo.delete(id)
    }

    /// Update track metadata
    pub fn update_track(&self, track: &Track) -> AppResult<()> {
        self.track_repo.update(track)
    }

    /// Update track analysis data
    pub fn update_analysis(&self, track_id: i64, analysis: &AnalysisData) -> AppResult<()> {
        self.track_repo.update_analysis(track_id, analysis)
    }

    /// Update cue points for a track
    pub fn update_cues(&self, track_id: i64, cues: &[CuePoint]) -> AppResult<()> {
        self.track_repo.update_cues(track_id, cues)
    }

    /// Get cue points for a track
    pub fn get_cues(&self, track_id: i64) -> AppResult<Vec<CuePoint>> {
        self.track_repo.get_cues(track_id)
    }

    /// Delete a track from library
    pub fn delete_track(&self, id: i64) -> AppResult<()> {
        self.track_repo.delete(id)
    }

    /// Delete a track's audio file from disk.
    ///
    /// Looks the track up to resolve its path; if the track no longer exists
    /// or the file is already gone, this is a no-op (the UI only asks for the
    /// file removal right before the DB row is deleted, but either can fail).
    pub fn delete_track_file(&self, id: i64) -> AppResult<()> {
        let Some(track) = self.get_track(id)? else {
            return Ok(());
        };
        let path = std::path::Path::new(&track.path);
        match std::fs::remove_file(path) {
            Ok(()) => {
                Self::remove_empty_ancestors(path.parent());
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(AppError::Library(LibraryError::InvalidPath(format!(
                "{}: {}",
                track.path, e
            )))),
        }
    }

    /// Best-effort cleanup: after a file was deleted, remove its ancestor
    /// directories while they are empty, stopping at the first non-empty
    /// directory or the filesystem root. Failures are ignored — a leftover
    /// empty folder is harmless.
    fn remove_empty_ancestors(mut dir: Option<&std::path::Path>) {
        while let Some(current) = dir {
            match std::fs::remove_dir(current) {
                Ok(()) => dir = current.parent(),
                Err(_) => break,
            }
        }
    }

    /// Remove a track from the library (DB row + optional file on disk)
    pub fn remove_track(&self, id: i64, also_delete_file: bool) -> AppResult<()> {
        if also_delete_file {
            self.delete_track_file(id)?;
        }
        self.delete_track(id)
    }

    /// Search tracks using FTS5
    pub fn search_tracks(&self, query: &str, page: Page) -> AppResult<PagedResult<Track>> {
        self.track_repo.search_fts(query, page)
    }

    /// Export library to iTunes-style XML (plist format)
    pub fn export_library_xml(&self, path: &std::path::Path) -> AppResult<()> {
        crate::library::library_xml::write_library_xml(path, &self.track_repo, &self.playlist_repo)
    }

    /// Import Rekordbox XML file
    pub fn import_rekordbox_xml(
        &self,
        xml_path: &str,
    ) -> AppResult<crate::library::types::RekordboxImportResult> {
        crate::library::rekordbox_import::import_rekordbox_xml(
            xml_path,
            self.track_repo.clone(),
            self.playlist_repo.clone(),
            self.conn.clone(),
        )
    }

    /// Create export job
    pub fn create_export_job(&self, job: &ExportJob) -> AppResult<i64> {
        self.export_job_repo.create(job)
    }

    /// Update export job
    pub fn update_export_job(&self, job: &ExportJob) -> AppResult<()> {
        self.export_job_repo.update(job)
    }

    /// Get export job
    pub fn get_export_job(&self, id: i64) -> AppResult<Option<ExportJob>> {
        self.export_job_repo.get(id)
    }

    /// List export jobs
    pub fn list_export_jobs(
        &self,
        status: Option<crate::library::types::ExportStatus>,
    ) -> AppResult<Vec<ExportJob>> {
        self.export_job_repo.list(status)
    }
}

/// Tauri state management - uses masterdb_path from config, falls back to default
pub fn init_library(app: &tauri::App) -> AppResult<()> {
    let app_handle = app.handle();

    // Get the config to find the masterdb path
    let config = app_handle.state::<std::sync::Mutex<crate::utils::config::AppConfig>>();
    let masterdb_path = config.lock().unwrap().library.masterdb_path.clone();

    // Resolve the masterdb path (handles fallback to default)
    let masterdb_path = if let Some(path) = masterdb_path {
        if !path.is_empty() {
            let path_buf = std::path::PathBuf::from(path);
            if let Some(parent) = path_buf.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| LibraryError::ConfigError(e.to_string()))?;
            }
            path_buf
        } else {
            crate::utils::config::AppConfig::database_path()?
        }
    } else {
        crate::utils::config::AppConfig::database_path()?
    };

    let library = Library::new(masterdb_path)?;

    app.manage(library);
    Ok(())
}
