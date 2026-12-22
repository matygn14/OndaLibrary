-- Migration 9: store Camelot wheel code and mode alongside the analysis key
ALTER TABLE analysis ADD COLUMN camelot TEXT NOT NULL DEFAULT '';
ALTER TABLE analysis ADD COLUMN key_is_minor INTEGER NOT NULL DEFAULT 0;
