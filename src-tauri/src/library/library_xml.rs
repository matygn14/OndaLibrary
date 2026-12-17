use crate::library::repository::{PlaylistRepository, TrackRepository};
use crate::library::types::{Playlist, Track};
use crate::utils::error::{AppError, AppResult};
use chrono::Utc;
use std::fs;
use std::path::Path;
use url::Url;

/// Write the iTunes-style library XML (plist format) to the given path.
/// This format is compatible with apps that read iTunes/Music Library.xml files.
pub fn write_library_xml(
    path: &Path,
    track_repo: &TrackRepository,
    playlist_repo: &PlaylistRepository,
) -> AppResult<()> {
    let tracks = track_repo.list_all()?;
    let playlists = playlist_repo.list()?;

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n");
    xml.push_str("<plist version=\"1.0\">\n");
    xml.push_str("<dict>\n");

    // Application name
    xml.push_str("  <key>Application</key>\n");
    xml.push_str("  <string>OndaLibrary</string>\n");

    // Major/Minor version
    xml.push_str("  <key>Major Version</key>\n");
    xml.push_str("  <integer>1</integer>\n");
    xml.push_str("  <key>Minor Version</key>\n");
    xml.push_str("  <integer>0</integer>\n");

    // Library Version
    xml.push_str("  <key>Library Version</key>\n");
    xml.push_str("  <integer>1</integer>\n");

    // Date (seconds since Unix epoch)
    let now = Utc::now().timestamp();
    xml.push_str("  <key>Date</key>\n");
    xml.push_str(&format!("  <integer>{}</integer>\n", now));

    // Tracks dictionary
    xml.push_str("  <key>Tracks</key>\n");
    xml.push_str("  <dict>\n");

    for track in &tracks {
        xml.push_str(&track_to_plist_dict(track)?);
    }

    xml.push_str("  </dict>\n");

    // Playlists array
    xml.push_str("  <key>Playlists</key>\n");
    xml.push_str("  <array>\n");

    for playlist in &playlists {
        xml.push_str(&playlist_to_plist_dict(playlist, playlist_repo)?);
    }

    xml.push_str("  </array>\n");

    xml.push_str("</dict>\n");
    xml.push_str("</plist>\n");

    // Write to file (create parent dirs if needed)
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, xml)?;

    Ok(())
}

/// Convert a Track to its iTunes plist dict representation.
fn track_to_plist_dict(track: &Track) -> AppResult<String> {
    let mut dict = String::new();
    dict.push_str(&format!("    <key>{}</key>\n", track.id));
    dict.push_str("    <dict>\n");

    // Track ID (stable identifier)
    dict.push_str("      <key>Track ID</key>\n");
    dict.push_str(&format!("      <integer>{}</integer>\n", track.id));

    // Name (title or filename fallback)
    let name = track
        .title
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            Path::new(&track.path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Unknown Track")
        });
    dict.push_str("      <key>Name</key>\n");
    dict.push_str(&format!("      <string>{}</string>\n", escape_xml(name)));

    // Artist
    if let Some(artist) = &track.artist
        && !artist.is_empty()
    {
        dict.push_str("      <key>Artist</key>\n");
        dict.push_str(&format!("      <string>{}</string>\n", escape_xml(artist)));
    }

    // Album
    if let Some(album) = &track.album
        && !album.is_empty()
    {
        dict.push_str("      <key>Album</key>\n");
        dict.push_str(&format!("      <string>{}</string>\n", escape_xml(album)));
    }

    // Genre
    if let Some(genre) = &track.genre
        && !genre.is_empty()
    {
        dict.push_str("      <key>Genre</key>\n");
        dict.push_str(&format!("      <string>{}</string>\n", escape_xml(genre)));
    }

    // Kind (file extension, uppercase)
    let kind = Path::new(&track.path)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| "AUDIO".to_string());
    dict.push_str("      <key>Kind</key>\n");
    dict.push_str(&format!("      <string>{}</string>\n", kind));

    // Location (file:// URL)
    let file_url = path_to_file_url(&track.path)?;
    dict.push_str("      <key>Location</key>\n");
    dict.push_str(&format!("      <string>{}</string>\n", file_url));

    // Total Time (seconds, from duration_ms)
    let total_time = track.duration_ms / 1000;
    if total_time > 0 {
        dict.push_str("      <key>Total Time</key>\n");
        dict.push_str(&format!("      <integer>{}</integer>\n", total_time));
    }

    // Sample Rate
    if let Some(sr) = track.sample_rate
        && sr > 0
    {
        dict.push_str("      <key>Sample Rate</key>\n");
        dict.push_str(&format!("      <integer>{}</integer>\n", sr));
    }

    // BPM
    if let Some(bpm) = track.bpm
        && bpm > 0.0
    {
        dict.push_str("      <key>BPM</key>\n");
        dict.push_str(&format!("      <real>{:.2}</real>\n", bpm));
    }

    // Key (musical key)
    if let Some(key) = &track.key
        && !key.is_empty()
    {
        dict.push_str("      <key>Key</key>\n");
        dict.push_str(&format!("      <string>{}</string>\n", escape_xml(key)));
    }

    dict.push_str("    </dict>\n");
    Ok(dict)
}

/// Convert a Playlist to its iTunes plist dict representation.
fn playlist_to_plist_dict(
    playlist: &Playlist,
    playlist_repo: &PlaylistRepository,
) -> AppResult<String> {
    let mut dict = String::new();
    dict.push_str("    <dict>\n");

    // Playlist ID
    dict.push_str("      <key>Playlist ID</key>\n");
    dict.push_str(&format!("      <integer>{}</integer>\n", playlist.id));

    // Name
    dict.push_str("      <key>Name</key>\n");
    dict.push_str(&format!(
        "      <string>{}</string>\n",
        escape_xml(&playlist.name)
    ));

    // Get tracks for this playlist
    let tracks = playlist_repo.get_tracks(
        playlist.id,
        crate::library::types::Page {
            offset: 0,
            limit: 10000,
        },
    )?;

    // Track Count
    dict.push_str("      <key>Track Count</key>\n");
    dict.push_str(&format!("      <integer>{}</integer>\n", tracks.total));

    // Tracks array (array of dicts with Track ID)
    if tracks.total > 0 {
        dict.push_str("      <key>Tracks</key>\n");
        dict.push_str("      <array>\n");
        for (idx, track) in tracks.items.iter().enumerate() {
            dict.push_str("        <dict>\n");
            dict.push_str("          <key>Track ID</key>\n");
            dict.push_str(&format!("          <integer>{}</integer>\n", track.id));
            // iTunes also includes "Track Index" in some cases
            dict.push_str("          <key>Track Index</key>\n");
            dict.push_str(&format!("          <integer>{}</integer>\n", idx + 1));
            dict.push_str("        </dict>\n");
        }
        dict.push_str("      </array>\n");
    }

    // Playlist Persistent ID (use the playlist ID as a simple persistent ID)
    dict.push_str("      <key>Playlist Persistent ID</key>\n");
    dict.push_str(&format!("      <string>{:016X}</string>\n", playlist.id));

    // Master (root playlist) or regular
    if playlist.parent_id.is_none() {
        dict.push_str("      <key>Master</key>\n");
        dict.push_str("      <true/>\n");
    } else {
        dict.push_str("      <key>Master</key>\n");
        dict.push_str("      <false/>\n");
    }

    // Parent Persistent ID (if has parent)
    if let Some(parent_id) = playlist.parent_id {
        dict.push_str("      <key>Parent Persistent ID</key>\n");
        dict.push_str(&format!("      <string>{:016X}</string>\n", parent_id));
    }

    dict.push_str("    </dict>\n");
    Ok(dict)
}

/// Escape XML special characters
fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Convert a local file path to a file:// URL
fn path_to_file_url(path: &str) -> AppResult<String> {
    let path_buf = Path::new(path);
    let absolute = if path_buf.is_absolute() {
        path_buf.to_path_buf()
    } else {
        std::env::current_dir()?.join(path_buf)
    };
    let canonical = absolute.canonicalize().unwrap_or(absolute);
    let url = Url::from_file_path(canonical).map_err(|_| {
        AppError::Library(crate::utils::error::LibraryError::ConfigError(
            "Invalid path".into(),
        ))
    })?;
    Ok(url.to_string())
}
