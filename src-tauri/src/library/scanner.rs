use crate::audio::utils::verify_audio_file;
use crate::library::repository::TrackRepository;
use crate::library::types::{ImportProgress, ImportResult, NewTrack};
use crate::utils::error::{AppResult, LibraryError};
use base64::Engine;
use lofty::{Accessor, ItemKey, PictureType};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

/// Supported audio extensions
const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "ogg", "m4a", "aac", "wav", "opus"];

/// Subfolder name inside OndaLibrary where copied files are stored
const MUSIC_LIBRARY_SUBDIR: &str = "Music Library";

/// Library folder scanner with file watching
pub struct Scanner {
    repo: Arc<TrackRepository>,
    watcher: Option<RecommendedWatcher>,
    watch_tx: Option<mpsc::UnboundedSender<Event>>,
    /// Base path for the OndaLibrary folder (where Music Library subfolder lives)
    library_base_path: Option<PathBuf>,
    /// Whether to copy imported files into the library folder
    copy_to_library: bool,
    /// Whether to keep the library folder organized (subfolders by artist/album)
    keep_library_organized: bool,
}

impl Scanner {
    pub fn new(repo: Arc<TrackRepository>) -> Self {
        Self {
            repo,
            watcher: None,
            watch_tx: None,
            library_base_path: None,
            copy_to_library: false,
            keep_library_organized: false,
        }
    }

    /// Configure library folder options (call before import)
    pub fn set_library_options(
        &mut self,
        library_base_path: Option<PathBuf>,
        copy_to_library: bool,
        keep_library_organized: bool,
    ) {
        self.library_base_path = library_base_path;
        self.copy_to_library = copy_to_library;
        self.keep_library_organized = keep_library_organized;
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

    /// Scan a single audio file and import it. Returns the inserted track,
    /// or None if it was skipped (duplicate or invalid).
    pub async fn scan_single_file(
        &self,
        path: &Path,
    ) -> AppResult<Option<crate::library::types::NewTrack>> {
        self.process_file(path).await
    }

    /// Process a single audio file: extract metadata, compute hash, check duplicates
    /// and optionally copy to library folder
    async fn process_file(&self, path: &Path) -> AppResult<Option<NewTrack>> {
        // Compute file hash for duplicate detection
        let hash = compute_file_hash(path)?;

        // Check if already in library
        if self.repo.get_by_hash(&hash)?.is_some() {
            return Ok(None); // Already exists, skip
        }

        // Verify it's a valid audio file by reading header only (no full decode)
        verify_audio_file(path)
            .map_err(|_e| LibraryError::InvalidAudioFile(path.display().to_string()))?;

        // Extract metadata from tags
        let meta = extract_metadata(path).await?;
        let title = meta.title.clone();
        let artist = meta.artist.clone();
        let album = meta.album.clone();
        let genre = meta.genre.clone();
        let track_number = meta.track_number.unwrap_or(0) as u32;

        // Bit depth not available from header-only probe; will be filled during full analysis if needed
        let bit_depth: Option<i32> = None;

        // Optionally copy file to library folder
        let dest_path = if self.copy_to_library && self.library_base_path.is_some() {
            let dest = self.compute_dest_path(
                path,
                artist.as_deref(),
                album.as_deref(),
                title.as_deref(),
                track_number,
            )?;
            // Copy file into the library folder (skip if source and dest are the same)
            if path != dest {
                std::fs::copy(path, &dest)?;
            }
            dest
        } else {
            path.to_path_buf()
        };

        Ok(Some(NewTrack {
            path: dest_path,
            hash,
            title,
            artist,
            album,
            genre,
            duration_ms: meta.duration_ms,
            sample_rate: meta.sample_rate,
            channels: meta.channels,
            bitrate: meta.bitrate,
            comment: meta.comment,
            composer: meta.composer,
            year: meta.year,
            label: meta.label,
            track_number: meta.track_number,
            disc_number: meta.disc_number,
            album_artist: meta.album_artist,
            remixer: meta.remixer,
            original_artist: meta.original_artist,
            release_date: meta.release_date,
            file_size: meta.file_size,
            created_date: meta.created_date,
            rating: meta.rating,
            artwork: meta.artwork,
            mix_dj: meta.mix_dj,
            bit_depth,
            message: None,
            color: None,
            my_label: None,
            attribute: None,
            preview: None,
            publish_track_info: None,
            dj_play: None,
        }))
    }

    /// Sanitize a string for use as a filename or folder name
    fn sanitize_filename(s: &str) -> String {
        // Replace filesystem-invalid characters with underscore
        s.chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
                c => c,
            })
            .collect()
    }

    /// Compute the destination path for a file in the library folder
    fn compute_dest_path(
        &self,
        source: &Path,
        artist: Option<&str>,
        album: Option<&str>,
        title: Option<&str>,
        track_number: u32,
    ) -> AppResult<PathBuf> {
        // Build the new filename: if the track has a number, prefix it as
        // "01 - Title"; otherwise use the title (or fall back to the original name)
        // Preserve the original file extension
        let ext = source
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{}", e))
            .unwrap_or_default();

        let original_name = source
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();

        let filename = match title {
            Some(title) => {
                let sanitized_title = Self::sanitize_filename(title);
                if track_number > 0 {
                    format!("{:02} - {}{}", track_number, sanitized_title, ext)
                } else {
                    format!("{}{}", sanitized_title, ext)
                }
            }
            None => original_name,
        };

        let base = self.library_base_path.as_deref().ok_or_else(|| {
            LibraryError::InvalidAudioFile("Ruta de biblioteca no configurada".to_string())
        })?;

        // Under organization mode the file goes inside
        // Music Library/<artist>/<album>/; otherwise it goes flat into Music Library/
        let organize = self.keep_library_organized && artist.is_some() && album.is_some();
        let mut dest = PathBuf::from(base).join(MUSIC_LIBRARY_SUBDIR);
        if organize {
            dest = dest.join(Self::sanitize_filename(artist.unwrap_or("")));
            dest = dest.join(Self::sanitize_filename(album.unwrap_or("")));
        }
        dest = dest.join(&filename);

        // Ensure parent directory exists
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(dest)
    }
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

    let hash = format!("{:016x}", hasher.digest());
    Ok(hash)
}

/// Extract metadata from audio file using lofty
async fn extract_metadata(path: &Path) -> AppResult<TaggedMetadata> {
    use lofty::read_from;
    use std::fs::File;

    let mut file = File::open(path).map_err(|e| {
        LibraryError::MetadataError(format!("Failed to open file for metadata: {}", e))
    })?;

    let tagged_file = read_from(&mut file, true).map_err(|e| {
        LibraryError::MetadataError(format!(
            "Failed to read metadata from '{}': {}",
            path.display(),
            e
        ))
    })?;

    let props = tagged_file.properties();
    let duration_ms = props.duration().as_millis() as u64;
    let sample_rate = props.sample_rate().unwrap_or(44100);
    let channels = props.channels().unwrap_or(2) as u16;
    let bitrate = props.audio_bitrate().unwrap_or(0);

    let tag = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag());

    let (title, artist, album, genre) = if let Some(t) = tag.as_ref() {
        (
            t.title().map(String::from),
            t.artist().map(String::from),
            t.album().map(String::from),
            t.genre().map(String::from),
        )
    } else {
        (None, None, None, None)
    };

    // Fallback: use filename as title if no tag
    let title = title.or_else(|| path.file_stem().and_then(|s| s.to_str()).map(String::from));

    // Extended string tags (present only if the file has them)
    let get_str = |key: &ItemKey| {
        tag.as_ref()
            .and_then(|t| t.get_string(key).map(String::from))
    };
    let comment = get_str(&ItemKey::Comment);
    let composer = get_str(&ItemKey::Composer);
    let label = get_str(&ItemKey::Label);
    let album_artist = get_str(&ItemKey::AlbumArtist);
    let remixer = get_str(&ItemKey::Remixer);
    let original_artist = get_str(&ItemKey::OriginalArtist);
    let release_date = get_str(&ItemKey::OriginalReleaseDate);
    let year = get_str(&ItemKey::Year).and_then(|s| s.trim().parse::<i32>().ok());

    // Numeric tags: values may look like "3/12" (track/disc), take the part before '/'
    let get_num = |key: &ItemKey| -> Option<i32> {
        get_str(key).and_then(|s| s.split('/').next()?.trim().parse::<i32>().ok())
    };
    let track_number = get_num(&ItemKey::TrackNumber);
    let disc_number = get_num(&ItemKey::DiscNumber);

    // Rating: Popularimeter (ID3 "POPM") or LawRating (Ogg "rate", 0-1000); normalize to 0-100
    let rating = get_num(&ItemKey::Popularimeter)
        .map(|r| (r * 20).min(100))
        .or_else(|| get_num(&ItemKey::LawRating).map(|r| (r / 10).min(100)));

    // Artwork: prefer the front cover picture, fall back to the first one;
    // stored as a base64 data-URI so the UI can render it directly
    let artwork = tag.as_ref().and_then(|t| {
        let pictures = t.pictures();
        let pic = pictures
            .iter()
            .find(|p| p.pic_type() == PictureType::CoverFront)
            .or_else(|| pictures.first());
        pic.map(|p| {
            let mime = p.mime_type().as_str();
            let mime = if mime.is_empty() { "image/jpeg" } else { mime };
            let encoded = base64::engine::general_purpose::STANDARD.encode(p.data());
            format!("data:{};base64,{}", mime, encoded)
        })
    });

    let mix_dj = get_str(&ItemKey::MixDj);

    // Filesystem metadata: size and creation date (epoch seconds)
    let file_meta = std::fs::metadata(path)?;
    let file_size = Some(file_meta.len() as i64);
    let created_date = file_meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);

    Ok(TaggedMetadata {
        title,
        artist,
        album,
        genre,
        duration_ms,
        sample_rate,
        channels,
        bitrate,
        comment,
        composer,
        year,
        label,
        track_number,
        disc_number,
        album_artist,
        remixer,
        original_artist,
        release_date,
        file_size,
        created_date,
        rating,
        artwork,
        mix_dj,
    })
}

/// All metadata extracted from an audio file (tags + audio properties + filesystem)
#[derive(Debug, Clone, Default)]
struct TaggedMetadata {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    genre: Option<String>,
    duration_ms: u64,
    sample_rate: u32,
    channels: u16,
    bitrate: u32,
    comment: Option<String>,
    composer: Option<String>,
    year: Option<i32>,
    label: Option<String>,
    track_number: Option<i32>,
    disc_number: Option<i32>,
    album_artist: Option<String>,
    remixer: Option<String>,
    original_artist: Option<String>,
    release_date: Option<String>,
    file_size: Option<i64>,
    created_date: Option<i64>,
    rating: Option<i32>,
    artwork: Option<String>,
    mix_dj: Option<String>,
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

    let meta = extract_metadata(path).await?;

    // Verify it's a valid audio file by reading header only (no full decode)
    verify_audio_file(path)
        .map_err(|_| LibraryError::InvalidAudioFile(path.display().to_string()))?;
    // Bit depth not available from header-only probe
    let bit_depth: Option<i32> = None;

    Ok(Some(NewTrack {
        path: path.to_path_buf(),
        hash,
        title: meta.title,
        artist: meta.artist,
        album: meta.album,
        genre: meta.genre,
        duration_ms: meta.duration_ms,
        sample_rate: meta.sample_rate,
        channels: meta.channels,
        bitrate: meta.bitrate,
        comment: meta.comment,
        composer: meta.composer,
        year: meta.year,
        label: meta.label,
        track_number: meta.track_number,
        disc_number: meta.disc_number,
        album_artist: meta.album_artist,
        remixer: meta.remixer,
        original_artist: meta.original_artist,
        release_date: meta.release_date,
        file_size: meta.file_size,
        created_date: meta.created_date,
        rating: meta.rating,
        artwork: meta.artwork,
        mix_dj: meta.mix_dj,
        bit_depth,
        message: None,
        color: None,
        my_label: None,
        attribute: None,
        preview: None,
        publish_track_info: None,
        dj_play: None,
    }))
}
