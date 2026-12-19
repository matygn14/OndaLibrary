-- Migration 2: Add waveform column to analysis table
ALTER TABLE analysis ADD COLUMN waveform_json TEXT NOT NULL DEFAULT '';