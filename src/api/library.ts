import { invoke } from '@tauri-apps/api/core';
import type {
  Track,
  TrackWithAnalysis,
  PagedResult,
  TrackFilter,
  Page,
  Playlist,
  CuePoint,
  AnalysisData,
} from '../types/track';

// ===== Track Commands =====

export async function listTracks(
  filter: TrackFilter,
  page: Page
): Promise<PagedResult<Track>> {
  return invoke('list_tracks', { filter, page });
}

export async function getTrack(id: number): Promise<Track | null> {
  return invoke('get_track', { id });
}

export async function getTrackWithAnalysis(id: number): Promise<TrackWithAnalysis | null> {
  return invoke('get_track_with_analysis', { id });
}

export async function importFolder(
  path: string,
  _onProgress?: (progress: unknown) => void
): Promise<unknown> {
  // Note: The backend emits "import-progress" events
  // We'd need to listen to those separately in the UI
  return invoke('import_folder', { path });
}

export async function createPlaylist(
  name: string,
  parentId: number | null
): Promise<number> {
  return invoke('create_playlist', { name, parent_id: parentId });
}

export async function addToPlaylist(
  playlistId: number,
  trackIds: number[]
): Promise<void> {
  return invoke('add_to_playlist', { playlist_id: playlistId, track_ids: trackIds });
}

export async function removeFromPlaylist(
  playlistId: number,
  trackIds: number[]
): Promise<void> {
  return invoke('remove_from_playlist', { playlist_id: playlistId, track_ids: trackIds });
}

export async function getPlaylistTracks(
  playlistId: number,
  page: Page
): Promise<PagedResult<Track>> {
  return invoke('get_playlist_tracks', { playlist_id: playlistId, page });
}

export async function listPlaylists(): Promise<Playlist[]> {
  return invoke('list_playlists');
}

export async function deletePlaylist(id: number): Promise<void> {
  return invoke('delete_playlist', { id });
}

export async function updateTrack(track: Track): Promise<void> {
  return invoke('update_track', { track });
}

export async function updateAnalysis(
  trackId: number,
  analysis: AnalysisData
): Promise<void> {
  return invoke('update_analysis', { track_id: trackId, analysis });
}

export async function updateCues(
  trackId: number,
  cues: CuePoint[]
): Promise<void> {
  return invoke('update_cues', { track_id: trackId, cues });
}

export async function getCues(trackId: number): Promise<CuePoint[]> {
  return invoke('get_cues', { track_id: trackId });
}

export async function deleteTrack(id: number): Promise<void> {
  return invoke('delete_track', { id });
}

/**
 * Remove a track from the collection.
 * Always removes the library record; when `alsoDeleteFile` is true, also
 * deletes the audio file from disk.
 */
export async function removeTrackFromCollection(
  id: number,
  alsoDeleteFile: boolean
): Promise<void> {
  return invoke('remove_track_from_collection', {
    id,
    alsoDeleteFile,
  });
}

export async function searchTracks(
  query: string,
  page: Page
): Promise<PagedResult<Track>> {
  return invoke('search_tracks', { query, page });
}

/** Open a native folder picker; returns the chosen path or null if cancelled. */
export function pickImportFolder(): Promise<string | null> {
  return invoke('pick_import_folder');
}

/** Open a native file picker for single track; returns the chosen path or null if cancelled. */
export function pickImportTrack(): Promise<string | null> {
  return invoke('pick_import_track');
}

/** Import a single track file */
export async function importTrack(path: string): Promise<void> {
  return invoke('import_track', { path });
}

/** Import Rekordbox XML file */
export async function importRekordboxXml(path: string): Promise<void> {
  return invoke('import_rekordbox_xml', { path });
}