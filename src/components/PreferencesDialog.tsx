import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import type { AppConfig, AudioDevice } from "../types/settings";
import * as s from "../api/settings";

// ===== Options (must match Rust-side validation in commands/settings.rs) =====

const SAMPLE_RATES = [44100, 48000, 88200, 96000];
const BUFFER_SIZES = [256, 512, 1024, 2048];
const GAIN_MIN = 0;
const GAIN_MAX = 2;
const THREADS_MIN = 1;
const THREADS_MAX = 16;
const PRIORITIES = [
  { value: "low", label: "Baja" },
  { value: "normal", label: "Normal" },
  { value: "high", label: "Alta" },
];
const EXPORT_TARGETS = [
  { value: "usb", label: "USB (carpetas)" },
  { value: "rekordbox", label: "Rekordbox (XML)" },
  { value: "serato", label: "Serato (crate)" },
  { value: "traktor", label: "Traktor (NML)" },
  { value: "engine", label: "Engine DJ" },
];
const CONVERT_FORMATS = [
  { value: "", label: "Sin conversión" },
  { value: "mp3", label: "MP3" },
  { value: "aac", label: "AAC" },
  { value: "flac", label: "FLAC" },
  { value: "wav", label: "WAV" },
];
const HOTKEYS = [
  { value: "", label: "Sin atajo personalizado" },
  { value: "Alt+G", label: "Alt+G" },
  { value: "Ctrl+G", label: "Ctrl+G" },
  { value: "Shift+G", label: "Shift+G" },
  { value: "Ctrl+Shift+G", label: "Ctrl+Shift+G" },
];
const WAVEFORM_ZOOM_MIN = 1;
const WAVEFORM_ZOOM_MAX = 16;

// ===== Main categories + sub-tabs (inverted Rekordbox layout:
// main categories across the top, sub-tabs directly beneath) =====

interface SubTab {
  id: string;
  label: string;
}
interface MainCat {
  id: string;
  label: string;
  subs: SubTab[];
}

const MAIN_CATS: MainCat[] = [
  {
    id: "visualizacion",
    label: "Visualización",
    subs: [
      { id: "pantalla", label: "Pantalla" },
      { id: "onda", label: "Onda" },
    ],
  },
  {
    id: "audio",
    label: "Audio",
    subs: [
      { id: "salida", label: "Salida" },
      { id: "rendimiento", label: "Rendimiento" },
    ],
  },
  {
    id: "analisis",
    label: "Análisis",
    subs: [
      { id: "desempeno", label: "Desempeño" },
      { id: "importacion", label: "Importación" },
    ],
  },
  {
    id: "dj",
    label: "DJ System",
    subs: [{ id: "exportacion", label: "Exportación" }],
  },
  {
    id: "teclado",
    label: "Teclado",
    subs: [{ id: "atajos", label: "Atajos" }],
  },
  {
    id: "avanzado",
    label: "Avanzado",
    subs: [{ id: "carpetas", label: "Carpetas" }],
  },
];

interface PreferencesDialogProps {
  open: boolean;
  onClose: () => void;
}

export default function PreferencesDialog({
  open,
  onClose,
}: PreferencesDialogProps) {
  const [settings, setSettings] = useState<AppConfig | null>(null);
  const [devices, setDevices] = useState<AudioDevice[]>([]);
  const [main, setMain] = useState(MAIN_CATS[0].id);
  const [sub, setSub] = useState(MAIN_CATS[0].subs[0].id);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [newFolder, setNewFolder] = useState("");
  const loadedRef = useRef(false);

  // Load settings + devices when the dialog opens.
  useEffect(() => {
    if (!open) {
      loadedRef.current = false;
      return;
    }
    if (loadedRef.current) return;
    loadedRef.current = true;
    let cancelled = false;
    (async () => {
      try {
        const [cfg, devs] = await Promise.all([
          s.getSettings(),
          s.getAudioDevices(),
        ]);
        if (cancelled) return;
        setSettings(cfg);
        setDevices(devs);
      } catch (e) {
        if (!cancelled) setError(`No se pudieron cargar las preferencias: ${e}`);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [open]);

  // Close on Escape.
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  // When the main category changes, reset the sub-tab to its first entry.
  const selectMain = useCallback((id: string) => {
    setMain(id);
    const cat = MAIN_CATS.find((c) => c.id === id);
    if (cat && cat.subs[0]) setSub(cat.subs[0].id);
  }, []);

  // Persist a single change: call the backend setter, then mirror the value
  // into local state only on success so the UI always reflects what is saved.
  const update = useCallback(
    async (setter: () => Promise<void>, mutate: (c: AppConfig) => AppConfig) => {
      setSaved(false);
      try {
        await setter();
        setSettings((prev) => (prev ? mutate(prev) : prev));
        setError(null);
        setSaved(true);
      } catch (e) {
        setError(`Error al guardar: ${e}`);
      }
    },
    []
  );

  if (!open) return null;

  const activeCat = MAIN_CATS.find((c) => c.id === main) ?? MAIN_CATS[0];

  const panel = (cfg: AppConfig): ReactNode => {
    switch (sub) {
      case "pantalla":
        return (
          <div className="prefs-section">
            <Toggle
              checked={cfg.ui.show_beat_markers}
              label="Mostrar marcas de beatgrid en la onda"
              hint="Marca los tiempos y bajadas en la forma de onda del reproductor."
              onChange={(v) =>
                update(
                  () => s.setShowBeatMarkers(v),
                  (c) => ({ ...c, ui: { ...c.ui, show_beat_markers: v } })
                )
              }
            />
          </div>
        );
      case "onda":
        return (
          <div className="prefs-section">
            <Slider
              label="Zoom de la onda"
              value={cfg.ui.waveform_zoom}
              min={WAVEFORM_ZOOM_MIN}
              max={WAVEFORM_ZOOM_MAX}
              step={1}
              display={`${cfg.ui.waveform_zoom} px/beat`}
              onCommit={(v) =>
                update(
                  () => s.setWaveformZoom(v),
                  (c) => ({ ...c, ui: { ...c.ui, waveform_zoom: v } })
                )
              }
            />
          </div>
        );
      case "atajos":
        return (
          <div className="prefs-section">
            <Field
              label="Ir al próximo tiempo (downbeat)"
              hint="Atajo para saltar al downbeat siguiente durante la vista previa."
            >
              <Select
                value={cfg.hotkeys.next_downbeat}
                onChange={(h) =>
                  update(
                    () => s.setNextDownbeatHotkey(h),
                    (c) => ({ ...c, hotkeys: { ...c.hotkeys, next_downbeat: h } })
                  )
                }
                options={HOTKEYS}
              />
            </Field>
          </div>
        );
      case "salida":
        return (
          <div className="prefs-section">
            <Field
              label="Dispositivo de salida"
              hint="Selecciona la tarjeta de audio para la vista previa."
            >
              <Select
                value={cfg.audio.device_name ?? ""}
                onChange={(deviceId) =>
                  update(
                    async () => {
                      await s.setAudioDevice(deviceId);
                      if (deviceId) await s.setAudioOutputDevice(deviceId);
                    },
                    (c) => ({
                      ...c,
                      audio: {
                        ...c.audio,
                        device_name: deviceId || null,
                      },
                    })
                  )
                }
                options={[
                  { value: "", label: "Predeterminado del sistema" },
                  ...devices.map((d) => ({
                    value: d.name,
                    label: d.is_default ? `${d.name} (predeterminado)` : d.name,
                  })),
                ]}
              />
            </Field>
            <Toggle
              checked={cfg.audio.use_asio}
              label="Usar ASIO (Windows)"
              hint="Activar el backend ASIO de baja latencia para la vista previa."
              onChange={(v) =>
                update(
                  () => s.setUseAsio(v),
                  (c) => ({ ...c, audio: { ...c.audio, use_asio: v } })
                )
              }
            />
            <Slider
              label="Ganancia master"
              value={cfg.audio.master_gain}
              min={GAIN_MIN}
              max={GAIN_MAX}
              step={0.05}
              display={`${cfg.audio.master_gain.toFixed(2)}×`}
              onCommit={(v) =>
                update(
                  () => s.setMasterGain(v),
                  (c) => ({ ...c, audio: { ...c.audio, master_gain: v } })
                )
              }
            />
          </div>
        );
      case "rendimiento":
        return (
          <div className="prefs-section">
            <Field label="Tasa de muestreo">
              <Select
                value={String(cfg.audio.sample_rate)}
                onChange={(rate) =>
                  update(
                    () => s.setSampleRate(Number(rate)),
                    (c) => ({
                      ...c,
                      audio: { ...c.audio, sample_rate: Number(rate) },
                    })
                  )
                }
                options={SAMPLE_RATES.map((r) => ({
                  value: String(r),
                  label: `${(r / 1000).toFixed(1).replace(".0", "")} kHz`,
                }))}
              />
            </Field>
            <Field
              label="Tamaño de buffer"
              hint="Menor buffer = menor latencia, pero más exigencia de CPU."
            >
              <Select
                value={String(cfg.audio.buffer_size)}
                onChange={(b) =>
                  update(
                    () => s.setBufferSize(Number(b)),
                    (c) => ({ ...c, audio: { ...c.audio, buffer_size: Number(b) } })
                  )
                }
                options={BUFFER_SIZES.map((b) => ({
                  value: String(b),
                  label: `${b} frames`,
                }))}
              />
            </Field>
          </div>
        );
      case "desempeno":
        return (
          <div className="prefs-section">
            <Slider
              label="Hilos de análisis"
              value={cfg.analysis.thread_count}
              min={THREADS_MIN}
              max={THREADS_MAX}
              step={1}
              display={`${cfg.analysis.thread_count}`}
              onCommit={(v) =>
                update(
                  () => s.setAnalysisThreads(v),
                  (c) => ({
                    ...c,
                    analysis: { ...c.analysis, thread_count: v },
                  })
                )
              }
            />
            <Field
              label="Prioridad de los hilos"
              hint="Determina cómo compite el análisis con otras tareas del sistema."
            >
              <Select
                value={cfg.analysis.priority}
                onChange={(p) =>
                  update(
                    () => s.setAnalysisPriority(p),
                    (c) => ({
                      ...c,
                      analysis: { ...c.analysis, priority: p },
                    })
                  )
                }
                options={PRIORITIES}
              />
            </Field>
          </div>
        );
      case "importacion":
        return (
          <div className="prefs-section">
            <Toggle
              checked={cfg.library.auto_analyze_on_import}
              label="Analizar automáticamente al importar"
              hint="Al importar pistas, lanzar el análisis de BPM, tonalidad y rejilla sin pedirlo."
              onChange={(v) =>
                update(
                  () => s.setAutoAnalyze(v),
                  (c) => ({
                    ...c,
                    library: { ...c.library, auto_analyze_on_import: v },
                  })
                )
              }
            />
          </div>
        );
      case "carpetas":
        return (
          <div className="prefs-section">
            <Field
              label="Carpetas vigiladas"
              hint="OndaLibrary observa estas carpetas para detectar pistas nuevas o modificadas."
            >
              <div className="prefs-folder-list">
                {cfg.library.watch_folders.length === 0 && (
                  <p className="prefs-empty">Ninguna carpeta vigilada.</p>
                )}
                {cfg.library.watch_folders.map((folder) => (
                  <div className="prefs-folder-row" key={folder}>
                    <span className="prefs-folder-path">{folder}</span>
                    <button
                      type="button"
                      className="prefs-icon-btn"
                      title="Quitar carpeta"
                      onClick={() =>
                        update(
                          () => s.removeWatchFolder(folder),
                          (c) => ({
                            ...c,
                            library: {
                              ...c.library,
                              watch_folders: c.library.watch_folders.filter(
                                (f) => f !== folder
                              ),
                            },
                          })
                        )
                      }
                    >
                      ✕
                    </button>
                  </div>
                ))}
              </div>
            </Field>
            <Field label="Añadir carpeta">
              <div className="prefs-add-row">
                <input
                  type="text"
                  className="prefs-input"
                  placeholder="C:\Música\DJ\Nuevo"
                  value={newFolder}
                  onChange={(e) => setNewFolder(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && newFolder.trim()) {
                      void update(
                        () => s.addWatchFolder(newFolder.trim()),
                        (c) =>
                          c.library.watch_folders.includes(newFolder.trim())
                            ? c
                            : {
                                ...c,
                                library: {
                                  ...c.library,
                                  watch_folders: [
                                    ...c.library.watch_folders,
                                    newFolder.trim(),
                                  ],
                                },
                              }
                      ).then(() => setNewFolder(""));
                    }
                  }}
                />
                <button
                  type="button"
                  className="prefs-btn"
                  disabled={!newFolder.trim()}
                  onClick={() =>
                    void update(
                      () => s.addWatchFolder(newFolder.trim()),
                      (c) =>
                        c.library.watch_folders.includes(newFolder.trim())
                          ? c
                          : {
                              ...c,
                              library: {
                                ...c.library,
                                watch_folders: [
                                  ...c.library.watch_folders,
                                  newFolder.trim(),
                                ],
                              },
                            }
                    ).then(() => setNewFolder(""))
                  }
                >
                  Añadir
                </button>
              </div>
            </Field>
          </div>
        );
      case "exportacion":
        return (
          <div className="prefs-section">
            <Field
              label="Destino de exportación predeterminado"
              hint="Formato que usan los botones de exportación por defecto."
            >
              <Select
                value={cfg.export.default_target}
                onChange={(t) =>
                  update(
                    () => s.setExportTarget(t),
                    (c) => ({ ...c, export: { ...c.export, default_target: t } })
                  )
                }
                options={EXPORT_TARGETS}
              />
            </Field>
            <Toggle
              checked={cfg.export.copy_files}
              label="Copiar archivos al exportar"
              hint="Duplica los archivos de audio en el destino en vez de escribir solo referencias."
              onChange={(v) =>
                update(
                  () => s.setExportCopyFiles(v),
                  (c) => ({ ...c, export: { ...c.export, copy_files: v } })
                )
              }
            />
            <Field label="Convertir a formato">
              <Select
                value={cfg.export.convert_format ?? ""}
                onChange={(f) =>
                  update(
                    () => s.setExportConvertFormat(f || null),
                    (c) => ({
                      ...c,
                      export: { ...c.export, convert_format: f || null },
                    })
                  )
                }
                options={CONVERT_FORMATS}
              />
            </Field>
          </div>
        );
      default:
        return null;
    }
  };

  return (
    <div className="prefs-overlay" onMouseDown={onClose}>
      <div
        className="prefs-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Preferencias"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <header className="prefs-header">
          <h2>Preferencias</h2>
          <button
            type="button"
            className="prefs-close"
            onClick={onClose}
            aria-label="Cerrar"
          >
            ✕
          </button>
        </header>

        {/* Row 1: main categories (was the left sidebar in the reference) */}
        <div className="prefs-main-tabs" role="tablist">
          {MAIN_CATS.map((cat) => (
            <button
              key={cat.id}
              type="button"
              role="tab"
              aria-selected={main === cat.id}
              className={`prefs-main-tab ${main === cat.id ? "active" : ""}`}
              onClick={() => selectMain(cat.id)}
            >
              {cat.label}
            </button>
          ))}
        </div>

        {/* Row 2: sub-tabs under the selected main category */}
        <div className="prefs-sub-tabs" role="tablist">
          {activeCat.subs.map((st) => (
            <button
              key={st.id}
              type="button"
              role="tab"
              aria-selected={sub === st.id}
              className={`prefs-sub-tab ${sub === st.id ? "active" : ""}`}
              onClick={() => setSub(st.id)}
            >
              {st.label}
            </button>
          ))}
        </div>

        <div className="prefs-body">
          {settings ? (
            panel(settings)
          ) : (
            <p className="prefs-empty">Cargando preferencias…</p>
          )}
        </div>

        <footer className="prefs-footer">
          <span className="prefs-status">
            {error ?? (saved ? "Cambios guardados" : "")}
          </span>
          <button type="button" className="prefs-btn" onClick={onClose}>
            Cerrar
          </button>
        </footer>
      </div>
    </div>
  );
}

// ===== Small presentational controls =====

interface Option {
  value: string;
  label: string;
}

function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <div className="prefs-field">
      <label className="prefs-field-label">{label}</label>
      {children}
      {hint && <p className="prefs-hint">{hint}</p>}
    </div>
  );
}

function Select({
  value,
  onChange,
  options,
}: {
  value: string;
  onChange: (value: string) => void;
  options: Option[];
}) {
  return (
    <select
      className="prefs-select"
      value={value}
      onChange={(e) => onChange(e.target.value)}
    >
      {options.map((o) => (
        <option key={o.value || "default"} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  );
}

function Toggle({
  checked,
  label,
  hint,
  onChange,
}: {
  checked: boolean;
  label: string;
  hint?: string;
  onChange: (value: boolean) => void;
}) {
  return (
    <div className="prefs-field">
      <label className="prefs-toggle">
        <input
          type="checkbox"
          checked={checked}
          onChange={(e) => onChange(e.target.checked)}
        />
        <span className="prefs-toggle-box" aria-hidden="true">
          {checked ? "✓" : ""}
        </span>
        <span className="prefs-toggle-label">{label}</span>
      </label>
      {hint && <p className="prefs-hint">{hint}</p>}
    </div>
  );
}

function Slider({
  label,
  value,
  min,
  max,
  step,
  display,
  onCommit,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  display: string;
  onCommit: (value: number) => void;
}) {
  const [draft, setDraft] = useState(value);
  // Keep the draft synced when the persisted value changes from elsewhere.
  useEffect(() => {
    setDraft(value);
  }, [value]);

  return (
    <div className="prefs-field">
      <div className="prefs-slider-head">
        <label className="prefs-field-label">{label}</label>
        <span className="prefs-slider-value">{display}</span>
      </div>
      <input
        type="range"
        className="prefs-slider"
        min={min}
        max={max}
        step={step}
        value={draft}
        onChange={(e) => setDraft(Number(e.target.value))}
        onPointerUp={() => onCommit(draft)}
        onBlur={() => onCommit(draft)}
      />
    </div>
  );
}
