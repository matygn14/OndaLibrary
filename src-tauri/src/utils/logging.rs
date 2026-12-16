use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

/// Initialize the tracing subscriber for logging
pub fn init_logging() {
    // Determine log level from env or default to info
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,ondalibrary=debug,tauri=warn"));

    tracing_subscriber::registry()
        .with(fmt::layer().with_target(true).with_thread_ids(true))
        .with(filter)
        .init();

    tracing::info!("Logging initialized");
}

/// Initialize logging with file output (for release builds)
#[cfg(not(debug_assertions))]
pub fn init_logging_with_file() -> Result<(), Box<dyn std::error::Error>> {
    use directories::ProjectDirs;
    use std::fs::File;

    let proj = ProjectDirs::from("com", "ondalibrary", "OndaLibrary").ok_or("No project dirs")?;
    let log_dir = proj.data_dir().join("logs");
    std::fs::create_dir_all(&log_dir)?;
    let log_file = File::create(log_dir.join("ondalibrary.log"))?;

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,ondalibrary=debug,tauri=warn"));

    tracing_subscriber::registry()
        .with(
            fmt::layer()
                .with_target(true)
                .with_thread_ids(true)
                .with_writer(std::sync::Mutex::new(log_file))
                .with_ansi(false),
        )
        .with(filter)
        .init();

    tracing::info!("Logging initialized with file output");
    Ok(())
}
