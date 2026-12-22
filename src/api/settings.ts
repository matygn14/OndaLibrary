import { invoke } from '@tauri-apps/api/core';
import type {
  AppConfig,
  AudioDevice,
} from '../types/settings';

// ===== Settings Commands =====

export async function getSettings(): Promise<AppConfig> {
  return invoke<AppConfig>('get_settings');
}

export async function setAudioDevice(
  deviceName: string
): Promise<void> {
  // Empty string restores the system default device.
  return invoke('set_audio_device', { deviceName });
}

export async function setSampleRate(
  sampleRate: number
): Promise<void> {
  return invoke('set_sample_rate', { sampleRate });
}

export async function setBufferSize(
  bufferSize: number
): Promise<void> {
  return invoke('set_buffer_size', { bufferSize });
}

export async function setMasterGain(
  masterGain: number
): Promise<void> {
  return invoke('set_master_gain', { masterGain });
}

export async function setUseAsio(enabled: boolean): Promise<void> {
  return invoke('set_use_asio', { enabled });
}

export async function setAnalysisThreads(
  threads: number
): Promise<void> {
  return invoke('set_analysis_threads', { threads });
}

export async function setAnalysisPriority(
  priority: string
): Promise<void> {
  return invoke('set_analysis_priority', { priority });
}

export async function setAutoAnalyze(enabled: boolean): Promise<void> {
  return invoke('set_auto_analyze', { enabled });
}

export async function setExportTarget(
  target: string
): Promise<void> {
  return invoke('set_export_target', { target });
}

export async function setExportCopyFiles(
  copyFiles: boolean
): Promise<void> {
  return invoke('set_export_copy_files', { copyFiles });
}

export async function setExportConvertFormat(
  convertFormat: string | null
): Promise<void> {
  // null clears the conversion; the Rust side accepts Option<String>.
  return invoke('set_export_convert_format', { convertFormat });
}

export async function addWatchFolder(
  folder: string
): Promise<void> {
  return invoke('add_watch_folder', { folder });
}

export async function removeWatchFolder(
  folder: string
): Promise<void> {
  return invoke('remove_watch_folder', { folder });
}

export async function setShowBeatMarkers(
  enabled: boolean
): Promise<void> {
  return invoke('set_show_beat_markers', { enabled });
}

export async function setWaveformZoom(zoom: number): Promise<void> {
  return invoke('set_waveform_zoom', { zoom });
}

export async function setWaveformColor(
  color: 'blue' | 'rgb' | '3band'
): Promise<void> {
  return invoke('set_waveform_color', { color });
}

export async function setNextDownbeatHotkey(
  hotkey: string
): Promise<void> {
  // "" clears the custom binding.
  return invoke('set_next_downbeat_hotkey', { hotkey });
}

// ===== Master Database =====

export async function setMasterdbPath(
  path: string
): Promise<void> {
  // Empty string clears the path.
  return invoke('set_masterdb_path', { path });
}

export async function exportLibraryXml(): Promise<string> {
  // Returns the path the iTunes Library.xml was written to.
  return invoke<string>('export_library_xml');
}

export async function pickMasterdbFolder(): Promise<string | null> {
  // Returns the selected folder path, or null if cancelled.
  return invoke<string | null>('pick_masterdb_folder');
}

export async function setCopyToLibrary(enabled: boolean): Promise<void> {
  return invoke('set_copy_to_library', { enabled });
}

export async function setKeepLibraryOrganized(enabled: boolean): Promise<void> {
  return invoke('set_keep_library_organized', { enabled });
}

export async function setLanguage(
  language: string
): Promise<void> {
  return invoke('set_language', { language });
}

export async function setTextSize(
  size: number
): Promise<void> {
  return invoke('set_text_size', { size });
}

export async function setLineHeight(
  height: number
): Promise<void> {
  return invoke('set_line_height', { height });
}

// ===== Audio Device Commands =====

export async function getAudioDevices(): Promise<AudioDevice[]> {
  return invoke<AudioDevice[]>('get_devices');
}

export async function setAudioOutputDevice(
  deviceName: string
): Promise<void> {
  // Applies the live change to the preview engine (in addition to persisting
  // the choice via setAudioDevice).
  return invoke('set_device', { deviceName });
}
