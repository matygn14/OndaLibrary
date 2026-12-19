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
  { type: "item", label: "Load", hasSubmenu: true },
  { type: "separator" },
  { type: "item", label: "Import To Collection", disabled: true },
  { type: "item", label: "Analyze Track" },
  { type: "item", label: "Analysis Lock", hasSubmenu: true },
  { type: "separator" },
  { type: "item", label: "Add To Playlist", hasSubmenu: true },
  { type: "item", label: "Add To Tag List" },
  { type: "item", label: "Reload Tag" },
  { type: "item", label: "Get Info from iTunes" },
  { type: "item", label: "Track Type", hasSubmenu: true, disabled: true },
  { type: "separator" },
  { type: "item", label: "Export Track", hasSubmenu: true },
  { type: "separator" },
  { type: "item", label: "Auto Load Hot Cue" },
  { type: "item", label: "Reset DJ Play Count" },
  { type: "item", label: "Add New Analysis Data", disabled: true },
  { type: "item", label: "Convert Memory Cues to Hot Cues" },
  { type: "item", label: "Sort Hot Cues by time" },
  { type: "separator" },
  { type: "item", label: "Remove from Playlist", disabled: true },
  { type: "item", label: "Remove from Collection", disabled: true },
  { type: "item", label: "Remove from History", disabled: true },
  { type: "separator" },
  { type: "item", label: "Show information" },
  { type: "item", label: "Show in Explorer" },
  { type: "separator" },
  { type: "item", label: "Track information", hasSubmenu: true },
  { type: "item", label: "Add To Request Catalog", disabled: true },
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

  // Clamp into the viewport after mount
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    if (r.right > window.innerWidth - 8) {
      el.style.left = `${Math.max(8, window.innerWidth - r.width - 8)}px`;
    }
    if (r.bottom > window.innerHeight - 8) {
      el.style.top = `${Math.max(8, window.innerHeight - r.height - 8)}px`;
    }
  }, []);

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
