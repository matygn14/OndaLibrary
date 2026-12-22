export interface Track {
  id: number;
  path: string;
  hash: string;
  title: string | null;
  artist: string | null;
  album: string | null;
  genre: string | null;
  bpm: number | null;
  key: string | null;
  duration_ms: number;
  sample_rate: number | null;
  channels: number | null;
  bitrate: number | null;
  date_added: string;
  date_modified: string;
  // Extended metadata read from file tags at import (null if absent)
  comment: string | null;
  composer: string | null;
  year: number | null;
  label: string | null;
  track_number: number | null;
  disc_number: number | null;
  album_artist: string | null;
  remixer: string | null;
  original_artist: string | null;
  release_date: string | null;
  file_size: number | null;
  created_date: number | null;
  // Additional categories: tag-sourced (populated at import) or app-state
  // (populated as features land)
  rating: number | null;
  artwork: string | null;
  mix_dj: string | null;
  bit_depth: number | null;
  message: string | null;
  color: string | null;
  my_label: string | null;
  attribute: string | null;
  preview: string | null;
  publish_track_info: string | null;
  dj_play: string | null;
}

export interface BeatGridBeat {
  beat_number: number; // 1-4 for 4/4 time
  tempo: number; // centi-BPM (BPM * 100)
  time: number; // seconds
}

export interface BeatGrid {
  beats: number[]; // beat positions in seconds
  downbeats: number[]; // downbeat positions in seconds
  bpm: number;
  time_signature: [number, number];
  first_beat_offset: number;
  beat_details: BeatGridBeat[];
}

export interface WaveformData {
  buckets: number;
  sample_rate: number;
  duration_secs: number;
  data: number[]; // interleaved min/max: [min0, max0, min1, max1, ...]
}

/**
 * Per-bucket normalized band energies (Rekordbox-style colored waveforms).
 * `data` is interleaved low/mid/high: [low0, mid0, high0, low1, mid1, high1, ...]
 * Each value is 0.0..=1.0 relative to the loudest bucket across all three
 * bands (single global scale), so relative band intensities are preserved.
 */
export interface BandEnergies {
  buckets: number;
  sample_rate: number;
  duration_secs: number;
  data: number[]; // interleaved low/mid/high
}

export interface AnalysisData {
  track_id: number;
  bpm: number;
  bpm_confidence: number;
  key: string;
  /** Whether the detected key is a minor mode (false = major) */
  is_minor?: boolean;
  /** Camelot wheel code (e.g. "6A" for Gm, "9B" for G major) */
  camelot?: string;
  key_confidence: number;
  beatgrid_json: string;
  waveform_json: string;
  band_energy_json: string;
  loudness_lufs: number;
  loudness_true_peak: number;
  analyzed_at: string;
}

export interface TrackWithAnalysis {
  track: Track;
  analysis: AnalysisData | null;
}

export interface CuePoint {
  id: number;
  track_id: number;
  cue_type: 'hot' | 'memory' | 'load' | 'fade_in' | 'fade_out';
  position_beats: number;
  position_ms: number;
  color: string | null;
  label: string | null;
  hotkey: number | null;
}

export interface Playlist {
  id: number;
  name: string;
  parent_id: number | null;
  order_index: number;
  children: Playlist[];
}

export interface TrackFilter {
  query?: string;
  artist?: string;
  album?: string;
  genre?: string;
  bpm_min?: number;
  bpm_max?: number;
  key?: string;
  playlist_id?: number;
  has_analysis?: boolean;
  date_from?: string;
  date_to?: string;
}

export interface Page {
  offset: number;
  limit: number;
}

export interface PagedResult<T> {
  items: T[];
  total: number;
  offset: number;
  limit: number;
}