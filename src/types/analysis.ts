// Mirrors src-tauri/src/analysis/types.rs

export type AnalysisStatus =
  | 'pending'
  | 'running'
  | 'completed'
  | 'failed'
  | 'cancelled';

export type AnalysisStage =
  | 'decoding'
  | 'computing_onsets'
  | 'estimating_tempo'
  | 'detecting_key'
  | 'measuring_loudness'
  | 'generating_waveform'
  | 'generating_beatgrid'
  | 'saving'
  | 'complete';

export interface AnalysisJob {
  id: number;
  track_id: number;
  track_path: string;
  status: AnalysisStatus;
  progress: number;
  error: string | null;
  created_at: string;
  started_at: string | null;
  completed_at: string | null;
}

export interface AnalysisProgress {
  job_id: number;
  track_id: number;
  stage: AnalysisStage;
  progress: number;
  message: string;
}
