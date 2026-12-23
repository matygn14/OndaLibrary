import { useState, useRef, useEffect, useCallback } from "react";
import { invoke } from '@tauri-apps/api/core';
import { getTrackWithAnalysis } from '../api/library';
import { getSettings } from '../api/settings';
import type { TrackWithAnalysis, WaveformData, BandEnergies } from '../types/track';

const fmt = (ms: number) => {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

/** Elapsed time ticking forward, with one-decimal seconds: "03:12.4". */
const fmtTenths = (ms: number): string => {
  const total = Math.max(0, ms) / 1000;
  const m = Math.floor(total / 60);
  const sec = total - m * 60;
  const whole = Math.floor(sec);
  const tenth = Math.floor((sec - whole) * 10);
  return `${m}:${String(whole).padStart(2, "0")}.${tenth}`;
};

/** Remaining time as a negative countdown: "-05:20.0". Zero-padded floor. */
const fmtRemaining = (ms: number): string => {
  if (ms <= 0) return "0:00.0";
  return `-${fmtTenths(ms)}`;
};

/** BPM shown Rekordbox-style, always with two decimals: "138.00". */
const fmtBpm = (bpm: number | null | undefined): string =>
  bpm != null && Number.isFinite(bpm) ? bpm.toFixed(2) : "--";

/**
 * Key display in both notations. `key` may arrive as a plain note name
 * ("A", "C#") or already as a Camelot code ("8A"). We normalise to both:
 *  - `camelot`: Camelot-wheel code (e.g. "8A" = A minor).
 *  - `standard`: note + mode (e.g. "Am").
 * Mode is inferred from the input when it is present (a "m"/"A" letter or a
 * Camelot letter); otherwise the note alone is shown.
 */
const KEY_TO_STANDARD: Record<string, [string, boolean]> = {
  // major
  "1B": ["B", false], "2B": ["F#", false], "3B": ["C#", false], "4B": ["G#", false],
  "5B": ["D#", false], "6B": ["A#", false], "7B": ["F", false], "8B": ["C", false],
  "9B": ["G", false], "10B": ["D", false], "11B": ["A", false], "12B": ["E", false],
  // minor
  "1A": ["G#", true], "2A": ["D#", true], "3A": ["A#", true], "4A": ["F", true],
  "5A": ["C", true], "6A": ["G", true], "7A": ["D", true], "8A": ["A", true],
  "9A": ["E", true], "10A": ["B", true], "11A": ["F#", true], "12A": ["C#", true],
};

const STANDARD_TO_KEY: Record<string, [string, boolean]> = {
  "C": ["8B", false], "C#": ["3B", false], "D": ["10B", false], "D#": ["5B", false],
  "E": ["12B", false], "F": ["7B", false], "F#": ["2B", false], "G": ["9B", false],
  "G#": ["4B", false], "A": ["11B", false], "A#": ["6B", false], "B": ["1B", false],
  "Cm": ["5A", true], "C#m": ["12A", true], "Dm": ["7A", true], "D#m": ["2A", true],
  "Em": ["9A", true], "Fm": ["4A", true], "F#m": ["11A", true], "Gm": ["6A", true],
  "G#m": ["1A", true], "Am": ["8A", true], "A#m": ["3A", true], "Bm": ["10A", true],
};

/**
 * Normalise a key for display in both notations.
 *
 * @param key A plain note name ("A", "C#", "Gm") or a Camelot code ("8A").
 * @param preCamelot Authoritative Camelot code from the analysis pipeline
 *   (preferred — a bare note name can't tell major from minor, but a
 *   Camelot code can).
 * @param preIsMinor Authoritative minor/major flag from the analysis
 *   pipeline, used to disambiguate a bare note name when no Camelot code
 *   is present.
 */
function normalizeKey(
  key: string | null | undefined,
  preCamelot?: string,
  preIsMinor?: boolean
): { camelot: string; standard: string } {
  // Authoritative Camelot code from the analysis pipeline.
  if (preCamelot && preCamelot.trim()) {
    const camelot = preCamelot.trim().toUpperCase();
    const std = KEY_TO_STANDARD[camelot];
    if (std) {
      const [note, minor] = std;
      return { camelot, standard: minor ? `${note}m` : note };
    }
    return { camelot, standard: key?.trim() || camelot };
  }

  if (!key) return { camelot: "—", standard: "—" };
  const k = key.trim();
  // Already a Camelot code (e.g. "8A").
  const code = /^(\d+)([AB])$/i.exec(k);
  if (code) {
    const cnum = code[1];
    const letter = code[2]!.toUpperCase();
    const camelot = `${cnum}${letter}`;
    const std = KEY_TO_STANDARD[camelot];
    if (std) {
      const [note, minor] = std;
      return { camelot, standard: minor ? `${note}m` : note };
    }
    return { camelot, standard: camelot };
  }
  // Note name, possibly with a minor-mode suffix ("A", "C#", "Gm").
  const noteMatch = /^(C#|G#|A#|D#|F#|C|D|E|F|G|A|B)\s*(m?)$/i.exec(k);
  if (noteMatch) {
    const note = noteMatch[1]!;
    const minor =
      preIsMinor !== undefined ? preIsMinor : noteMatch[2] != null && noteMatch[2] !== "";
    const keyName = minor ? `${note}m` : note;
    const entry = STANDARD_TO_KEY[keyName];
    if (entry) {
      const [camelot] = entry;
      return { camelot, standard: keyName };
    }
    return { camelot: "—", standard: keyName };
  }
  // Unrecognised token: show as-is, no Camelot.
  return { camelot: "—", standard: k };
}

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

/** The three 3-Band envelope colors matching recordbox SINGLE palette:
 * low=blue(0,85,225), mid=amber(255,166,0), high=white(255,255,255) */
const BAND_COLORS = {
  low: "rgb(0,85,225)",
  mid: "rgb(255,166,0)",
  high: "rgb(255,255,255)",
};

/**
 * Draw one waveform canvas in the selected color mode. Shared by the
 * full-width track canvas and the zoomed centered-playhead canvas so both
 * render identically, the only difference being the time→pixel mapping.
 *
 * `zoomSecs` (>0) switches the mapping from "the whole track spans the
 * canvas width" to "a fixed-width window of `zoomSecs` centered on
 * `positionSecs` spans the canvas width" — i.e. the content scrolls left
 * as playback advances while the playhead marker stays pinned to the
 * horizontal center. Pass `0`/`null` for the full-width canvas.
 */
function drawWaveformCanvas(
  canvas: HTMLCanvasElement,
  wf: WaveformData,
  be: BandEnergies | null,
  color: WaveformColor,
  zoomSecs = 0,
  positionSecs = 0,
  beatGrid?: BeatGrid | null
) {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  const dpr = window.devicePixelRatio || 1;
  const rect = canvas.getBoundingClientRect();
  const width = Math.max(1, Math.round(rect.width));
  const height = Math.max(1, Math.round(rect.height));
  canvas.width = width * dpr;
  canvas.height = height * dpr;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.scale(dpr, dpr);
  ctx.clearRect(0, 0, width, height);

  const { data, buckets, duration_secs } = wf;
  if (buckets === 0 || data.length === 0) return;

  const centerY = height / 2;
  const maxAmplitude = height / 2 - 2; // leave 2px margin

  const hasBands = be != null && be.buckets > 0 && be.data.length === be.buckets * 3;
  const zoom = zoomSecs > 0 && duration_secs > 0;

  const tAtX = (x: number): number =>
    zoom
      ? positionSecs - zoomSecs / 2 + (x / width) * zoomSecs
      : (x / width) * duration_secs;

  // Sample the envelope (min/max) and band energies at each pixel's
  // fractional bucket position. Interpolating between adjacent buckets —
  // instead of stepping per bucket — removes the hard-edged plateaus that
  // made the zoom look blocky, and keeps the curve smooth at higher
  // densities, giving us headroom for even more zoom later.
  const fracBucket = (t: number): number =>
    Math.max(0, Math.min(buckets - 1, (t / duration_secs) * buckets));
  const minAt = (f: number): number => {
    const i = Math.floor(f);
    const frac = f - i;
    const j = Math.min(buckets - 1, i + 1);
    const a = data[i * 2] ?? 0;
    const b = data[j * 2] ?? 0;
    return a + (b - a) * frac;
  };
  const maxAt = (f: number): number => {
    const i = Math.floor(f);
    const frac = f - i;
    const j = Math.min(buckets - 1, i + 1);
    const a = data[i * 2 + 1] ?? 0;
    const b = data[j * 2 + 1] ?? 0;
    return a + (b - a) * frac;
  };
  const bandAt = (band: number, t: number): number => {
    if (!hasBands || be == null || be.buckets === 0) return 0;
    const f = Math.max(0, Math.min(be.buckets - 1, (t / be.duration_secs) * be.buckets));
    const i = Math.floor(f);
    const frac = f - i;
    const j = Math.min(be.buckets - 1, i + 1);
    const a = be.data[i * 3 + band] ?? 0;
    const b = be.data[j * 3 + band] ?? 0;
    return a + (b - a) * frac;
  };

  // Per-pixel envelope. Two regimes:
  // - Overview (several buckets per pixel): keep the true min/max extremes
  //   so the thin full-track strip doesn't lose its peaks.
  // - Deep zoom (fewer than 2 buckets per pixel): sample the interpolated
  //   envelope at the pixel center — stepping per bucket here is what made
  //   the zoom look like hard rectangular blocks. Interpolation stays
  //   smooth at any zoom density, giving headroom for deeper zoom later.
  const colMins: number[] = new Array(width).fill(0);
  const colMaxs: number[] = new Array(width).fill(0);
  const secPerPixel = zoom ? zoomSecs / width : duration_secs / width;
  const bucketsPerPixel = (secPerPixel / duration_secs) * buckets;
  for (let x = 0; x < width; x++) {
    const f0 = fracBucket(tAtX(x + 0.5));
    if (bucketsPerPixel < 2) {
      colMins[x] = minAt(f0);
      colMaxs[x] = maxAt(f0);
    } else {
      const from = Math.floor(f0);
      const to = Math.min(buckets, from + Math.max(1, Math.ceil(bucketsPerPixel)));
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
  }

  const colRect = (x: number): [number, number, number] => {
    const yMin = centerY - (colMaxs[x] ?? 0) * maxAmplitude;
    const yMax = centerY - (colMins[x] ?? 0) * maxAmplitude;
    return [x, yMin, Math.max(1, yMax - yMin)];
  };

  if (color === "blue" && hasBands) {
    // Blue mode per recordbox: white = 7 - 8 * bass / peak where peak = hi (high band).
    // High bass (low band) relative to high band → more blue (step 7).
    // High treble (high band) relative to low band → more white (step 0).
    // This matches recordbox's exact formula from colour.rs.
    for (let x = 0; x < width; x++) {
      const [cx, yMin, h] = colRect(x);
      const tc = tAtX(x + 0.5);
      const bass = bandAt(0, tc);   // low band = bass
      const treble = bandAt(2, tc); // high band = treble (used as peak)
      // Peak = high band energy (treble), per recordbox
      const peak = treble;
      if (peak > 1e-6) {
        // recordbox: white = 7 - 8 * bass / peak (quantized to 8 steps 0-7)
        // high bass/peak → small white (more blue, step 7)
        // low bass/peak → large white (more white, step 0)
        const white = 7 - 8 * bass / peak;
        const step = Math.max(0, Math.min(7, Math.round(white)));
        const t = step / 7; // 0 = blue, 1 = white
        ctx.fillStyle = lerpColor([0, 85, 225], [245, 250, 255], t);
      } else {
        // No treble energy → treat as bass-heavy → blue
        ctx.fillStyle = "rgb(0,85,225)";
      }
      ctx.fillRect(cx, yMin, 1, h);
    }
  } else if (color === "rgb" && hasBands) {
    // RGB mode per recordbox: exact rgb() function from rb_wave.rs (line 578)
    // Input: [_, _, lo, mid, hi] where lo=bass/low, mid, hi=treble/high
    // 1. Normalize by max of all three bands
    // 2. Apply corrections for low blue and green balance
    for (let x = 0; x < width; x++) {
      const [cx, yMin, h] = colRect(x);
      const tc = tAtX(x + 0.5);
      const lo = bandAt(0, tc);   // low = bass
      const mid = bandAt(1, tc);  // mid
      const hi = bandAt(2, tc);   // high = treble

      // Normalize by global peak across all three bands (match recordbox)
      const max = Math.max(lo, mid, hi);
      if (max === 0) {
        ctx.fillStyle = "rgb(255,255,255)";
        ctx.fillRect(cx, yMin, 1, h);
        continue;
      }

      const scale = 255.0 / max;
      let r = lo * scale;
      let g = mid * scale;
      const b0 = hi * scale;
      const b = Math.min(b0, 255.0);

      // Correction for low blue values (b < 64)
      if (b < 64.0) {
        const prod = g * (1.0 / 765.0) * r;
        const correction = (-b / 64.0) * prod + prod;
        r -= correction;
        g -= correction;
      }

      // Green correction
      const green = g + (g * (-0.3 / 128.0)) * Math.max(Math.min(r, b), 128.0);

      const r8 = Math.round(Math.max(0, Math.min(255, r)));
      const g8 = Math.round(Math.max(0, Math.min(255, green)));
      const b8 = Math.round(Math.max(0, Math.min(255, b * 1.3)));

      ctx.fillStyle = `rgb(${r8},${g8},${b8})`;
      ctx.fillRect(cx, yMin, 1, h);
    }
  } else if (color === "3band" && hasBands) {
    const bands: Array<[number, string]> = [
      [0, BAND_COLORS.low],
      [1, BAND_COLORS.mid],
      [2, BAND_COLORS.high],
    ];
    for (const [band, colorMode] of bands) {
      ctx.fillStyle = colorMode;
      for (let x = 0; x < width; x++) {
        const e = bandAt(band, tAtX(x + 0.5));
        if (e < 0.01) continue;
        const h = Math.max(1, e * maxAmplitude * 0.5);
        ctx.fillRect(x, centerY - h, 1, h * 2);
      }
    }
  } else {
    ctx.fillStyle = "#4a9eff";
    for (let x = 0; x < width; x++) {
      const [cx, yMin, h] = colRect(x);
      ctx.fillRect(cx, yMin, 1, h);
    }
  }

  // Draw beat grid overlay if provided (zoomed waveform only)
  if (beatGrid && beatGrid.beats && beatGrid.beats.length > 0) {
    // Determine downbeats by beat number (every 4th beat in 4/4 time)
    // This is more reliable than matching against downbeats array which may have different offsets
    const isDownbeat = (beatIndex: number) =>
      (beatIndex % 4) === 0;

    const beatColor = (beatIndex: number) =>
      isDownbeat(beatIndex) ? "#ff4444" : "#6e7685"; // red for downbeats, gray for others

    const beatLineWidth = 1;
    const triangleSize = 4;

    // Account for first_beat_offset if beats are relative to it
    const beatOffset = beatGrid.first_beat_offset ?? 0;

    for (let i = 0; i < beatGrid.beats.length; i++) {
      const beatTime = beatGrid.beats[i];
      if (beatTime === undefined) continue;
      // Apply offset if the beats are relative to first_beat_offset
      const absoluteBeatTime = beatTime + beatOffset;
      let pixelX: number;
      if (zoomSecs > 0 && duration_secs > 0) {
        // Zoomed mode: invert tAtX to get pixel X from beat time
        // tAtX(x) = positionSecs - zoomSecs/2 + (x/width) * zoomSecs
        // So pixelX = ((beatTime - positionSecs + zoomSecs/2) / zoomSecs) * width
        pixelX = ((absoluteBeatTime - positionSecs + zoomSecs / 2) / zoomSecs) * width;
      } else {
        // Full width mode: x = (beatTime / duration_secs) * width
        pixelX = (absoluteBeatTime / duration_secs) * width;
      }

      // Clamp to canvas
      pixelX = Math.max(0, Math.min(width, pixelX));

      const yTop = 0;
      const yBottom = height;

      // Draw the vertical line
      ctx.strokeStyle = beatColor(i);
      ctx.lineWidth = beatLineWidth;
      ctx.beginPath();
      ctx.moveTo(pixelX, yTop);
      ctx.lineTo(pixelX, yBottom);
      ctx.stroke();

      // Draw triangle at top (pointing UP)
      ctx.fillStyle = beatColor(i);
      ctx.beginPath();
      ctx.moveTo(pixelX, yTop + triangleSize);
      ctx.lineTo(pixelX - triangleSize, yTop);
      ctx.lineTo(pixelX + triangleSize, yTop);
      ctx.closePath();
      ctx.fill();

      // Draw triangle at bottom (pointing DOWN)
      ctx.fillStyle = beatColor(i);
      ctx.beginPath();
      ctx.moveTo(pixelX, yBottom - triangleSize);
      ctx.lineTo(pixelX - triangleSize, yBottom);
      ctx.lineTo(pixelX + triangleSize, yBottom);
      ctx.closePath();
      ctx.fill();
    }
  }
}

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
  const zoomWaveformCanvasRef = useRef<HTMLCanvasElement>(null);
  const waveformRef = useRef<HTMLDivElement>(null);
  const zoomWaveformRef = useRef<HTMLDivElement>(null);
  // Scrub state for the full-width waveform: holding the button and moving
  // the pointer drags the playhead along the waveform (live-seeks while
  // playing). Engine seeks are throttled (~30 fps) since they cross IPC.
  const [scrubbing, setScrubbing] = useState(false);
  const scrubbingRef = useRef(false);
  const lastScrubSeekRef = useRef(0);
  // Zoomed waveform window: seconds of track shown across the zoomed
  // canvas width. Starts at the classic 20s centered-playhead view; the
  // user changes it with the +/− buttons or the mouse wheel (zoom stays
  // centered on the view — only the window size changes).
  const [zoomWindowSecs, setZoomWindowSecs] = useState(20);
  // Panning state for the zoomed waveform: holding the button and moving
  // the pointer left/right slides the view (content scrolls, the marker
  // stays centered) — a scrub, just like the full-width strip. Engine
  // seeks are throttled (~30 fps) since they cross IPC.
  const [zoomPanning, setZoomPanning] = useState(false);
  const zoomPanningRef = useRef(false);
  const zoomPanRef = useRef<{ x: number; target: number; id: number } | null>(null);
  const lastPanSeekRef = useRef(0);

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

  const durationMs = track?.track?.duration_ms ?? 0;

  /** Convert a pointer x within the full-width waveform to a clamped ms. */
  const positionAtPointer = useCallback(
    (clientX: number, el: HTMLElement): number => {
      const rect = el.getBoundingClientRect();
      const frac = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
      return Math.max(0, Math.min(Math.round(frac * durationMs), durationMs));
    },
    [durationMs]
  );

  /**
   * Seek the player to `ms`. Always moves the UI playhead; when playing,
   * also live-seeks the audio engine. Engine seeks during a drag are
   * throttled (~30 fps) so rapid pointer events don't flood IPC — pass
   * `commit=false` from the move handler to only update the UI.
   */
  const scrubTo = useCallback(
    (ms: number, commit: boolean) => {
      setPositionMs(ms);
      if (commit && playing) {
        const now = performance.now();
        if (now - lastScrubSeekRef.current > 30) {
          lastScrubSeekRef.current = now;
          invoke('preview_seek', { positionMs: ms });
        }
      }
    },
    [playing]
  );

  const handleWaveformPointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!track || durationMs <= 0) return;
      e.currentTarget.setPointerCapture(e.pointerId);
      scrubbingRef.current = true;
      setScrubbing(true);
      lastScrubSeekRef.current = 0;
      scrubTo(positionAtPointer(e.clientX, e.currentTarget), true);
    },
    [track, durationMs, positionAtPointer, scrubTo]
  );

  const handleWaveformPointerMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!scrubbingRef.current) return;
      scrubTo(positionAtPointer(e.clientX, e.currentTarget), false);
    },
    [positionAtPointer, scrubTo]
  );

  const endScrub = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!scrubbingRef.current) return;
      scrubbingRef.current = false;
      setScrubbing(false);
      // Release the pointer capture so the waveform can be reused cleanly.
      try {
        e.currentTarget.releasePointerCapture(e.pointerId);
      } catch {
        /* already released */
      }
      // Commit the final position to the engine (unthrottled) so playback
      // lands exactly where the pointer was released.
      scrubTo(positionAtPointer(e.clientX, e.currentTarget), true);
    },
    [positionAtPointer, scrubTo]
  );

  // Zoom the windowed waveform in/out. Each step multiplies/divides by √2
  // so the playhead-centered view stays smooth; clamped to a minimum of
  // 1s and the full track duration (zooming out to "full view" shows the
  // whole track at once — drawWaveformCanvas handles zoomSecs ≥ duration).
  const changeZoom = useCallback(
    (dir: 1 | -1) => {
      setZoomWindowSecs((prev) => {
        const next = dir === 1 ? prev / Math.SQRT2 : prev * Math.SQRT2;
        const lo = 1;
        const hi = Math.max(lo, durationMs / 1000);
        return Math.min(hi, Math.max(lo, Math.round(next * 100) / 100));
      });
    },
    [durationMs]
  );

  const handleZoomWheel = useCallback(
    (e: React.WheelEvent<HTMLDivElement>) => {
      changeZoom(e.deltaY < 0 ? 1 : -1);
    },
    [changeZoom]
  );

  /** Seconds of track visible per pixel in the zoomed canvas, computed
   * from the live element width (so resize keeps the slide rate right). */
  const zoomSecsPerPx = useCallback(() => {
    const width = Math.max(1, zoomWaveformRef.current?.clientWidth ?? 1);
    return zoomWindowSecs / width;
  }, [zoomWindowSecs]);

  // Slide the zoomed view by dragging horizontally on the zoomed waveform.
  // Grab metaphor: the waveform feature under the cursor stays under it as
  // you drag, so the content slides toward the drag direction (dragging
  // right shows earlier content, dragging left shows later content) while
  // the playhead marker stays centered. Same seek model as the full-width
  // strip: pointer-up commits, moves update the UI live.
  const handleZoomPanDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (e.button !== 0 || !track || durationMs <= 0) return;
      zoomPanRef.current = { x: e.clientX, target: positionMs, id: e.pointerId };
      zoomPanningRef.current = true;
      setZoomPanning(true);
      lastPanSeekRef.current = 0;
      e.currentTarget.setPointerCapture(e.pointerId);
    },
    [track, durationMs, positionMs]
  );

  const handleZoomPanMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const pan = zoomPanRef.current;
      if (!pan || e.pointerId !== pan.id) return;
      // Incremental delta since the last move (not absolute from the
      // pointer-down): accumulating an absolute dx against a clamped
      // target drifts, and reversing the drag direction can stall.
      const dx = e.clientX - pan.x;
      pan.x = e.clientX;
      const target = Math.max(
        0,
        Math.min(
          Math.round(pan.target - dx * zoomSecsPerPx() * 1000),
          durationMs
        )
      );
      pan.target = target;
      setPositionMs(target);
      if (playing) {
        // Throttle engine seeks (~30 fps) since they cross IPC; the view
        // updates live either way.
        const now = performance.now();
        if (now - lastPanSeekRef.current > 30) {
          lastPanSeekRef.current = now;
          invoke('preview_seek', { positionMs: target });
        }
      }
    },
    [durationMs, playing, zoomSecsPerPx]
  );

  const endZoomPan = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const pan = zoomPanRef.current;
      if (!pan || e.pointerId !== pan.id) return;
      zoomPanRef.current = null;
      zoomPanningRef.current = false;
      setZoomPanning(false);
      // Release the pointer capture so the waveform can be reused cleanly.
      try {
        e.currentTarget.releasePointerCapture(e.pointerId);
      } catch {
        /* already released */
      }
      // Commit the final position to the engine (unthrottled) so playback
      // lands exactly where the pointer was released.
      if (playing) invoke('preview_seek', { positionMs: pan.target });
    },
    [playing]
  );

  // Sync position from audio engine periodically
  useEffect(() => {
    if (!playing || !track) return;

    const interval = setInterval(async () => {
      // While panning the zoomed view, the drag owns the position (the
      // engine seek is throttled ~30 fps and lags it); don't let the
      // stale engine position overwrite the view.
      if (zoomPanningRef.current) return;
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

  // Draw the full-width track waveform. Re-draws on color/data changes and
  // on resize (DPR-aware sizing needs the live canvas width).
  // Beat grid is NOT drawn on the full-width overview.
  useEffect(() => {
    const canvas = waveformCanvasRef.current;
    if (!canvas || !waveform || waveform.buckets === 0 || waveform.data.length === 0) return;

    const redraw = () =>
      drawWaveformCanvas(canvas, waveform, bandEnergies, waveformColor, 0, 0);
    redraw();

    const ro = new ResizeObserver(redraw);
    ro.observe(canvas);
    return () => ro.disconnect();
  }, [waveform, bandEnergies, waveformColor]);

  // Draw the zoomed waveform: a user-controlled window centered on the
  // playhead, so the marker stays at the horizontal center while the track
  // scrolls left as playback advances (or as the user scrubs the view).
  useEffect(() => {
    const canvas = zoomWaveformCanvasRef.current;
    if (!canvas || !waveform || waveform.buckets === 0 || waveform.data.length === 0) return;

    const posSec = Math.max(0, positionMs) / 1000;
    const redraw = () =>
      drawWaveformCanvas(canvas, waveform, bandEnergies, waveformColor, zoomWindowSecs, posSec, beatGrid);
    redraw();

    const ro = new ResizeObserver(redraw);
    ro.observe(canvas);
    return () => ro.disconnect();
  }, [waveform, bandEnergies, waveformColor, positionMs, zoomWindowSecs, beatGrid]);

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

  const remainingMs = Math.max(0, durationMs - positionMs);
  const keyNorm = normalizeKey(
    track?.analysis?.key ?? track?.track?.key ?? null,
    track?.analysis?.camelot,
    track?.analysis?.is_minor
  );
  const bpmValue = track?.analysis?.bpm ?? track?.track?.bpm;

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
        {/* BPM + key, right-aligned in the info row (Rekordbox style). */}
        <div className="player-info-values">
          <div className="player-bpm-value">
            <span className="player-info-label">BPM</span>
            <span className="player-info-num">{fmtBpm(bpmValue)}</span>
          </div>
          <div className="player-key-value">
            <span className="player-info-label">Key</span>
            <span className="player-info-num player-info-key">
              {keyNorm.camelot} <span className="player-info-key-alt">{keyNorm.standard}</span>
            </span>
          </div>
        </div>
      </div>

      {/* Two counters: elapsed (with tenths) and remaining (negative countdown). */}
      <div className="player-counters">
        <span className="player-counter player-counter-elapsed">{fmtTenths(positionMs)}</span>
        <span className="player-counter player-counter-remaining">{fmtRemaining(remainingMs)}</span>
      </div>

      <div
        className={`player-waveform player-waveform-full${scrubbing ? " scrubbing" : ""}`}
        ref={waveformRef}
        onPointerDown={handleWaveformPointerDown}
        onPointerMove={handleWaveformPointerMove}
        onPointerUp={endScrub}
        onPointerCancel={endScrub}
        onLostPointerCapture={endScrub}
      >
        <canvas
          ref={waveformCanvasRef}
          className="player-waveform-canvas"
          aria-label="Waveform completa"
        />
        {track && !track.analysis && (
          <div className="player-waveform-hint">
            {loading ? "Cargando…" : "Sin análisis — usa el menú «Analizar pista»"}
          </div>
        )}
        {selectedMenu === "grid" && beatGrid && (
          <>
            {beatGrid.downbeats.map((downbeatTime, index) => (
              <div
                key={`downbeat-${index}`}
                className="beat-marker beat-marker-downbeat"
                style={{ left: `${getBeatPosition(downbeatTime, durationMs)}%` }}
                title={`Downbeat ${index + 1} - ${fmt(downbeatTime * 1000)}`}
              />
            ))}
            {beatGrid.beats.filter(
              (beatTime) =>
                !beatGrid.downbeats.some((db) => Math.abs(db - beatTime) < 0.01)
            ).map((beatTime, index) => (
              <div
                key={`beat-${index}`}
                className="beat-marker beat-marker-beat"
                style={{ left: `${getBeatPosition(beatTime, durationMs)}%` }}
                title={`Beat ${index + 1} - ${fmt(beatTime * 1000)}`}
              />
            ))}
          </>
        )}
        <div className="player-progress">
          <div
            className="player-progress-fill"
            style={{ width: `${durationMs > 0 ? Math.min((positionMs / durationMs) * 100, 100) : 0}%` }}
          />
        </div>
      </div>

      <div
        className={`player-waveform player-waveform-zoom${zoomPanning ? " panning" : ""}`}
        ref={zoomWaveformRef}
        onWheel={handleZoomWheel}
        onPointerDown={handleZoomPanDown}
        onPointerMove={handleZoomPanMove}
        onPointerUp={endZoomPan}
        onPointerCancel={endZoomPan}
        onLostPointerCapture={endZoomPan}
      >
        <canvas
          ref={zoomWaveformCanvasRef}
          className="player-waveform-canvas"
          aria-label="Waveform ampliada"
        />
        {/* Centered playhead marker — content scrolls, marker stays put. */}
        <div className="player-zoom-playhead" aria-hidden="true" />
        {/* User-controlled zoom: wheel over the waveform, or ± buttons. */}
        <div className="player-zoom-controls" onPointerDown={(e) => e.stopPropagation()}>
          <button
            type="button"
            className="player-zoom-btn"
            aria-label="Alejar zoom"
            title={`Ventana: ${zoomWindowSecs.toFixed(1)} s`}
            onClick={() => changeZoom(-1)}
            disabled={zoomWindowSecs >= Math.max(1, durationMs / 1000)}
          >
            −
          </button>
          <button
            type="button"
            className="player-zoom-btn"
            aria-label="Acercar zoom"
            title={`Ventana: ${zoomWindowSecs.toFixed(1)} s`}
            onClick={() => changeZoom(1)}
            disabled={zoomWindowSecs <= 1}
          >
            +
          </button>
        </div>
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

      <div className="player-controls">
        {/* Left section: Transport controls */}
        <div className="player-controls-left">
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
      </div>
    </section>
  );
}