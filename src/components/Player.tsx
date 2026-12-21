import { useState, useRef, useEffect, useCallback } from "react";
import { invoke } from '@tauri-apps/api/core';
import { getTrackWithAnalysis } from '../api/library';
import type { TrackWithAnalysis, WaveformData } from '../types/track';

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
  /** Optional track data to load directly (from library double-click) */
  trackData?: TrackWithAnalysis;
  /** Debug window toggle */
  debugEnabled?: boolean;
}

export default function Player({ trackId, trackData, debugEnabled = false }: PlayerProps) {
  const [debugInfo, setDebugInfo] = useState<string>("Debug: Disabled");
  const [playing, setPlaying] = useState(false);
  const [positionMs, setPositionMs] = useState(0);
  const [cuePositionMs, setCuePositionMs] = useState<number | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [selectedMenu, setSelectedMenu] = useState<MenuOption>("grid");
  const [track, setTrack] = useState<TrackWithAnalysis | null>(null);
  const [artworkError, setArtworkError] = useState(false);
  const [beatGrid, setBeatGrid] = useState<BeatGrid | null>(null);
  const [waveform, setWaveform] = useState<WaveformData | null>(null);
  const [loading, setLoading] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const waveformCanvasRef = useRef<HTMLCanvasElement>(null);
  const waveformRef = useRef<HTMLDivElement>(null);

  // Load track data when trackId or trackData changes
  const loadTrack = useCallback(async (id?: number, trackData?: TrackWithAnalysis) => {
    setLoading(true);
    setDebugInfo("Loading track...");
    try {
      let data: TrackWithAnalysis | null;
      if (trackData) {
        data = trackData;
      } else if (id != null) {
        data = await getTrackWithAnalysis(id);
      } else {
        data = null;
      }
      if (data) {
        setTrack(data);
        setArtworkError(false);
        setDebugInfo(`Loaded track: ${data.track.title}`);
        // Defer JSON parsing of large analysis data (beatgrid, waveform)
        // to avoid blocking the main thread during track load.
        // The data will be parsed on first access via useEffect below.
        setBeatGrid(null);
        setWaveform(null);
      } else {
        setTrack(null);
        setBeatGrid(null);
        setWaveform(null);
      }
    } catch (e) {
      console.error('Failed to load track:', e);
      setTrack(null);
      setBeatGrid(null);
      setWaveform(null);
      setDebugInfo(`Error loading track: ${e}`);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (trackId) {
      loadTrack(trackId);
    } else if (trackData) {
      loadTrack(undefined, trackData);
    } else {
      setTrack(null);
      setBeatGrid(null);
    }
  }, [trackId, trackData, loadTrack]);

  // Parse analysis JSON lazily when beatgrid or waveform is first needed.
  // This prevents blocking the main track during loadTrack() call.
  useEffect(() => {
    if (!track?.analysis) return;
    if (beatGrid != null) return; // already parsed
    try {
      const parsed = JSON.parse(track.analysis.beatgrid_json);
      // Guard: ensure required array fields exist so the render can't crash.
      const bg: BeatGrid = {
        beats: parsed.beats ?? [],
        downbeats: parsed.downbeats ?? [],
        bpm: parsed.bpm ?? 0,
        time_signature: parsed.time_signature ?? [4, 4],
        first_beat_offset: parsed.first_beat_offset ?? 0,
        beat_details: parsed.beat_details ?? [],
      };
      setBeatGrid(bg);
      setDebugInfo(`Beat grid parsed: ${bg.bpm} BPM`);
    } catch {
      setBeatGrid(null);
      setDebugInfo("Failed to parse beat grid");
    }
  }, [track?.analysis?.beatgrid_json, beatGrid, track?.analysis]);

  useEffect(() => {
    if (!track?.analysis) return;
    if (waveform != null) return; // already parsed
    try {
      const parsed = JSON.parse(track.analysis.waveform_json);
      // Guard: ensure data array exists; if missing, treat as empty waveform
      const wf: WaveformData = { buckets: parsed.buckets, sample_rate: parsed.sample_rate, duration_secs: parsed.duration_secs, data: parsed.data ?? [] };
      setWaveform(wf);
      setDebugInfo(`Waveform parsed: ${wf.buckets} buckets`);
    } catch {
      setWaveform(null);
      setDebugInfo("Failed to parse waveform");
    }
  }, [track?.analysis?.waveform_json, waveform, track?.analysis]);

  // Play/pause with Tauri audio preview
  const handlePlayPause = async () => {
    if (!track || !track.track) return;

    setDebugInfo("Play/pause clicked");
    if (playing) {
      // Pause
      setDebugInfo("Pausing...");
      await invoke('preview_pause');
      setPlaying(false);
      setDebugInfo("Paused");
    } else {
      // Play
      if (track?.track?.path) {
        setDebugInfo("Starting playback...");
        try {
          await invoke('preview_play', {
            trackId: track.track.id,
            path: track.track.path,
            startMs: positionMs > 0 ? positionMs : undefined,
          });
          setPlaying(true);
          setDebugInfo("Playing");
        } catch (e) {
          console.error('Failed to start playback:', e);
          setDebugInfo(`Playback error: ${e}`);
          // If playback fails due to missing analysis, trigger analysis
          if (!track.analysis) {
            setLoading(true);
            try {
              const jobId = await invoke<number>('analyze_track', {
                trackId: track.track.id,
                path: track.track.path,
              });
              console.log(`Started analysis job ${jobId} for track ${track.track.id}`);
              setDebugInfo(`Analysis job started: ${jobId}`);
            } catch (err) {
              console.error('Failed to start analysis:', err);
              setDebugInfo(`Analysis error: ${err}`);
              setLoading(false);
            }
          }
        }
      }
    }
  };

  /** CUE: paused → marca el punto actual; playing → vuelve al punto marcado. */
  const handleCue = () => {
    if (playing) {
      if (cuePositionMs != null) {
        // Seek to cue position
        invoke('preview_seek', { positionMs: cuePositionMs });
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
          setDebugInfo(`Position updated: ${pos}ms`);
          // Check if track ended
          const durationMs = track?.track?.duration_ms ?? 0;
          if (durationMs > 0 && pos >= durationMs) {
            setPlaying(false);
            setPositionMs(0);
            invoke('preview_stop');
            setDebugInfo("Track finished playing");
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

  // Draw waveform on canvas
  useEffect(() => {
    const canvas = waveformCanvasRef.current;
    const wf = waveform;
    if (!canvas || !wf || wf.buckets === 0 || wf.data.length === 0) return;

    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    // Set canvas size (account for device pixel ratio)
    const dpr = window.devicePixelRatio || 1;
    const rect = canvas.getBoundingClientRect();
    canvas.width = rect.width * dpr;
    canvas.height = rect.height * dpr;
    ctx.scale(dpr, dpr);

    // Clear canvas
    ctx.clearRect(0, 0, rect.width, rect.height);

    const { data, buckets, duration_secs } = wf;
    if (buckets === 0 || data.length === 0) return;

    const width = rect.width;
    const height = rect.height;
    const centerY = height / 2;
    const maxAmplitude = height / 2 - 2; // leave 2px margin

    // Draw waveform bars. Use one bar per pixel column: with 2000+
    // buckets, one bar per bucket overflows the canvas and hides the
    // tail of the track. Each column covers the bucket range that falls
    // within it (min of mins, max of maxes).
    ctx.fillStyle = '#4a9eff'; // Waveform color
    ctx.strokeStyle = '#4a9eff';

    for (let x = 0; x < width; x++) {
      const from = Math.floor((x / width) * buckets);
      const to = Math.min(buckets, from + 1);
      if (from >= buckets) break;
      let colMin = 0;
      let colMax = 0;
      for (let i = from; i < to; i++) {
        const mn = data[i * 2];
        const mx = data[i * 2 + 1];
        if (mn !== undefined && mn < colMin) colMin = mn;
        if (mx !== undefined && mx > colMax) colMax = mx;
      }

      const yMin = centerY - colMax * maxAmplitude;
      const yMax = centerY - colMin * maxAmplitude;
      ctx.fillRect(x, yMin, 1, Math.max(1, yMax - yMin));
    }

    // Draw playhead overlay
    if (duration_secs > 0) {
      const playheadX = (positionMs / 1000 / duration_secs) * width;
      ctx.strokeStyle = '#ff4444';
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(playheadX, 0);
      ctx.lineTo(playheadX, height);
      ctx.stroke();
    }
  }, [waveform, positionMs]);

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

  const durationMs = track?.track?.duration_ms ?? 0;

  return (
    <section className="player">
      <div className="player-info">
        <div className="player-artwork" aria-hidden="true">
          {track?.track?.artwork && !artworkError ? (
            <img
              src={track.track.artwork}
              alt=""
              loading="lazy"
              onError={() => setArtworkError(true)}
            />
          ) : (
            <div className="player-artwork-placeholder">♪</div>
          )}
        </div>
        <div className="player-meta">
          <div className="player-title">{track?.track?.title ?? "—"}</div>
          <div className="player-artist">
            {track?.track?.artist ?? (loading ? "Cargando…" : "Sin pista cargada")}
          </div>
        </div>
      </div>

      <div className="player-waveform" ref={waveformRef}>
        <canvas
          ref={waveformCanvasRef}
          className="player-waveform-canvas"
          aria-label="Audio waveform"
        />
        {/* Visible hint when the track has no analysis yet: the waveform
            stays empty until an analysis job completes and the track is
            reloaded. */}
        {track && !track.analysis && (
          <div className="player-waveform-hint">
            {loading ? "Cargando…" : "Sin análisis — usa el menú «Analizar pista»"}
          </div>
        )}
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
            {/* Regular beat markers (downbeat positions are skipped) */}
            {beatGrid.beats.filter(
              (beatTime) =>
                !beatGrid.downbeats.some((db) => Math.abs(db - beatTime) < 0.01)
            ).map((beatTime, index) => (
              <div
                key={`beat-${index}`}
                className="beat-marker beat-marker-beat"
                style={{
                  left: `${getBeatPosition(beatTime, durationMs)}%`,
                }}
                title={`Beat ${index + 1} - ${fmt(beatTime * 1000)}`}
              />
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

        {/* Debug window */}
        {debugEnabled && (
          <div className="player-debug">
            <div>Debug Info:</div>
            <div>{debugInfo}</div>
            <div>Status: {playing ? "PLAYING" : "PAUSED"}</div>
            {track?.track && (
              <div>
                Track: {track.track.title} - {track.track.artist}
              </div>
            )}
          </div>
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