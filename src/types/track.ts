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

export interface AnalysisData {
  track_id: number;
  bpm: number;
  bpm_confidence: number;
  key: string;
  key_confidence: number;
  beatgrid_json: string;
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