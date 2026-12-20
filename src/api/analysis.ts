import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { AnalysisJob, AnalysisProgress } from '../types/analysis';

// ===== Analysis Commands =====

export async function analyzeTrack(
  track_id: number,
  path: string
): Promise<number> {
  return invoke<number>('analyze_track', { track_id, path });
}

export async function analyzeBatch(
  track_ids: number[],
  force_reanalyze: boolean
): Promise<number[]> {
  return invoke<number[]>('analyze_batch', {
    track_ids,
    force_reanalyze,
  });
}

export async function getAnalysisStatus(
  track_id: number
): Promise<AnalysisJob | null> {
  return invoke<AnalysisJob | null>('get_status', { track_id });
}

export async function cancelAnalysis(track_id: number): Promise<void> {
  return invoke('cancel', { track_id });
}

/**
 * Subscribe to analysis progress events emitted by the backend.
 * Returns an unlisten function to stop receiving updates.
 */
export function onAnalysisProgress(
  onProgress: (progress: AnalysisProgress) => void
): Promise<UnlistenFn> {
  return listen<AnalysisProgress>('analysis-progress', (event) => {
    onProgress(event.payload);
  });
}
