import { useState, useRef, useEffect, useCallback } from "react";
import { invoke } from '@tauri-apps/api/core';
import { getTrackWithAnalysis } from '../api/library';
import { getSettings } from '../api/settings';
import type { TrackWithAnalysis, WaveformData, BandEnergies } from '../types/track';

const fmt = (ms: number) => {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

type WaveformColor = "blue" | "rgb" | "3band";

/** Linearly interpolate two rgb triplets, returns an "rgb(r,g,b)" string. */
const lerpColor = (
  from: [number, number, number],
  to: [number, number, number],
  t: number
): string => {
  const k = t < 0 ? 0 : t > 1 ? 1 : t;
  const r = Math.round(from[0] + (to[0] - from[0]) * k);
  const g = Math.round(from[1] + (to[1] - from[1]) * k);
  const b = Math.round(from[2] + (to[2] - from[2]) * k);
  return `rgb(${r},${g},${b})`;
};

/** The three 3-Band envelope colors (low=blue, mid=amber, high=white). */
const BAND_COLORS = {
  low: "rgb(37,99,235)",
  mid: "rgb(245,158,11)",
  high: "rgb(255,255,255)",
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
  const [bandEnergies, setBandEnergies] = useState<BandEnergies | null>(null);
  const [waveformColor, setWaveformColor] = useState<WaveformColor>('blue');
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
        // Defer JSON parsing of large analysis data (beatgrid, waveform,
        // band energies) to avoid blocking the main thread during track load.
        // The data will be parsed on first access via useEffect below.
        setBeatGrid(null);
        setWaveform(null);
        setBandEnergies(null);
      } else {
        setTrack(null);
        setBeatGrid(null);
        setWaveform(null);
        setBandEnergies(null);
      }
    } catch (e) {
      console.error('Failed to load track:', e);
      setTrack(null);
      setBeatGrid(null);
      setWaveform(null);
      setBandEnergies(null);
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
      setWaveform(null);
      setBandEnergies(null);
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

  // Parse band energies (per-bucket low/mid/high) lazily, like the waveform.
  // Legacy tracks have band_energy_json = "" -> null -> solid fallback color.
  useEffect(() => {
    const json = track?.analysis?.band_energy_json;
    if (!json || json === "") return;
    if (bandEnergies != null) return; // already parsed
    try {
      const parsed = JSON.parse(json);
      const be: BandEnergies = {
        buckets: parsed.buckets ?? 0,
        sample_rate: parsed.sample_rate ?? 0,
        duration_secs: parsed.duration_secs ?? 0,
        data: parsed.data ?? [],
      };
      if (be.buckets > 0 && be.data.length > 0) setBandEnergies(be);
    } catch {
      setBandEnergies(null);
    }
  }, [track?.analysis?.band_energy_json, bandEnergies, track?.analysis]);

  // Load the selected waveform color mode from settings on mount and keep
  // it fresh when the Preferences dialog saves a new value.
  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      try {
        const cfg = await getSettings();
        if (!cancelled) setWaveformColor(cfg.ui.waveform_color);
      } catch (e) {
        console.error('Failed to load settings:', e);
      }
    };
    load();
    const onUpdated = () => load();
    window.addEventListener('onda:settings-updated', onUpdated);
    return () => {
      cancelled = true;
      window.removeEventListener('onda:settings-updated', onUpdated);
    };
  }, []);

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

    // Draw the waveform in the selected color mode. With 2000+ buckets,
    // one column per bucket overflows the canvas, so each pixel column
    // covers the bucket range that falls within it.
    const be = bandEnergies;
    const hasBands =
      be != null && be.buckets > 0 && be.data.length === be.buckets * 3;

    // Aggregate per-column min/max of the full envelope
    const colMins: number[] = new Array(width).fill(0);
    const colMaxs: number[] = new Array(width).fill(0);
    for (let x = 0; x < width; x++) {
      const from = Math.floor((x / width) * buckets);
      const to = Math.min(buckets, from + 1);
      let colMin = 0;
      let colMax = 0;
      for (let i = from; i < to; i++) {
        const mn = data[i * 2] ?? 0;
        const mx = data[i * 2 + 1] ?? 0;
        if (mn < colMin) colMin = mn;
        if (mx > colMax) colMax = mx;
      }
      colMins[x] = colMin;
      colMaxs[x] = colMax;
    }

    // Average band energy over the buckets a pixel column covers
    const bandFor = (x: number, band: number): number => {
      if (!hasBands || be == null) return 0;
      const from = Math.floor((x / width) * be.buckets);
      const to = Math.min(be.buckets, from + 1);
      if (from >= be.buckets) return 0;
      let sum = 0;
      for (let i = from; i < to; i++) {
        sum += be.data[i * 3 + band] ?? 0;
      }
      return sum / (to - from);
    };

    const colRect = (x: number): [number, number, number] => {
      const yMin = centerY - (colMaxs[x] ?? 0) * maxAmplitude;
      const yMax = centerY - (colMins[x] ?? 0) * maxAmplitude;
      return [x, yMin, Math.max(1, yMax - yMin)];
    };

    if (waveformColor === "blue" && hasBands) {
      // Blue (Rekordbox style): the envelope height carries loudness; the
      // colour goes from a celeste (light-blue) base toward white on
      // bright high-frequency transients (hi-hats, cymbals).
      //
      // We do NOT use a low↔high *ratio*: in most material the low band
      // (kick/bass floor) is a near-constant ~10× the high band, so that
      // ratio is pinned in a narrow range and the whole view collapses to
      // one flat colour. The high band, by contrast, is spiky (≈0 between
      // transients, peaks on them) — that spikiness is the contrast that
      // should light up the highlights. So we drive the colour from the
      // high-band level, contrast-stretched by percentile so a single
      // loud transient can't crush the rest.
      const bright = new Array<number>(width).fill(0);
      for (let x = 0; x < width; x++) bright[x] = bandFor(x, 2);
      const sorted = [...bright].sort((a, b) => a - b);
      const pLo = sorted[Math.floor((sorted.length - 1) * 0.02)] ?? 0;
      const pHi = sorted[Math.floor((sorted.length - 1) * 0.99)] ?? 0;
      const span = Math.max(pHi - pLo, 1e-6);
      for (let x = 0; x < width; x++) {
        const [cx, yMin, h] = colRect(x);
        let t = ((bright[x] ?? 0) - pLo) / span;
        t = t < 0 ? 0 : t > 1 ? 1 : t;
        t = Math.pow(t, 0.7); // open up the celeste base, keep the white peaks
        ctx.fillStyle = lerpColor([135, 206, 235], [245, 250, 255], t);
        ctx.fillRect(cx, yMin, 1, h);
      }
    } else if (waveformColor === "rgb" && hasBands) {
      // RGB: per-point color from the spectral mix — red=low (kick/bass),
      // green=mid (vocals/synths), blue=high (hi-hats/cymbals). Using the
      // relative share of each band (not its absolute level) so the mix
      // stays stable regardless of the passage's loudness.
      for (let x = 0; x < width; x++) {
        const [cx, yMin, h] = colRect(x);
        const lowE = bandFor(x, 0);
        const midE = bandFor(x, 1);
        const highE = bandFor(x, 2);
        const total = lowE + midE + highE;
        const share = (v: number) => (total > 0 ? (v / total) * 255 : 0);
        const r = Math.round(share(lowE));
        const g = Math.round(share(midE));
        const b = Math.round(share(highE));
        ctx.fillStyle = `rgb(${r},${g},${b})`;
        ctx.fillRect(cx, yMin, 1, h);
      }
    } else if (waveformColor === "3band" && hasBands) {
      // 3-Band: three flat, high-contrast envelopes stacked — blue=low,
      // amber=mid, white=high. Each spans a height proportional to its
      // normalized energy, mirrored around the center line.
      const bands: Array<[number, string]> = [
        [0, BAND_COLORS.low],
        [1, BAND_COLORS.mid],
        [2, BAND_COLORS.high],
      ];
      for (const [band, color] of bands) {
        ctx.fillStyle = color;
        for (let x = 0; x < width; x++) {
          const e = bandFor(x, band);
          if (e < 0.01) continue;
          const h = Math.max(1, e * maxAmplitude * 0.5);
          ctx.fillRect(x, centerY - h, 1, h * 2);
        }
      }
    } else {
      // Solid fallback: no band data (legacy track) or unhandled mode.
      ctx.fillStyle = "#4a9eff";
      for (let x = 0; x < width; x++) {
        const [cx, yMin, h] = colRect(x);
        ctx.fillRect(cx, yMin, 1, h);
      }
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
  }, [waveform, bandEnergies, waveformColor, positionMs]);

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