-- Migration 4: Export jobs table (already created in 001, this ensures it exists)
-- This migration is a no-op but ensures the export_jobs table exists
-- if someone skips migration 001 somehow
CREATE TABLE IF NOT EXISTS export_jobs (
    id INTEGER PRIMARY KEY,
    job_type TEXT NOT NULL,
    target_path TEXT NOT NULL,
    source_type TEXT NOT NULL,
    source_id TEXT,
    status TEXT NOT NULL,
    progress REAL DEFAULT 0.0,
    error_message TEXT,
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    completed_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_export_jobs_status ON export_jobs(status);
CREATE INDEX IF NOT EXISTS idx_export_jobs_created ON export_jobs(created_at);