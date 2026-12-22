// Mirrors src-tauri/src/utils/config.rs (AppConfig) and src-tauri/src/audio/types.rs (AudioDevice)

export interface AudioSettings {
  sample_rate: number;
  buffer_size: number;
  device_name: string | null;
  use_asio: boolean;
  master_gain: number;
}

export interface LibrarySettings {
  watch_folders: string[];
  auto_analyze_on_import: boolean;
  masterdb_path: string | null;
  copy_to_library: boolean;
  keep_library_organized: boolean;
}

export interface AnalysisSettings {
  thread_count: number;
  priority: string; // "low" | "normal" | "high"
}

export interface ExportSettings {
  default_target: string; // "usb" | "rekordbox" | "serato" | "traktor" | "engine"
  copy_files: boolean;
  convert_format: string | null; // "mp3" | "aac" | "flac" | "wav" | null
}

export interface UiSettings {
  show_beat_markers: boolean;
  waveform_zoom: number; // 1..16 px per beat
  waveform_color: 'blue' | 'rgb' | '3band';
  language: string; // e.g. "es", "en"
  text_size: number; // in pixels
  line_height: number; // multiplier (1, 1.5, 2)
}

export interface HotkeySettings {
  next_downbeat: string; // "" | "Alt+G" | "Ctrl+G" | "Shift+G" | "Ctrl+Shift+G"
}

export interface AppConfig {
  audio: AudioSettings;
  library: LibrarySettings;
  analysis: AnalysisSettings;
  export: ExportSettings;
  ui: UiSettings;
  hotkeys: HotkeySettings;
}

export interface AudioDevice {
  name: string;
  is_default: boolean;
  sample_rates: number[];
  max_channels: number;
}
