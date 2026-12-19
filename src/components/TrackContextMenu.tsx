import { useEffect, useRef } from "react";
import type { Track } from "../types/track";

// ===== Menu model =====
// The items mirror the Rekordbox-style track context menu (see screenshot).
// Actions are NOT implemented yet: clicking an enabled item only closes the
// menu. Disabled items are rendered greyed-out and do nothing.
//
// `hasSubmenu` items show a right-pointing arrow; the actual submenu content
// will be added when the corresponding feature lands.

type TrackMenuItem =
  | { type: "item"; label: string; disabled?: boolean; hasSubmenu?: boolean }
  | { type: "separator" };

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
  { type: "item", label: "Quitar de la colección", disabled: true },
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
}: {
  x: number;
  y: number;
  track: Track;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);

  // Close on Escape
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  // Keep the menu fully inside the viewport without a scrollbar.
  // Strategy: open downward if it fits, otherwise flip upward. If the full
  // menu does not fit in either direction, retry with the compact size
  // (.tctx-menu--compact). Only as a last resort (very small window) pin
  // the menu to the bottom of the viewport with a capped height.
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const GAP = 8;
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    // Natural content box height (border included), ignoring any cap
    const measure = () => {
      const prevMaxHeight = el.style.maxHeight;
      el.style.maxHeight = "none";
      const h = el.scrollHeight + 2; // +2px for the border
      const w = el.offsetWidth;
      el.style.maxHeight = prevMaxHeight;
      return { h, w };
    };

    const { h: normalH, w } = measure();
    const left = Math.min(x, Math.max(GAP, vw - w - GAP));
    el.style.left = `${left}px`;

    const down = y + normalH + GAP <= vh;
    const up = y - normalH - GAP >= 0;

    if (down || up) {
      el.classList.remove("tctx-menu--compact");
      el.style.maxHeight = "none";
      el.style.top = `${down ? y : y - normalH}px`;
      return;
    }

    // Not enough room: retry with the compact variant
    el.classList.add("tctx-menu--compact");
    const { h: compactH } = measure();
    const cDown = y + compactH + GAP <= vh;
    const cUp = y - compactH - GAP >= 0;

    if (cDown || cUp) {
      el.style.maxHeight = "none";
      el.style.top = `${cDown ? y : y - compactH}px`;
      return;
    }

    // Last resort (very small window): pin to the bottom with a cap
    const cap = vh - 2 * GAP;
    el.style.maxHeight = `${cap}px`;
    el.style.top = `${vh - cap - GAP}px`;
  }, [x, y]);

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
      {TRACK_MENU_ITEMS.map((item, i) => {
        if (item.type === "separator") {
          return <div key={`sep-${i}`} className="tctx-sep" />;
        }
        return (
          <button
            key={item.label}
            type="button"
            role="menuitem"
            className={
              "tctx-item" + (item.disabled ? " tctx-item--disabled" : "")
            }
            disabled={item.disabled}
            onClick={onClose}
          >
            <span className="tctx-label">{item.label}</span>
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
