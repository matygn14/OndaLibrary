import { useEffect, useRef, useState } from "react";
import type { Track } from "../types/track";
import { analyzeTrack } from "../api/analysis";

// ===== Menu model =====
// The items mirror the Rekordbox-style track context menu (see screenshot).
// Most items are not wired to actions yet: clicking an enabled item only
// closes the menu. Disabled items are rendered greyed-out and do nothing.
//
// `hasSubmenu` items show a right-pointing arrow; the actual submenu content
// will be added when the corresponding feature lands.
//
// "Quitar de la colección" is special: when `onRemoveFromCollection` is
// provided it becomes enabled and triggers that handler instead of a plain
// close.

type TrackMenuItem =
  | { type: "item"; label: string; disabled?: boolean; hasSubmenu?: boolean }
  | { type: "separator" };

const REMOVE_FROM_COLLECTION = "Quitar de la colección";

const TRACK_MENU_ITEMS: TrackMenuItem[] = [
  { type: "item", label: "Cargar", hasSubmenu: true },
  { type: "separator" },
  { type: "item", label: "Importar a la colección", disabled: true },
  { type: "item", label: "Analizar pista" },
  { type: "item", label: "Bloqueo de análisis", hasSubmenu: true },
  { type: "separator" },
  { type: "item", label: "Agregar a playlist", hasSubmenu: true },
  { type: "item", label: "Agregar a lista de etiquetas" },
  { type: "item", label: "Recargar etiquetas" },
  { type: "item", label: "Obtener info de iTunes" },
  { type: "item", label: "Tipo de pista", hasSubmenu: true, disabled: true },
  { type: "separator" },
  { type: "item", label: "Exportar pista", hasSubmenu: true },
  { type: "separator" },
  { type: "item", label: "Carga automática de Hot Cue" },
  { type: "item", label: "Restablecer cuenta de reproducción DJ" },
  { type: "item", label: "Agregar nuevos datos de análisis", disabled: true },
  { type: "item", label: "Convertir Cues de memoria en Hot Cues" },
  { type: "item", label: "Ordenar Hot Cues por tiempo" },
  { type: "separator" },
  { type: "item", label: "Quitar de playlist", disabled: true },
  { type: "item", label: REMOVE_FROM_COLLECTION },
  { type: "item", label: "Quitar del historial", disabled: true },
  { type: "separator" },
  { type: "item", label: "Mostrar información" },
  { type: "item", label: "Mostrar en el Explorador" },
  { type: "separator" },
  { type: "item", label: "Información de la pista", hasSubmenu: true },
  { type: "item", label: "Agregar al catálogo de pedidos", disabled: true },
];

// ===== Component =====

export interface TrackMenuState {
  x: number;
  y: number;
  track: Track;
}

export default function TrackContextMenu({
  x,
  y,
  track,
  onClose,
  onAnalysisStarted,
  onRemoveFromCollection,
}: {
  x: number;
  y: number;
  track: Track;
  onClose: () => void;
  /** Notifies the parent (footer) that a track analysis just started. */
  onAnalysisStarted?: (trackTitle: string) => void;
  /** Enables "Quitar de la colección"; when omitted the item is disabled. */
  onRemoveFromCollection?: (track: Track) => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [analyzing, setAnalyzing] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Close on Escape
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  // Keep the menu fully inside the viewport without a scrollbar.
  // 1. Open downward at full size if there is room below the cursor.
  // 2. Otherwise flip upward if the full menu fits above the cursor.
  // 3. Otherwise shrink the menu proportionally (--tctx-scale) so it fits
  //    into the largest available space, pinned to the viewport edge.
  // 4. Only in a very small window (< ~half the menu height) fall back to a
  //    capped height with an internal scroll.
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const GAP = 8;
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    // Natural content height at full scale (border included), no cap
    const prevMaxHeight = el.style.maxHeight;
    const prevScale = el.style.getPropertyValue("--tctx-scale");
    el.style.maxHeight = "none";
    el.style.removeProperty("--tctx-scale");
    const H = el.scrollHeight + 2;
    const W = el.offsetWidth;
    el.style.maxHeight = prevMaxHeight;
    if (prevScale) el.style.setProperty("--tctx-scale", prevScale);
    else el.style.removeProperty("--tctx-scale");

    // Horizontal clamp
    el.style.left = `${Math.min(x, Math.max(GAP, vw - W - GAP))}px`;

    const spaceDown = vh - GAP - y;
    const spaceUp = y - GAP;

    let scale = 1;
    let top = y;
    if (spaceDown >= H) {
      top = y;
    } else if (spaceUp >= H) {
      top = y - H;
    } else {
      const space = Math.max(spaceDown, spaceUp);
      if (space < H * 0.55) {
        // Very small window: cap the height and allow scrolling
        const cap = Math.max(space, 0);
        el.style.maxHeight = `${cap}px`;
        el.style.overflowY = "auto";
        el.style.top = `${spaceDown >= spaceUp ? Math.max(GAP, y) : GAP}px`;
        return;
      }
      scale = space / H;
      el.style.overflowY = "hidden";
      if (spaceDown >= spaceUp) top = y; // pinned to the bottom edge
      else top = GAP; // pinned to the top edge
    }

    el.style.maxHeight = "none";
    if (scale < 1) el.style.setProperty("--tctx-scale", scale.toFixed(3));
    else el.style.removeProperty("--tctx-scale");
    el.style.top = `${top}px`;
  }, [x, y]);

  const handleAnalyzeTrack = async () => {
    if (!track.path) {
      setError("La pista no tiene ruta para analizar");
      return;
    }
    setError(null);
    setAnalyzing(true);
    try {
      const jobId = await analyzeTrack(track.id, track.path);
      console.log(`Started analysis job ${jobId} for track ${track.id}`);
      // Hacer visible en el footer que el análisis arrancó, aunque aún no lleguen
      // los eventos de progreso.
      onAnalysisStarted?.(track.title ?? basename(track.path));
      // Progress (y cualquier fallo posterior) se muestra en la barra de estado.
      onClose();
    } catch (err) {
      console.error("Failed to start analysis:", err);
      setError(`Error al iniciar el análisis: ${err instanceof Error ? err.message : String(err)}`);
      setAnalyzing(false);
      // El menú se queda abierto para que el usuario vea el error.
    }
  };

  return (
    <div
      ref={ref}
      className="tctx-menu"
      role="menu"
      style={{ left: x, top: y }}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div className="tctx-header" title={track.path}>
        {track.title ?? basename(track.path)}
      </div>
      {error && <div className="tctx-error">{error}</div>}
      {TRACK_MENU_ITEMS.map((item, i) => {
        if (item.type === "separator") {
          return <div key={`sep-${i}`} className="tctx-sep" />;
        }
        const isAnalyze = item.label === "Analizar pista";
        return (
          <button
            key={item.label}
            type="button"
            role="menuitem"
            className={
              "tctx-item" + (item.disabled ? " tctx-item--disabled" : "")
            }
            disabled={
              item.disabled ||
              (isAnalyze && (analyzing || !!error))
            }
            onClick={async () => {
              if (isAnalyze) {
                await handleAnalyzeTrack();
                return;
              }
              if (
                item.label === REMOVE_FROM_COLLECTION &&
                onRemoveFromCollection
              ) {
                onRemoveFromCollection(track);
              }
              onClose();
            }}
          >
            <span className="tctx-label">
              {isAnalyze && analyzing ? "Analizando…" : item.label}
            </span>
            {item.hasSubmenu && <span className="tctx-arrow">▸</span>}
          </button>
        );
      })}
    </div>
  );
}

function basename(p: string) {
  return p.split(/[\\/]/).filter(Boolean).pop() ?? p;
}
