use crate::audio::decoder::decode_file;
use crate::library::repository::TrackRepository;
use crate::library::types::{ImportProgress, ImportResult, NewTrack};
use crate::utils::error::{AppResult, LibraryError};
use lofty::{Accessor, read_from_path};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

/// Supported audio extensions
const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "ogg", "m4a", "aac", "wav", "opus"];

/// Library folder scanner with file watching
pub struct Scanner {
    repo: Arc<TrackRepository>,
    watcher: Option<RecommendedWatcher>,
    watch_tx: Option<mpsc::UnboundedSender<Event>>,
}

impl Scanner {
    pub fn new(repo: Arc<TrackRepository>) -> Self {
        Self {
            repo,
            watcher: None,
            watch_tx: None,
        }
    }

    /// Scan a folder recursively for audio files and import them
    pub async fn scan_folder(
        &self,
        path: &Path,
        progress_tx: mpsc::UnboundedSender<ImportProgress>,
    ) -> AppResult<ImportResult> {
        let mut result = ImportResult::default();
        let files = collect_audio_files(path)?;

        let total = files.len() as u64;
        let _ = progress_tx.send(ImportProgress {
            total,
            processed: 0,
            current_file: None,
        });

        for (i, file_path) in files.into_iter().enumerate() {
            let _ = progress_tx.send(ImportProgress {
                total,
                processed: i as u64,
                current_file: Some(file_path.display().to_string()),
            });

            match self.process_file(&file_path).await {
                Ok(Some(track)) => {
                    result.imported.push(track);
                    result.imported_count += 1;
                }
                Ok(None) => {
                    result.skipped_count += 1;
                }
                Err(e) => {
                    result
                        .failed
                        .push((file_path.display().to_string(), e.to_string()));
                    result.failed_count += 1;
                }
            }
        }

        let _ = progress_tx.send(ImportProgress {
            total,
            processed: total,
            current_file: None,
        });

        Ok(result)
    }

    /// Process a single audio file: extract metadata, compute hash, check duplicates
    async fn process_file(&self, path: &Path) -> AppResult<Option<NewTrack>> {
        // Compute file hash for duplicate detection
        let hash = compute_file_hash(path)?;

        // Check if already in library
        if self.repo.get_by_hash(&hash)?.is_some() {
            return Ok(None); // Already exists, skip
        }

        // Extract metadata from tags
        let (title, artist, album, genre, duration_ms, sample_rate, channels, bitrate) =
            extract_metadata(path).await?;

        // Verify it's a valid audio file by attempting to decode header
        let _ = decode_file(path, 44100)
            .map_err(|_| LibraryError::InvalidAudioFile(path.display().to_string()))?;

        Ok(Some(NewTrack {
            path: path.to_path_buf(),
            hash,
            title,
            artist,
            album,
            genre,
            duration_ms,
            sample_rate,
            channels,
            bitrate,
        }))
    }

    /// Start watching a folder for changes
    pub fn start_watch(&mut self, path: &Path) -> AppResult<()> {
        let (tx, mut rx) = mpsc::unbounded_channel();
        self.watch_tx = Some(tx.clone());

        let mut watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                if let Ok(event) = res {
                    let _ = tx.send(event);
                }
            },
            notify::Config::default().with_poll_interval(Duration::from_secs(2)),
        )?;

        watcher.watch(path, RecursiveMode::Recursive)?;
        self.watcher = Some(watcher);

        // Spawn event handler
        let repo = self.repo.clone();
        tokio::spawn(async move {
            while let Some(event) = rx.recv().await {
                handle_watch_event(&repo, event).await;
            }
        });

        Ok(())
    }

    /// Stop watching
    pub fn stop_watch(&mut self) {
        self.watcher = None;
        self.watch_tx = None;
    }
}

/// Collect all audio files in a directory recursively
fn collect_audio_files(root: &Path) -> AppResult<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if path.is_file()
            && let Some(ext) = path.extension().and_then(|e| e.to_str())
            && AUDIO_EXTENSIONS.contains(&ext.to_lowercase().as_str())
        {
            files.push(path.to_path_buf());
        }
    }
    Ok(files)
}

/// Compute XXH3 hash of a file
fn compute_file_hash(path: &Path) -> AppResult<String> {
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

/// Extract metadata from audio file using lofty
async fn extract_metadata(
    path: &Path,
) -> AppResult<(
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    u64,
    u32,
    u16,
    u32,
)> {
    let tagged_file =
        read_from_path(path, true).map_err(|e| LibraryError::MetadataError(e.to_string()))?;

    let props = tagged_file.properties();
    let duration_ms = props.duration().as_millis() as u64;
    let sample_rate = props.sample_rate().unwrap_or(44100);
    let channels = props.channels().unwrap_or(2) as u16;
    let bitrate = props.audio_bitrate().unwrap_or(0);

    let tag = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag());

    let (title, artist, album, genre) = if let Some(tag) = tag {
        (
            tag.title().map(String::from),
            tag.artist().map(String::from),
            tag.album().map(String::from),
            tag.genre().map(String::from),
        )
    } else {
        (None, None, None, None)
    };

    // Fallback: use filename as title if no tag
    let title = title.or_else(|| path.file_stem().and_then(|s| s.to_str()).map(String::from));

    Ok((
        title,
        artist,
        album,
        genre,
        duration_ms,
        sample_rate,
        channels,
        bitrate,
    ))
}

/// Handle filesystem watch events
async fn handle_watch_event(repo: &TrackRepository, event: Event) {
    match event.kind {
        EventKind::Create(_) | EventKind::Modify(_) => {
            for path in event.paths {
                if let Some(ext) = path.extension().and_then(|e| e.to_str())
                    && AUDIO_EXTENSIONS.contains(&ext.to_lowercase().as_str())
                {
                    // Small delay to let file finish writing
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    if let Ok(Some(track)) = process_single_file(repo, &path).await {
                        let _ = repo.insert(&track);
                    }
                }
            }
        }
        EventKind::Remove(_) => {
            for path in event.paths {
                // Find track by path and remove
                // Note: This is a simplified approach; in production you'd want a path index
                if let Ok(tracks) = repo.list(Default::default(), Default::default()) {
                    for track in tracks.items {
                        if track.path == path.to_string_lossy() {
                            let _ = repo.delete(track.id);
                            break;
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

/// Process a single file for watch events (without progress reporting)
async fn process_single_file(repo: &TrackRepository, path: &Path) -> AppResult<Option<NewTrack>> {
    let hash = compute_file_hash(path)?;

    if repo.get_by_hash(&hash)?.is_some() {
        return Ok(None);
    }

    let (title, artist, album, genre, duration_ms, sample_rate, channels, bitrate) =
        extract_metadata(path).await?;

    let _ = decode_file(path, 44100)
        .map_err(|_| LibraryError::InvalidAudioFile(path.display().to_string()))?;

    Ok(Some(NewTrack {
        path: path.to_path_buf(),
        hash,
        title,
        artist,
        album,
        genre,
        duration_ms,
        sample_rate,
        channels,
        bitrate,
    }))
}
