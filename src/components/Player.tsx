import { useState, useRef, useEffect, useCallback } from "react";
import { invoke } from '@tauri-apps/api/core';
import { getTrackWithAnalysis } from '../api/library';
import type { TrackWithAnalysis } from '../types/track';

const fmt = (ms: number) => {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

type MenuOption = "grid" | "cue" | "transporte";

interface BeatGridBeat {
  beat_number: number;
  tempo: number; // centi-BPM
  time: number;
}

interface BeatGrid {
  beats: number[];
  downbeats: number[];
  bpm: number;
  time_signature: [number, number];
  first_beat_offset: number;
  beat_details: BeatGridBeat[];
}

interface PlayerProps {
  /** Track ID to load. If not provided, shows empty state. */
  trackId?: number;
}

export default function Player({ trackId }: PlayerProps) {
  const [playing, setPlaying] = useState(false);
  const [positionMs, setPositionMs] = useState(0);
  const [cuePositionMs, setCuePositionMs] = useState<number | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [selectedMenu, setSelectedMenu] = useState<MenuOption>("grid");
  const [track, setTrack] = useState<TrackWithAnalysis | null>(null);
  const [beatGrid, setBeatGrid] = useState<BeatGrid | null>(null);
  const [loading, setLoading] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const waveformRef = useRef<HTMLDivElement>(null);

  // Load track data when trackId changes
  const loadTrack = useCallback(async (id: number) => {
    setLoading(true);
    try {
      const data = await getTrackWithAnalysis(id);
      if (data) {
        setTrack(data);
        if (data.analysis) {
          try {
            const bg: BeatGrid = JSON.parse(data.analysis.beatgrid_json);
            setBeatGrid(bg);
          } catch {
            setBeatGrid(null);
          }
        }
      } else {
        setTrack(null);
        setBeatGrid(null);
      }
    } catch (e) {
      console.error('Failed to load track:', e);
      setTrack(null);
      setBeatGrid(null);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (trackId) {
      loadTrack(trackId);
    } else {
      setTrack(null);
      setBeatGrid(null);
    }
  }, [trackId, loadTrack]);

  // Play/pause with Tauri audio preview
  const handlePlayPause = async () => {
    if (!track) return;

    if (playing) {
      // Pause
      await invoke('preview_pause');
      setPlaying(false);
    } else {
      // Play
      if (track.track.path) {
        await invoke('preview_play', {
          track_id: track.track.id,
          path: track.track.path,
          start_ms: positionMs > 0 ? positionMs : undefined,
        });
        setPlaying(true);
      }
    }
  };

  /** CUE: paused → marca el punto actual; playing → vuelve al punto marcado. */
  const handleCue = () => {
    if (playing) {
      if (cuePositionMs != null) {
        // Seek to cue position
        invoke('preview_seek', { position_ms: cuePositionMs });
        setPositionMs(cuePositionMs);
      }
    } else {
      setCuePositionMs(positionMs);
    }
  };

  // Sync position from audio engine periodically
  useEffect(() => {
    if (!playing || !track) return;

    const interval = setInterval(async () => {
      try {
        const pos = await invoke<number | null>('preview_position');
        if (pos !== null) {
          setPositionMs(pos);
          // Check if track ended
          if (track.track.duration_ms > 0 && pos >= track.track.duration_ms) {
            setPlaying(false);
            setPositionMs(0);
            invoke('preview_stop');
          }
        }
      } catch {
        // Ignore errors
      }
    }, 100);

    return () => clearInterval(interval);
  }, [playing, track]);

  // Close menu when clicking outside
  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  // Calculate beat marker position as percentage
  const getBeatPosition = (beatTime: number, durationMs: number): number => {
    if (durationMs <= 0) return 0;
    return Math.max(0, Math.min(100, (beatTime * 1000) / durationMs * 100));
  };

  const menuLabels: Record<MenuOption, string> = {
    grid: "Grid",
    cue: "Cue",
    transporte: "Transporte",
  };

  const durationMs = track?.track.duration_ms ?? 0;

  return (
    <section className="player">
      <div className="player-info">
        <div className="player-artwork" aria-hidden="true">
          {track?.track.album && (
            // Album artwork placeholder - in real implementation would load from metadata
            <div className="player-artwork-placeholder">♪</div>
          )}
        </div>
        <div className="player-meta">
          <div className="player-title">{track?.track.title ?? "—"}</div>
          <div className="player-artist">
            {track?.track.artist ?? (loading ? "Cargando…" : "Sin pista cargada")}
          </div>
        </div>
      </div>

      <div className="player-waveform" ref={waveformRef}>
        {/* Beat grid markers (shown when Grid is selected) */}
        {selectedMenu === "grid" && beatGrid && (
          <>
            {/* Downbeat markers (measure starts) - thicker, accent color */}
            {beatGrid.downbeats.map((downbeatTime, index) => (
              <div
                key={`downbeat-${index}`}
                className="beat-marker beat-marker-downbeat"
                style={{
                  left: `${getBeatPosition(downbeatTime, durationMs)}%`,
                }}
                title={`Downbeat ${index + 1} - ${fmt(downbeatTime * 1000)}`}
              />
            ))}
            {/* Regular beat markers */}
            {beatGrid.beats.map((beatTime, index) => (
              // Don't render a marker at downbeat positions (they're already rendered above)
              !beatGrid.downbeats.some(db => Math.abs(db - beatTime) < 0.01) && (
                <div
                  key={`beat-${index}`}
                  className="beat-marker beat-marker-beat"
                  style={{
                    left: `${getBeatPosition(beatTime, durationMs)}%`,
                  }}
                  title={`Beat ${index + 1} - ${fmt(beatTime * 1000)}`}
                />
              )
            ))}
          </>
        )}

        {/* Progress fill */}
        <div className="player-progress">
          <div
            className="player-progress-fill"
            style={{ width: `${durationMs > 0 ? Math.min((positionMs / durationMs) * 100, 100) : 0}%` }}
          />
        </div>

        {/* Playhead position */}
        {durationMs > 0 && (
          <div
            className="player-playhead"
            style={{ left: `${Math.min((positionMs / durationMs) * 100, 100)}%` }}
          />
        )}
      </div>

      <div className="player-controls">
        {/* Left section: Transport controls */}
        <div className="player-controls-left">
          <span className="player-time">{fmt(positionMs)}</span>
          <button
            className="player-btn player-btn-play"
            onClick={handlePlayPause}
            aria-label={playing ? "Pausar" : "Reproducir"}
            disabled={!track}
          >
            {playing ? "⏸" : "▶"}
          </button>
          <button
            className={`player-btn player-btn-cue ${
              cuePositionMs != null ? "player-btn-cue-set" : ""
            }`}
            onClick={handleCue}
            aria-label={
              playing
                ? "Volver al cue"
                : cuePositionMs != null
                ? "Actualizar cue"
                : "Marcar cue"
            }
            title={
              cuePositionMs != null
                ? `Cue: ${fmt(cuePositionMs)}`
                : "Sin punto de cue"
            }
            disabled={!track}
          >
            CUE
          </button>
          <button className="player-btn" disabled>
            ⏹
          </button>
        </div>

        {/* Vertical divider */}
        <div className="player-divider" />

        {/* Right section: Menu dropdown */}
        <div className="player-controls-right" ref={menuRef}>
          <div className="player-menu">
            <button
              className="player-menu-trigger"
              onClick={() => setMenuOpen(!menuOpen)}
              aria-expanded={menuOpen}
              aria-haspopup="listbox"
              disabled={!track}
            >
              <span>{menuLabels[selectedMenu]}</span>
              <span className="player-menu-arrow">{menuOpen ? "▲" : "▼"}</span>
            </button>
            {menuOpen && (
              <ul className="player-menu-dropdown" role="listbox">
                {(["grid", "cue", "transporte"] as MenuOption[]).map((opt) => (
                  <li
                    key={opt}
                    role="option"
                    aria-selected={selectedMenu === opt}
                    className={`player-menu-item ${selectedMenu === opt ? "selected" : ""}`}
                    onClick={() => {
                      setSelectedMenu(opt);
                      setMenuOpen(false);
                    }}
                  >
                    {menuLabels[opt]}
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>

        {/* Time / BPM / Key (keep on far right) */}
        <span className="player-time">{durationMs > 0 ? fmt(durationMs) : fmt(0)}</span>
        <div className="player-bpm">
          <label>BPM</label>
          <input
            type="number"
            defaultValue={track?.analysis?.bpm ?? 128}
            min="40"
            max="220"
            disabled={!track}
          />
        </div>
        <div className="player-key">
          <label>Key</label>
          <input
            type="text"
            defaultValue={track?.analysis?.key ?? "8A"}
            size={4}
            disabled={!track}
          />
        </div>
      </div>
    </section>
  );
}