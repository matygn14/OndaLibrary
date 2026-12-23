use crate::utils::error::{AppError, AppResult};
use rusqlite::{Connection, OpenFlags};
use rusqlite_migration::{M, Migrations};
use std::path::Path;

/// Run database migrations
pub fn run_migrations(conn: &mut Connection) -> AppResult<()> {
    let migrations = Migrations::new(vec![
        // Migration 1: Core tables
        M::up(include_str!("migrations/001_core.sql")),
        // Migration 2: Indexes
        M::up(include_str!("migrations/002_indexes.sql")),
        // Migration 3: FTS5 for search
        M::up(include_str!("migrations/003_fts.sql")),
        // Migration 4: Export jobs table
        M::up(include_str!("migrations/004_export_jobs.sql")),
        // Migration 5: Extended track metadata columns
        M::up(include_str!("migrations/005_track_metadata.sql")),
        // Migration 6: Additional track categories (tags + app state)
        M::up(include_str!("migrations/006_track_extra.sql")),
        // Migration 7: Add waveform column to analysis table
        M::up(include_str!("migrations/007_waveform.sql")),
        // Migration 8: Add band energy column to analysis table
        M::up(include_str!("migrations/008_band_energy.sql")),
        // Migration 9: Store Camelot wheel code and key mode alongside analysis key
        M::up(include_str!("migrations/009_analysis_key_mode.sql")),
        // Migration 10: Beat grids table (anchor-based, Rekordbox-compatible)
        M::up(include_str!("migrations/0010_grids.sql")),
    ]);

    migrations
        .to_latest(conn)
        .map_err(|e| AppError::Database(e.to_string()))?;

    Ok(())
}

/// Open database connection with proper pragmas
pub fn open_connection(path: &Path) -> AppResult<Connection> {
    let mut conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI,
    )?;

    // Set pragmas
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "busy_timeout", 5000i64)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    conn.pragma_update(None, "cache_size", -32768i64)?;

    // Run migrations
    run_migrations(&mut conn)?;

    Ok(conn)
}

/// Create a connection pool (simple Arc<Mutex<Connection>> for now)
/// In the future, can use r2d2 or deadpool for proper pooling
pub fn create_pool(path: &Path, size: usize) -> AppResult<Vec<Connection>> {
    let mut pool = Vec::with_capacity(size);
    for _ in 0..size {
        let conn = open_connection(path)?;
        pool.push(conn);
    }
    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_migrations() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = open_connection(&db_path).unwrap();

        // Check tables exist
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();

        assert!(tables.contains(&"tracks".to_string()));
        assert!(tables.contains(&"playlists".to_string()));
        assert!(tables.contains(&"playlist_tracks".to_string()));
        assert!(tables.contains(&"cue_points".to_string()));
        assert!(tables.contains(&"analysis".to_string()));
        assert!(tables.contains(&"export_jobs".to_string()));
        assert!(tables.contains(&"grids".to_string()));
    }
}
