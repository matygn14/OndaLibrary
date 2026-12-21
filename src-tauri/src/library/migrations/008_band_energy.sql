-- Migration 8: Add band energy column to analysis table
ALTER TABLE analysis ADD COLUMN band_energy_json TEXT NOT NULL DEFAULT '';
