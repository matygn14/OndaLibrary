-- Migration 6: Additional track categories (tags + app state, populating as features land)
ALTER TABLE tracks ADD COLUMN rating INTEGER;
ALTER TABLE tracks ADD COLUMN artwork TEXT;
ALTER TABLE tracks ADD COLUMN mix_dj TEXT;
ALTER TABLE tracks ADD COLUMN bit_depth INTEGER;
ALTER TABLE tracks ADD COLUMN message TEXT;
ALTER TABLE tracks ADD COLUMN color TEXT;
ALTER TABLE tracks ADD COLUMN my_label TEXT;
ALTER TABLE tracks ADD COLUMN attribute TEXT;
ALTER TABLE tracks ADD COLUMN preview TEXT;
ALTER TABLE tracks ADD COLUMN publish_track_info TEXT;
ALTER TABLE tracks ADD COLUMN dj_play TEXT;
