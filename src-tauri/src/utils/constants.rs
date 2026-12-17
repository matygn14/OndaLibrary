/// Application-wide constants
pub const MAX_DECKS: usize = 1; // Preview only (no mixing)
pub const DEFAULT_SAMPLE_RATE: u32 = 48000;
pub const DEFAULT_BUFFER_SIZE: u32 = 512;
pub const RING_BUFFER_CAPACITY: usize = 8192; // frames per channel (not used in preview-only)

/// Default library XML export path: Documents/OndaLibrary/OndaLibrary.xml
pub fn default_library_xml_path() -> Option<String> {
    use directories::UserDirs;
    UserDirs::new()
        .and_then(|dirs| {
            dirs.document_dir()
                .map(|d| d.join("OndaLibrary").join("OndaLibrary.xml"))
        })
        .map(|p| p.to_string_lossy().to_string())
}
