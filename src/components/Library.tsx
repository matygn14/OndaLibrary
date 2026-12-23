import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from '@tauri-apps/api/core';
import type { Track } from "../types/track";
import type { TrackWithAnalysis, AnalysisData, WaveformData, BandEnergies } from "../types/track";
import { listTracks, importFolder, pickImportFolder, importTrack, pickImportTrack, removeTrackFromCollection, getTrackWithAnalysis } from "../api/library";
import { onAnalysisProgress } from "../api/analysis";
import { getSettings } from "../api/settings";
import type { UiSettings } from "../types/settings";
import type { AnalysisProgress } from "../types/analysis";
import TrackContextMenu, { type TrackMenuState } from "./TrackContextMenu";
import ConfirmDialog from "./ConfirmDialog";
// [DEBUG] Panel temporal de progreso del análisis; se borra con el botón.
import AnalyzeDebugPanel from "./AnalyzeDebugPanel";

// ===== Column registry =====

interface ColumnDef {
  key: string;
  label: string;
  /** CSS grid column track, e.g. "1.5fr" or "90px" */
  width: string;
  defaultVisible: boolean;
  /** Extra class on the row cell for this column, if it needs special layout */
  cellClassName?: string;
  render?: (t: Track) => ReactNode;
}

const basename = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;
const dirname = (p: string) => {
  const idx = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"));
  return idx > 0 ? p.slice(0, idx) : p;
};

function formatDuration(ms: number) {
  const s = Math.floor(ms / 1000);
  const m = Math.floor(s / 60);
  return `${m}:${String(s % 60).padStart(2, "0")}`;
}

function formatSize(bytes: number | null) {
  if (bytes == null) return "";
  const units = ["B", "KB", "MB", "GB"];
  let i = 0;
  let v = bytes;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}

function formatDate(v: string | number | null) {
  if (v == null || v === "") return "";
  const d =
    typeof v === "number" ? new Date(v * 1000) : new Date(v);
  return Number.isNaN(d.getTime()) ? String(v) : d.toLocaleDateString("es", {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

function fileType(p: string) {
  const i = p.lastIndexOf(".");
  return i > -1 ? p.slice(i + 1).toUpperCase() : "";
}

const AUDIO_EXTENSIONS = new Set([
  "mp3", "flac", "ogg", "m4a", "aac", "wav", "opus",
]);

/** A dropped path that we accept as a track file (audio extension). */
const isAudioPath = (p: string) =>
  AUDIO_EXTENSIONS.has(basename(p).split(".").pop()?.toLowerCase() ?? "");

// ===== Grid waveform preview (colored, Rekordbox-style) =====

const PREVIEW_COLS = 120;
// Preview height scales with text size for UI scaling
// Preview height scales with text size for UI scaling - viewBox matches the scaled height
const PREVIEW_H = 100; // base height in CSS units, scaled by --ui-line-height

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const mix3 = (
  a: [number, number, number],
  b: [number, number, number],
  t: number
): [number, number, number] => [
  lerp(a[0], b[0], t),
  lerp(a[1], b[1], t),
  lerp(a[2], b[2], t),
];
const rgbStr = (c: [number, number, number] | number[]) =>
  `rgb(${Math.round(c[0])},${Math.round(c[1])},${Math.round(c[2])})`;

/** low=blue, mid=amber, high=white — mirrors the player's BAND_COLORS (recordbox SINGLE palette). */
const GRID_BAND_COLORS: [number, number, number][] = [
  [0, 85, 225],
  [255, 166, 0],
  [255, 255, 255],
];

type PreviewPaths = Array<{ d: string; fill: string; stroke?: string }>;

/**
 * Parse the cached analysis once per track and keep it usable across
 * re-renders: the JSON strings are large (thousands of buckets) and 500
 * visible rows re-parsing them on every mode switch would jank.
 */
function parsePreview(
  analysis: AnalysisData
):
  | { analysis: AnalysisData; wf: WaveformData; be: BandEnergies | null }
  | null {
  let wf: WaveformData | null = null;
  try {
    const p = JSON.parse(analysis.waveform_json);
    if (p?.data?.length > 0 && (p.buckets ?? 0) > 0) {
      wf = {
        buckets: p.buckets,
        sample_rate: p.sample_rate ?? 0,
        duration_secs: p.duration_secs ?? 0,
        data: p.data,
      };
    }
  } catch (e) {
    console.error("Failed to parse waveform JSON:", e);
  }
  if (!wf) return null;
  let be: BandEnergies | null = null;
  if (analysis.band_energy_json) {
    try {
      const p = JSON.parse(analysis.band_energy_json);
      if (p?.data?.length > 0 && (p.buckets ?? 0) > 0) {
        be = {
          buckets: p.buckets,
          sample_rate: p.sample_rate ?? 0,
          duration_secs: p.duration_secs ?? 0,
          data: p.data,
        };
      }
    } catch {
      // Band data optional — preview falls back to the solid color.
    }
  }
  return { analysis, wf, be };
}

/**
 * Build the colored preview paths for one grid cell. Colors use the same
 * semantics as the player (Blue: celeste base lighting toward white on
 * high-band transients; RGB: red=low/green=mid/blue=high spectral share;
 * 3-Band: blue/amber/white stacked envelopes).
 *
 * Cells are small and there can be 500 rows, so instead of one path per
 * column we group consecutive columns that share a quantized color into a
 * single envelope sub-path — usually a handful of <path> elements per cell.
 */
function buildPreviewPaths(
  mode: UiSettings["waveform_color"],
  wf: WaveformData,
  be: BandEnergies | null
): PreviewPaths {
  const nW = wf.buckets;
  const data = wf.data;
  // Decimate the min/max envelope to the fixed column count.
  const barMin = new Array<number>(PREVIEW_COLS).fill(0);
  const barMax = new Array<number>(PREVIEW_COLS).fill(0);
  for (let i = 0; i < nW; i++) {
    const mn = data[i * 2] ?? 0;
    const mx = data[i * 2 + 1] ?? 0;
    const b = Math.min(PREVIEW_COLS - 1, Math.floor((i * PREVIEW_COLS) / nW));
    if (mn < (barMin[b] ?? 0)) barMin[b] = mn;
    if (mx > (barMax[b] ?? 0)) barMax[b] = mx;
  }
  let lo = 0;
  let hi = 0;
  for (let b = 0; b < PREVIEW_COLS; b++) {
    const mn = barMin[b] ?? 0;
    const mx = barMax[b] ?? 0;
    if (mn < lo) lo = mn;
    if (mx > hi) hi = mx;
  }
  const span = hi - lo || 1;

  // Per-column band energies, averaged over the source buckets a column
  // spans (same decimation as the envelope above).
  const colBands = new Array<number>(PREVIEW_COLS * 3).fill(0);
  const counts = new Array<number>(PREVIEW_COLS).fill(0);
  if (be && be.data.length > 0 && be.buckets > 0) {
    for (let i = 0; i < be.buckets; i++) {
      const b = Math.min(
        PREVIEW_COLS - 1,
        Math.floor((i * PREVIEW_COLS) / be.buckets)
      );
      colBands[b * 3] = (colBands[b * 3] ?? 0) + (be.data[i * 3] ?? 0);
      colBands[b * 3 + 1] =
        (colBands[b * 3 + 1] ?? 0) + (be.data[i * 3 + 1] ?? 0);
      colBands[b * 3 + 2] =
        (colBands[b * 3 + 2] ?? 0) + (be.data[i * 3 + 2] ?? 0);
      counts[b] = (counts[b] ?? 0) + 1;
    }
    for (let b = 0; b < PREVIEW_COLS; b++) {
      const c = counts[b] ?? 0;
      if (c > 0) {
        for (let k = 0; k < 3; k++) {
          colBands[b * 3 + k] = (colBands[b * 3 + k] ?? 0) / c;
        }
      }
    }
  }
  const hasBands = !!be && be.data.length > 0 && be.buckets > 0;

  /** Closed sub-envelope over columns [a, b). Stairstep top & bottom edges
   * so adjacent color runs tile edge-to-edge with no white notches: each
   * column c occupies [c*w, (c+1)*w] with top y_max(c) and bottom y_min(c). */
  const subPath = (a: number, b: number): string => {
    const w = PREVIEW_H / PREVIEW_COLS;
    const fx = (v: number) => v.toFixed(3);
    const ty = (c: number) =>
      fx(((1 - ((barMax[c] ?? 0) - lo) / span) * PREVIEW_H));
    const by = (c: number) =>
      fx(((1 - ((barMin[c] ?? 0) - lo) / span) * PREVIEW_H));
    let d = "";
    // Top edge, left → right (stairstep).
    for (let c = a; c < b; c++) {
      d += c === a ? `M${fx(c * w)} ${ty(c)}` : `L${fx(c * w)} ${ty(c)}`;
      d += `L${fx((c + 1) * w)} ${ty(c)}`;
    }
    // Right edge, down to the bottom of the last column.
    d += `L${fx(b * w)} ${by(b - 1)}`;
    // Bottom edge, right → left (stairstep back).
    for (let c = b - 1; c >= a; c--) {
      d += `L${fx((c + 1) * w)} ${by(c)}`;
      d += `L${fx(c * w)} ${by(c)}`;
    }
    return d + "Z";
  };

  /** Group consecutive columns by an integer "level", draw one
   * sub-envelope path per run. */
  const runPaths = (
    levelOf: (b: number) => number,
    colorOf: (level: number) => string
  ): PreviewPaths => {
    const out: PreviewPaths = [];
    let runStart = 0;
    let runLevel = levelOf(0);
    for (let b = 1; b <= PREVIEW_COLS; b++) {
      const lv = b < PREVIEW_COLS ? levelOf(b) : -2; // sentinel: force flush
      if (lv !== runLevel) {
        out.push({ d: subPath(runStart, b), fill: colorOf(runLevel) });
        runStart = b;
        runLevel = lv;
      }
    }
    return out;
  };

  const full = subPath(0, PREVIEW_COLS);

  if (mode === "blue" && hasBands) {
    // Blue mode per recordbox: white = 7 - 8 * bass / peak where peak = hi (high band).
    // High bass (low band) relative to high band → more blue (step 7).
    // High treble (high band) relative to low band → more white (step 0).
    // This matches recordbox's exact formula from colour.rs.
    const levelOf = (b: number) => {
      const bass = colBands[b * 3] ?? 0;     // low band = bass
      const treble = colBands[b * 3 + 2] ?? 0; // high band = treble (peak)
      if (treble > 1e-6) {
        // recordbox: white = 7 - 8 * bass / peak
        const white = 7 - 8 * bass / treble;
        const step = Math.max(0, Math.min(7, Math.round(white)));
        return step;
      }
      // No treble energy → bass-heavy → blue (step 7)
      return 7;
    };
    return runPaths(levelOf, (lvl) =>
      lvl >= 7
        ? "rgba(0, 85, 225, 0.65)"  // blue
        : rgba(mix3([0, 85, 225], [245, 250, 255], lvl / 7), 0.65)
    );
  }

  if (mode === "rgb" && hasBands) {
    // RGB mode per recordbox: exact rgb() function from rb_wave.rs — the same
    // math as the player. Global-peak normalization, low-blue correction
    // (b < 64) and the green correction. Quantized to 4 steps per channel
    // (64 per step) so consecutive equal colors stay in one path run.
    const STEPS = 4;
    const levelOf = (b: number) => {
      const lowE = colBands[b * 3] ?? 0;
      const midE = colBands[b * 3 + 1] ?? 0;
      const highE = colBands[b * 3 + 2] ?? 0;
      const max = Math.max(lowE, midE, highE);
      if (max === 0) {
        // recordbox: no energy → white (all channels maxed, one step each)
        const w = STEPS - 1;
        return w * STEPS * STEPS + w * STEPS + w;
      }
      const scale = 255.0 / max;
      let r = lowE * scale;
      let g = midE * scale;
      const b_ = Math.min(highE * scale, 255.0);

      // Low-blue correction (b < 64): pull r/g down proportionally.
      if (b_ < 64.0) {
        const prod = g * (1.0 / 765.0) * r;
        const correction = (-b_ / 64.0) * prod + prod;
        r -= correction;
        g -= correction;
      }
      // Green correction.
      const green = g + (g * (-0.3 / 128.0)) * Math.max(Math.min(r, b_), 128.0);

      const stepOf = (v: number) => {
        const clamped = Math.max(0, Math.min(255, v));
        return Math.min(STEPS - 1, Math.round((clamped / 255.0) * STEPS));
      };
      const rS = stepOf(r);
      const gS = stepOf(green);
      const bS = stepOf(b_ * 1.3); // recordbox boosts blue by 1.3x before clamp
      return rS * STEPS * STEPS + gS * STEPS + bS;
    };
    const colorOf = (lv: number) => {
      const b_ = lv % STEPS;
      const g_ = Math.floor(lv / STEPS) % STEPS;
      const r_ = Math.floor(lv / (STEPS * STEPS)) % STEPS;
      return rgba([r_ * 64, g_ * 64, b_ * 64], 0.65);
    };
    return runPaths(levelOf, colorOf);
  }

  if (mode === "3band" && hasBands) {
    // Three stacked continuous envelopes — blue=low, amber=mid, white=high — each
    // a height proportional to its normalized energy, mirrored around the
    // center line (same semantics as the player's 3-Band mode).
    // Matches recordbox layers(): SINGLE = [[0,85,225], [255,166,0], [255,255,255]]
    // Rendered from back to front: low (widest) → mid → high (narrowest)
    const w = PREVIEW_H / PREVIEW_COLS;
    const LEVELS = 16; // More levels for smoother gradients
    const out: PreviewPaths = [];
    for (let band = 0; band < 3; band++) {
      const color = rgbStr(GRID_BAND_COLORS[band]!);
      // Group consecutive columns by quantized level (same as blue/rgb modes)
      const levelOf = (b: number) => {
        const e = colBands[b * 3 + band] ?? 0;
        const lvl = e >= 0.01 ? Math.round((e / 1) * (LEVELS - 1)) : 0;
        return Math.min(LEVELS - 1, Math.max(0, lvl));
      };
      // Walk runs of equal level and draw one mirrored rect per run.
      let runStart = 0;
      let runLevel = levelOf(0);
      for (let b = 1; b <= PREVIEW_COLS; b++) {
        const lv = b < PREVIEW_COLS ? levelOf(b) : -1; // sentinel: force flush
        if (lv !== runLevel) {
          if (runLevel > 0) {
            const h = Math.max(0.5, (runLevel / (LEVELS - 1)) * 0.5 * PREVIEW_H);
            // Column positions in pixels — full-width, no inset, so adjacent
            // runs of the same band tile edge-to-edge with no white notches.
            const cx0 = runStart * w;
            const cx1 = b * w;
            const cy = PREVIEW_H / 2;
            out.push({
              d: `M${cx0} ${(cy - h)}L${cx1} ${(cy - h)}L${cx1} ${(cy + h)}L${cx0} ${(cy + h)}Z`,
              fill: color,
            });
          }
          runStart = b;
          runLevel = lv;
        }
      }
    }
    // Underlay: the full envelope in a neutral tint so the shape reads even
    // where all three bands are near zero.
    out.push({
      d: full,
      fill: "rgba(0, 85, 225, 0.15)",
    });
    return out;
  }

  // Fallback: solid blue (legacy track without band data).
  return [{ d: full, fill: "rgba(0, 85, 225, 0.65)", stroke: "rgba(0, 85, 225, 0.9)" }];
}

function rgba(c: [number, number, number] | number[], a: number): string {
  return `rgba(${Math.round(c[0])},${Math.round(c[1])},${Math.round(c[2])},${a})`;
}


const COLUMNS: ColumnDef[] = [
  { key: "title", label: "Título", width: "1.8fr", defaultVisible: true, render: (t) => t.title ?? "" },
  { key: "artist", label: "Artista", width: "1.4fr", defaultVisible: true, render: (t) => t.artist ?? "" },
  { key: "album", label: "Álbum", width: "1.4fr", defaultVisible: true, render: (t) => t.album ?? "" },
  { key: "genre", label: "Género", width: "1fr", defaultVisible: true, render: (t) => t.genre ?? "" },
  { key: "bpm", label: "BPM", width: "0.5fr", defaultVisible: true, render: (t) => (t.bpm != null ? String(t.bpm) : "") },
  { key: "key", label: "Tonalidad", width: "0.6fr", defaultVisible: true, render: (t) => t.key ?? "" },
  { key: "duration", label: "Tiempo", width: "0.6fr", defaultVisible: true, render: (t) => formatDuration(t.duration_ms) },
  { key: "comment", label: "Comentario", width: "1.2fr", defaultVisible: false, render: (t) => t.comment ?? "" },
  { key: "composer", label: "Compositor", width: "1fr", defaultVisible: false, render: (t) => t.composer ?? "" },
  { key: "year", label: "Año", width: "0.5fr", defaultVisible: false, render: (t) => (t.year != null ? String(t.year) : "") },
  { key: "label", label: "Sello", width: "1fr", defaultVisible: false, render: (t) => t.label ?? "" },
  { key: "disc_number", label: "Núm. de disco", width: "0.7fr", defaultVisible: false, render: (t) => (t.disc_number != null ? String(t.disc_number) : "") },
  { key: "album_artist", label: "Artista del álbum", width: "1.2fr", defaultVisible: false, render: (t) => t.album_artist ?? "" },
  { key: "track_number", label: "Núm. de pista", width: "0.7fr", defaultVisible: false, render: (t) => (t.track_number != null ? String(t.track_number) : "") },
  { key: "remixer", label: "Remezclador", width: "1fr", defaultVisible: false, render: (t) => t.remixer ?? "" },
  { key: "original_artist", label: "Artista original", width: "1.2fr", defaultVisible: false, render: (t) => t.original_artist ?? "" },
  { key: "release_date", label: "Fecha de salida", width: "0.9fr", defaultVisible: false, render: (t) => (t.release_date ? formatDate(t.release_date) : "") },
  { key: "sample_rate", label: "Frecuencia de muestreo", width: "1fr", defaultVisible: false, render: (t) => (t.sample_rate != null ? `${t.sample_rate / 1000} kHz` : "") },
  { key: "bitrate", label: "Velocidad de bits", width: "0.9fr", defaultVisible: false, render: (t) => (t.bitrate != null ? `${t.bitrate} kbps` : "") },
  { key: "file_size", label: "Tamaño", width: "0.7fr", defaultVisible: false, render: (t) => formatSize(t.file_size) },
  { key: "file_type", label: "Tipo de archivo", width: "0.8fr", defaultVisible: false, render: (t) => fileType(t.path) },
  { key: "filename", label: "Nombre de archivo", width: "1.6fr", defaultVisible: false, render: (t) => basename(t.path) },
  { key: "location", label: "Ubicación", width: "1.6fr", defaultVisible: false, render: (t) => dirname(t.path) },
  { key: "date_added", label: "Fecha añadida", width: "0.9fr", defaultVisible: true, render: (t) => formatDate(t.date_added) },
  { key: "created_date", label: "Fecha creada", width: "0.9fr", defaultVisible: false, render: (t) => formatDate(t.created_date) },
  { key: "artwork", label: "Ilustración", width: "48px", defaultVisible: false, cellClassName: "library-cell-artwork", render: (t) => (t.artwork ? <img className="library-artwork" src={t.artwork} alt="" /> : "") },
  { key: "rating", label: "Puntuación", width: "0.7fr", defaultVisible: false, render: (t) => (t.rating != null ? `${Math.round(t.rating)}/100` : "") },
  { key: "mix_dj", label: "Mezclar nombres", width: "1.2fr", defaultVisible: false, render: (t) => t.mix_dj ?? "" },
  { key: "bit_depth", label: "Tamaño muestreo", width: "1fr", defaultVisible: false, render: (t) => (t.bit_depth != null ? `${t.bit_depth}-bit` : "") },
  { key: "message", label: "Mensaje", width: "1.2fr", defaultVisible: false, render: (t) => t.message ?? "" },
  { key: "color", label: "Color", width: "0.7fr", defaultVisible: false, render: (t) => (t.color ? <span className="library-color-dot" style={{ backgroundColor: t.color }} title={t.color} /> : "") },
  { key: "my_label", label: "Mi etiqueta", width: "1fr", defaultVisible: false, render: (t) => t.my_label ?? "" },
  { key: "attribute", label: "Atributo", width: "1fr", defaultVisible: false, render: (t) => t.attribute ?? "" },
  { key: "preview", label: "Vista previa", width: "1fr", defaultVisible: false },
  { key: "hot_cue", label: "Hot Cue", width: "0.8fr", defaultVisible: false, render: () => "" /* populated from cue_points as that feature lands */ },
  { key: "publish_track_info", label: "Publicar información de pista", width: "1.6fr", defaultVisible: false, render: (t) => t.publish_track_info ?? "" },
  { key: "dj_play", label: "Reproducción de DJ", width: "1.2fr", defaultVisible: false, render: (t) => t.dj_play ?? "" },
];

const DEFAULT_VISIBLE = COLUMNS.filter((c) => c.defaultVisible).map((c) => c.key);
const LS_KEY = "ondalibrary.visibleColumns";
const COL_WIDTHS_KEY = "ondalibrary.columnWidths";
const REMOVE_CHOICE_KEY = "ondalibrary.removeCollectionChoice";

/** Minimum width a column can be dragged to, in px. */
const MIN_COL_WIDTH = 40;

/**
 * Pixel baseline for a column the user has not resized yet. The registry
 * stores CSS grid tracks ("1.8fr", "48px"); for a fixed-width, resizable
 * grid every track must be in px, so fr values are mapped to a pixel
 * baseline.
 */
function defaultColWidthPx(width: string): number {
  const asPx = parseInt(width, 10);
  if (width.endsWith("px") && Number.isFinite(asPx)) return asPx;
  const fr = Number.parseFloat(width);
  return Number.isFinite(fr) ? Math.round(fr * 90 + 30) : 120;
}

/** Per-column user-chosen widths, in px. */
function loadColWidths(): Record<string, number> {
  try {
    const raw = localStorage.getItem(COL_WIDTHS_KEY);
    if (!raw) return {};
    const stored: unknown = JSON.parse(raw);
    if (typeof stored !== "object" || stored === null) return {};
    const known = new Set(COLUMNS.map((c) => c.key));
    const out: Record<string, number> = {};
    for (const [k, v] of Object.entries(stored)) {
      if (known.has(k) && typeof v === "number" && Number.isFinite(v) && v > 0) {
        out[k] = Math.max(MIN_COL_WIDTH, Math.round(v));
      }
    }
    return out;
  } catch {
    return {};
  }
}

/**
 * Read the remembered "¿eliminar también el archivo?" choice for
 * "Quitar de la colección". `true` = delete the file too, `false` = keep it,
 * `null` = no stored answer (must ask the user).
 */
function readRemoveChoice(): boolean | null {
  try {
    const raw = localStorage.getItem(REMOVE_CHOICE_KEY);
    if (raw === "1") return true;
    if (raw === "0") return false;
    return null;
  } catch {
    return null;
  }
}

/**
 * Persist (or clear) the remembered choice. When `remember` is false any
 * previously stored answer is forgotten so the next removal asks again.
 */
function storeRemoveChoice(deleteFile: boolean, remember: boolean): void {
  try {
    if (remember) {
      localStorage.setItem(REMOVE_CHOICE_KEY, deleteFile ? "1" : "0");
    } else {
      localStorage.removeItem(REMOVE_CHOICE_KEY);
    }
  } catch {
    // localStorage unavailable — ignore
  }
}

function loadVisible(): string[] {
  try {
    const raw = localStorage.getItem(LS_KEY);
    if (!raw) return DEFAULT_VISIBLE;
    const stored: unknown = JSON.parse(raw);
    if (!Array.isArray(stored)) return DEFAULT_VISIBLE;
    // Keep only known keys, but in the SAVED order: the array is the
    // column order, so re-sorting it to registry order would discard
    // any reordering the user did by dragging.
    const known = new Set(COLUMNS.map((c) => c.key));
    return stored.filter((k): k is string => known.has(k as string));
  } catch {
    return DEFAULT_VISIBLE;
  }
}

// ===== Column picker menu (right-click on header) =====

interface MenuState {
  x: number;
  y: number;
}

function ColumnMenu({
  x,
  y,
  visible,
  onToggle,
  onClose,
}: {
  x: number;
  y: number;
  visible: string[];
  onToggle: (key: string) => void;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    // Clamp into the viewport
    const r = el.getBoundingClientRect();
    if (r.right > window.innerWidth - 8) {
      el.style.left = `${Math.max(8, window.innerWidth - r.width - 8)}px`;
    }
    if (r.bottom > window.innerHeight - 8) {
      el.style.top = `${Math.max(8, window.innerHeight - r.height - 8)}px`;
    }
  }, []);

  // Two-column layout like iTunes/Rekordbox, but a single-column list is
  // simpler and readable; split into two halves for compactness.
  const left = COLUMNS.slice(0, Math.ceil(COLUMNS.length / 2));
  const right = COLUMNS.slice(Math.ceil(COLUMNS.length / 2));

  const renderItem = (c: ColumnDef) => (
    <label key={c.key} className="colmenu-item">
      <input
        type="checkbox"
        checked={visible.includes(c.key)}
        onChange={() => onToggle(c.key)}
      />
      <span>{c.label}</span>
    </label>
  );

  return (
    <div
      ref={ref}
      className="colmenu"
      role="menu"
      style={{ left: x, top: y }}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div className="colmenu-col">{left.map(renderItem)}</div>
      <div className="colmenu-col">{right.map(renderItem)}</div>
    </div>
  );
}

// ===== Main component =====

const PAGE_SIZE = 500;

interface LibraryProps {
  onTrackSelect: (track: TrackWithAnalysis | null) => void;
  /** Called when the user starts analyzing a track from the context menu. */
  onAnalysisStarted?: (trackTitle: string) => void;
  /** Called when an analysis attempt fails to start (visible feedback). */
  onAnalysisFailed?: (message: string) => void;
}

// Cached analysis data per track ID, populated on demand
type AnalysisCache = Map<number, AnalysisData>;

export default function Library({ onTrackSelect, onAnalysisStarted, onAnalysisFailed }: LibraryProps) {
  const [tracks, setTracks] = useState<Track[]>([]);
  const [total, setTotal] = useState(0);
  const [query, setQuery] = useState("");
  const [search, setSearch] = useState("");
  const [loading, setLoading] = useState(false);
  const [importing, setImporting] = useState(false);
  const [visible, setVisible] = useState<string[]>(loadVisible);
  const [colWidths, setColWidths] = useState<Record<string, number>>(loadColWidths);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [trackMenu, setTrackMenu] = useState<TrackMenuState | null>(null);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [pendingRemoval, setPendingRemoval] = useState<Track | null>(null);
  // [DEBUG] ventana de progreso del análisis — temporal, se borra.
  const [debugAnalyze, setDebugAnalyze] = useState(false);
  const [analysisCache, setAnalysisCache] = useState<AnalysisCache>(new Map());
  // Ref mirror kept in sync so render helpers and callbacks can read the
  // latest cache without forcing dependency churn.
  const analysisCacheRef = useRef<AnalysisCache>(new Map());
  useEffect(() => {
    analysisCacheRef.current = analysisCache;
  }, [analysisCache]);
  const loadedCountRef = useRef(0);

  // Parsed waveform + band data for each analyzed track, computed once per
  // cache change so mode switches re-color every preview without re-parsing
  // thousands of buckets of JSON per cell.
  const parsedPreviews = useMemo(
    () =>
      new Map(
        [...analysisCache].map(([id, a]) => [id, parsePreview(a)] as const)
      ),
    [analysisCache]
  );

  // Selected waveform color mode — shared with the player: it loads from
  // settings and re-renders every grid preview when the Preferences dialog
  // saves a new value ("se cambia para todos").
  const [waveformColor, setWaveformColor] = useState<UiSettings["waveform_color"]>("blue");
  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      try {
        const cfg = await getSettings();
        if (!cancelled) setWaveformColor(cfg.ui.waveform_color);
      } catch (e) {
        console.error("Failed to load settings:", e);
      }
    };
    load();
    const onUpdated = () => load();
    window.addEventListener("onda:settings-updated", onUpdated);
    return () => {
      cancelled = true;
      window.removeEventListener("onda:settings-updated", onUpdated);
    };
  }, []);

  useEffect(() => {
    loadedCountRef.current = tracks.length;
  }, [tracks.length]);

  // Limpia la selección si la pista seleccionada dejó de estar en la lista
  // (por ejemplo, después de borrarla).
  useEffect(() => {
    if (selectedId != null && !tracks.some((t) => t.id === selectedId)) {
      setSelectedId(null);
    }
  }, [tracks, selectedId]);

  const refresh = useCallback(async (q = "", append = false) => {
    setLoading(true);
    try {
      const filter = q ? { query: q } : {};
      const offset = append ? loadedCountRef.current : 0;
      const res = await listTracks(filter, { offset, limit: PAGE_SIZE });
      setTotal(res.total);
      setTracks((prev) => (append ? [...prev, ...res.items] : res.items));
      if (!append) setSearch(q);
      // Populate analysis cache for newly loaded tracks
      await Promise.all(res.items.map(async (t) => {
        const cached = analysisCacheRef.current.get(t.id);
        if (!cached) {
          try {
            const data = await getTrackWithAnalysis(t.id);
            const analysis = data?.analysis;
            if (analysis) {
              setAnalysisCache((prev) => {
                const next = new Map(prev);
                next.set(t.id, analysis);
                return next;
              });
            }
          } catch (e) {
            console.error(`Failed to fetch analysis for track ${t.id}:`, e);
          }
        }
      }));
    } catch (e) {
      console.error("listTracks failed:", e);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // Persist column visibility
  useEffect(() => {
    try {
      localStorage.setItem(LS_KEY, JSON.stringify(visible));
    } catch {
      // localStorage unavailable — ignore
    }
  }, [visible]);

  // Persist user-resized column widths
  useEffect(() => {
    try {
      localStorage.setItem(COL_WIDTHS_KEY, JSON.stringify(colWidths));
    } catch {
      // localStorage unavailable — ignore
    }
  }, [colWidths]);

  // Subscribe to analysis progress events to keep the cache updated
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    (async () => {
      unlisten = await onAnalysisProgress(async (p: AnalysisProgress) => {
        // Only store completed analysis data
        if (p.stage === "complete" && p.progress >= 1.0) {
          try {
            const data = await getTrackWithAnalysis(p.track_id);
            const analysis = data?.analysis;
            if (analysis) {
              setAnalysisCache((prev) => {
                const next = new Map(prev);
                next.set(p.track_id, analysis);
                return next;
              });
            }
          } catch (e) {
            console.error(`Failed to fetch analysis for track ${p.track_id}:`, e);
          }
        }
      });
    })();
    return () => {
      unlisten?.();
    };
  }, []);

  const setColumnWidth = useCallback((key: string, px: number) => {
    setColWidths((w) => ({
      ...w,
      [key]: Math.max(MIN_COL_WIDTH, Math.round(px)),
    }));
  }, []);

  const onToggleColumn = useCallback((key: string) => {
    setVisible((v) =>
      v.includes(key) ? v.filter((k) => k !== key) : [...v, key]
    );
  }, []);

  // Reorder by click-drag on the header cells. HTML5 drag & drop is blocked
  // in the Tauri webview on Windows, and pointer capture didn't deliver
  // events reliably there either, so we handle mousedown on the cell and
  // attach plain document-level mousemove/mouseup while the button is held.
  // The insertion point is computed from the live rects of the header's own
  // children (the header is sticky and never moves), with no
  // elementFromPoint hit-testing. The new order is derived from the DOM's
  // current cell order, not from React state: state can lag the DOM by a
  // frame or more mid-drag, and comparing against a stale snapshot is what
  // previously froze the columns while the hint kept moving.
  const [dragKey, setDragKey] = useState<string | null>(null);
  const [dropHintX, setDropHintX] = useState<number | null>(null);
  const headerRef = useRef<HTMLDivElement>(null);

  const startDrag = useCallback(
    (e: React.MouseEvent<HTMLSpanElement>) => {
      if (e.button !== 0) return;
      const cell = (e.target as HTMLElement).closest(
        ".library-header-cell"
      ) as HTMLElement | null;
      const key = cell?.dataset.col;
      if (!cell || !key) return;
      e.preventDefault();

      const startX = e.clientX;
      let active = false;

      const onMove = (ev: MouseEvent) => {
        if (!active) {
          if (Math.abs(ev.clientX - startX) < 4) return; // a click, not a drag
          active = true;
          setDragKey(key);
        }
        const header = headerRef.current;
        if (!header) return;
        const headerRect = header.getBoundingClientRect();
        const cells = Array.from(header.children).filter(
          (el): el is HTMLElement =>
            el instanceof HTMLElement && el.dataset.col != null
        );
        // The DOM order is the source of truth for what is on screen.
        const domOrder = cells.map((el) => el.dataset.col as string);
        if (!domOrder.includes(key)) return;
        const without = domOrder.filter((k) => k !== key);
        // First cell whose midpoint lies right of the pointer: insert
        // before its left edge, otherwise append at the end.
        let pos = without.length;
        let hintX: number | null = null;
        for (const el of cells) {
          const col = el.dataset.col as string;
          if (col === key) continue;
          const r = el.getBoundingClientRect();
          if (ev.clientX < r.left + r.width / 2) {
            pos = without.indexOf(col);
            hintX = r.left - headerRect.left - 3;
            break;
          }
        }
        if (hintX == null) {
          const lastCell = cells[cells.length - 1];
          hintX =
            (lastCell?.getBoundingClientRect().right ?? headerRect.right) -
            headerRect.left +
            3;
        }
        const next = [...without];
        next.splice(pos, 0, key);
        const id = next.join("\u0000");
        // Compare against the live DOM order, not a remembered one: if the
        // DOM has already caught up, `next` equals it and we skip; if the
        // DOM is still behind, `next` differs and we must push.
        if (id !== domOrder.join("\u0000")) {
          setVisible(next);
        }
        setDropHintX(hintX);
      };

      const onUp = () => {
        document.removeEventListener("mousemove", onMove);
        document.removeEventListener("mouseup", onUp);
        window.removeEventListener("blur", onUp);
        if (active) {
          setDragKey(null);
          setDropHintX(null);
        }
      };

      document.addEventListener("mousemove", onMove);
      document.addEventListener("mouseup", onUp);
      window.addEventListener("blur", onUp);
    },
    []
  );

  // Resize a column by dragging the divider on the right edge of its
  // header cell. Same document-level mousemove/mouseup pattern as
  // startDrag: pointer capture and HTML5 DnD are unreliable in the Tauri
  // webview on Windows.
  const startResize = useCallback(
    (e: React.MouseEvent<HTMLSpanElement>) => {
      if (e.button !== 0) return;
      const cell = (e.target as HTMLElement).closest(
        ".library-header-cell"
      ) as HTMLElement | null;
      const key = cell?.dataset.col;
      if (!cell || !key) return;
      // Don't let the click reach the cell's own handler (reorder drag)
      e.preventDefault();
      e.stopPropagation();

      const startRect = cell.getBoundingClientRect();
      const startWidth = startRect.width;
      const startX = e.clientX;

      const onMove = (ev: MouseEvent) => {
        setColumnWidth(key, startWidth + (ev.clientX - startX));
      };
      const onUp = () => {
        document.removeEventListener("mousemove", onMove);
        document.removeEventListener("mouseup", onUp);
        window.removeEventListener("blur", onUp);
      };

      document.addEventListener("mousemove", onMove);
      document.addEventListener("mouseup", onUp);
      window.addEventListener("blur", onUp);
    },
    [setColumnWidth]
  );

  const openMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    setMenu({ x: e.clientX, y: e.clientY });
  }, []);

  // Right-click on a track row: open the track context menu
  const openTrackMenu = useCallback(
    (e: React.MouseEvent, track: Track) => {
      e.preventDefault();
      setTrackMenu({ x: e.clientX, y: e.clientY, track });
    },
    []
  );

  // Close menus on click elsewhere
  useEffect(() => {
    if (!menu && !trackMenu) return;
    const close = () => {
      setMenu(null);
      setTrackMenu(null);
    };
    window.addEventListener("click", close, { once: true });
    return () => window.removeEventListener("click", close);
  }, [menu, trackMenu]);

  const handleImport = useCallback(async () => {
    try {
      const path = await pickImportFolder();
      if (!path) return;
      setImporting(true);
      await importFolder(path);
      await refresh(search, false);
    } catch (e) {
      console.error("import failed:", e);
    } finally {
      setImporting(false);
    }
  }, [search, refresh]);

  // Import a single track (via menu "Importar pista" or dropping a track
  // file onto the library).
  const handleImportTrack = useCallback(async (path: string) => {
    try {
      await importTrack(path);
      await refresh(search, false);
    } catch (e) {
      console.error("import track failed:", e);
    }
  }, [search, refresh]);

  const handlePickImportTrack = useCallback(async () => {
    try {
      const path = await pickImportTrack();
      if (!path) return;
      await handleImportTrack(path);
    } catch (e) {
      console.error("pick track failed:", e);
    }
  }, [handleImportTrack]);

  // Load a track from the library by ID (selects it and loads it in the player)
  const loadTrackFromLibrary = useCallback(async (trackId: number) => {
    try {
      setSelectedId(trackId);
      // Get track with analysis data including waveform
      const data = await getTrackWithAnalysis(trackId);
      if (data) {
        // If track has no analysis, start analysis automatically
        if (!data.analysis) {
          try {
            const jobId = await invoke<number>('analyze_track', {
              trackId: data.track.id,
              path: data.track.path,
            });
            // Make the footer react to auto-analysis just like the context
            // menu does, so the user gets immediate visible feedback.
            onAnalysisStarted?.(data.track.title ?? basename(data.track.path));
            console.log(`Started analysis job ${jobId} for track ${data.track.id}`);
          } catch (err) {
            // A silent failure here is what made "the analysis never
            // starts" look invisible; report it through the same
            // feedback channel.
            onAnalysisFailed?.(
              `No se pudo iniciar el análisis de «${data.track.title ?? basename(data.track.path)}»`
            );
            console.error('Failed to start analysis:', err);
          }
        }
        onTrackSelect(data);
      }
    } catch (e) {
      console.error("Failed to load track from library:", e);
    }
  }, [onTrackSelect, onAnalysisStarted, onAnalysisFailed]);

  // ===== "Quitar de la colección" =====
  // The user's answer to "¿eliminar también el archivo?" is remembered in
  // localStorage so the next removal applies it without asking again.

  const applyRemoval = useCallback(
    async (track: Track, alsoDeleteFile: boolean) => {
      try {
        await removeTrackFromCollection(track.id, alsoDeleteFile);
        await refresh(search, false);
      } catch (e) {
        console.error("remove from collection failed:", e);
      }
    },
    [refresh, search]
  );

  const requestRemoveFromCollection = useCallback(
    (track: Track) => {
      const remembered = readRemoveChoice();
      if (remembered == null) {
        // No stored answer: ask the user, optionally remembering the choice
        setPendingRemoval(track);
        return;
      }
      // Answer already remembered: apply it directly, no dialog
      void applyRemoval(track, remembered);
    },
    [applyRemoval]
  );

  const handleRemoveConfirm = useCallback(
    (deleteFile: boolean, remember: boolean) => {
      const track = pendingRemoval;
      setPendingRemoval(null);
      if (!track) return;
      storeRemoveChoice(deleteFile, remember);
      void applyRemoval(track, deleteFile);
    },
    [pendingRemoval, applyRemoval]
  );

  const handleRemoveCancel = useCallback(() => {
    setPendingRemoval(null);
  }, []);

  // ===== Native drag & drop (Tauri intercepts OS drags; HTML5 events never fire) =====
  // `tauri://drag-enter` / `drag-leave` toggle a drop hint; `tauri://drag-drop`
  // carries the real file paths, which we import as single tracks.
  const [dropActive, setDropActive] = useState(false);

  useEffect(() => {
    let unlisten: Array<() => void> = [];
    let cancelled = false;

    void (async () => {
      // Tauri drag events
      const [enter, leave, drop] = await Promise.all([
        listen("tauri://drag-enter", () => setDropActive(true)),
        listen("tauri://drag-leave", () => setDropActive(false)),
        listen("tauri://drag-drop", (event) => {
          setDropActive(false);
          // Newer Tauri emits a `{ paths, position }` payload; older
          // versions emitted a bare string array. Normalize both.
          const raw = event.payload as unknown;
          const paths: string[] = Array.isArray(raw)
            ? (raw as string[])
            : ((raw as { paths?: string[] | null })?.paths ?? []);
          const audio = paths.filter(isAudioPath);
          if (audio.length === 0) return;
          audio.forEach((p) => void handleImportTrack(p));
        }),
      ]);

      // Document-level dragover/drop to accept OS file explorer drags
      const documentDragover = (e: DragEvent) => {
        e.preventDefault();
        setDropActive(true);
      };

      const documentDrop = (e: DragEvent) => {
        e.preventDefault();
        // Let Tauri handle the actual drop via its events
      };

      document.addEventListener("dragover", documentDragover);
      document.addEventListener("drop", documentDrop);

      // Wrappers so the cleanup list holds no-arg functions, like the Tauri unlisten fns.
      const removeDocumentDragover = () =>
        document.removeEventListener("dragover", documentDragover);
      const removeDocumentDrop = () =>
        document.removeEventListener("drop", documentDrop);

      if (cancelled) {
        enter();
        leave();
        drop();
        removeDocumentDragover();
        removeDocumentDrop();
        return;
      }
      unlisten = [enter, leave, drop, removeDocumentDragover, removeDocumentDrop];
    })();

    return () => {
      cancelled = true;
      unlisten.forEach((fn) => fn());
    };
  }, [handleImportTrack]);

  const colByKey = useMemo(
    () => new Map(COLUMNS.map((c) => [c.key, c] as [string, ColumnDef])),
    []
  );

  // `visible` is the order, not just the membership set: map it through
  // the registry. Filtering COLUMNS by membership would always come
  // back in registry order and silently swallow any reordering.
  const visibleCols = useMemo(
    () =>
      visible
        .map((k) => colByKey.get(k))
        .filter((c): c is ColumnDef => c !== undefined),
    [visible, colByKey]
  );
  // Fixed pixel tracks: user-resized widths win, otherwise the registry's
  // default converted to px.
  const gridTemplate = useMemo(
    () =>
      visibleCols
        .map((c) => `${colWidths[c.key] ?? defaultColWidthPx(c.width)}px`)
        .join(" "),
    [visibleCols, colWidths]
  );

  return (
    <section className="library">
      <div className="library-toolbar">
        <input
          className="library-search"
          type="search"
          placeholder="Buscar…"
          aria-label="Buscar"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void refresh(query);
          }}
        />        <button
          className="library-btn"
          onClick={() => void handleImport()}
          disabled={importing}
        >
          {importing ? "Importando…" : "Importar carpeta…"}
        </button>
        <button
          className="library-btn"
          onClick={() => void handlePickImportTrack()}
          title="Importar pista"
        >
          {importing ? "Importando…" : "Importar pista…"}
        </button>
        {/* [DEBUG] Botón temporal de análisis con ventana de progreso; se borra. */}
        <button
          className="library-btn"
          title="Lanzar análisis de todas las pistas y ver el progreso (debug)"
          onClick={() => setDebugAnalyze(true)}
        >
          Analizar
        </button>
      </div>

      <div
        className={
          "library-table" + (dropActive ? " library-table--drop-active" : "")
        }
      >
        <div
          ref={headerRef}
          className="library-header"
          style={{ gridTemplateColumns: gridTemplate }}
          onContextMenu={openMenu}
          title="Click derecho para mostrar/ocultar columnas"
        >
          {visibleCols.map((c) => (
            <span
              key={c.key}
              data-col={c.key}
              onMouseDown={startDrag}
              className={
                "library-header-cell" +
                (dragKey === c.key ? " library-header-cell--dragging" : "")
              }
              title="Arrastrá para reordenar"
            >
              <span className="library-header-cell-label">{c.label}</span>
              <span
                className="library-header-resize"
                onMouseDown={startResize}
                title="Arrastrá para redimensionar"
                aria-label={`Redimensionar columna ${c.label}`}
                role="separator"
              />
            </span>
          ))}
          {dragKey && dropHintX != null && (
            <span
              className="library-header-drop-hint"
              style={{ left: `${dropHintX}px` }}
              aria-hidden="true"
            />
          )}
        </div>

        {loading && tracks.length === 0 ? (
          <div className="library-empty">Cargando…</div>
        ) : tracks.length === 0 ? (
          <div className="library-empty">
            {total === 0
              ? "La biblioteca está vacía. Importá una carpeta para empezar."
              : "Sin resultados para la búsqueda."}
          </div>
        ) : (
          <div className="library-rows">
            {tracks.map((t) => (
              <div
                key={t.id}
                className={
                  t.id === selectedId
                    ? "library-row library-row--selected"
                    : "library-row"
                }
                style={{ gridTemplateColumns: gridTemplate }}
                onClick={() => setSelectedId(t.id)}
                onContextMenu={(e) => openTrackMenu(e, t)}
                onDoubleClick={() => loadTrackFromLibrary(t.id)}
              >
                {visibleCols.map((c) => {
                    if (c.key === "preview") {
                      // Waveform preview from analysis data. The cell has a
                      // fixed height (1.4em, same as the row's text) so
                      // showing the waveform never changes row height. The
                      // colored rendering follows the selected waveform
                      // color mode (same as the player).
                      const pv = parsedPreviews.get(t.id) ?? null;
                      if (pv) {
                        const paths = buildPreviewPaths(
                          waveformColor,
                          pv.wf,
                          pv.be
                        );
                        return (
                          <span key="preview" className="library-cell library-cell-preview">
                            <svg
                              className="library-preview-svg"
                              viewBox={`0 0 ${PREVIEW_COLS} ${PREVIEW_H}`}
                              preserveAspectRatio="none"
                              aria-hidden="true"
                              style={{ width: '100%', height: '100%' }}
                            >
                              {paths.map((p, i) => (
                                <path
                                  key={i}
                                  d={p.d}
                                  fill={p.fill}
                                  stroke={i === 0 ? p.stroke : undefined}
                                  strokeWidth={i === 0 ? 0.5 : undefined}
                                  strokeLinejoin="round"
                                />
                              ))}
                            </svg>
                          </span>
                        );
                      }
                      return (
                        <span key="preview" className="library-cell library-cell-preview">
                          {t.preview ?? ""}
                        </span>
                      );
                    }
                    const className = c.cellClassName
                      ? `library-cell ${c.cellClassName}`
                      : "library-cell";
                    return c.render
                      ? <span key={c.key} className={className}>{c.render(t)}</span>
                      : <span key={c.key} className={className}>{""}</span>;
                  })}
              </div>
            ))}
          </div>
        )}

        {total > tracks.length && (
          <button
            className="library-btn library-loadmore"
            onClick={() => void refresh(search, true)}
          >
            Cargar más ({total - tracks.length} restantes)
          </button>
        )}
      </div>

      {menu && (
        <ColumnMenu
          x={menu.x}
          y={menu.y}
          visible={visible}
          onToggle={onToggleColumn}
          onClose={() => setMenu(null)}
        />
      )}

      {trackMenu && (
        <TrackContextMenu
          x={trackMenu.x}
          y={trackMenu.y}
          track={trackMenu.track}
          onClose={() => setTrackMenu(null)}
          onAnalysisStarted={onAnalysisStarted}
          onRemoveFromCollection={(t) => {
            setTrackMenu(null);
            requestRemoveFromCollection(t);
          }}
        />
      )}

      {pendingRemoval && (
        <ConfirmDialog
          title="Quitar de la colección"
          body={`Se quitará «${pendingRemoval.title ?? pendingRemoval.path.split(/[\\/]/).filter(Boolean).pop() ?? pendingRemoval.path}» de la colección. ¿Eliminar también el archivo del disco?`}
          confirmLabel="Sí"
          cancelLabel="No"
          rememberLabel="No volver a preguntar"
          onConfirm={handleRemoveConfirm}
          onCancel={handleRemoveCancel}
        />
      )}

      {/* [DEBUG] Panel temporal de progreso del análisis; se borra. */}
      {debugAnalyze && <AnalyzeDebugPanel onClose={() => setDebugAnalyze(false)} />}
    </section>
  );
}
