import { useState, useRef, useEffect } from "react";

const fmt = (ms: number) => {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

type MenuOption = "grid" | "cue" | "transporte";

export default function Player() {
  const [playing, setPlaying] = useState(false);
  const [positionMs, setPositionMs] = useState(0);
  const [cuePositionMs, setCuePositionMs] = useState<number | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [selectedMenu, setSelectedMenu] = useState<MenuOption>("grid");
  const menuRef = useRef<HTMLDivElement>(null);

  const handlePlayPause = () => setPlaying(!playing);

  /** CUE: paused → marca el punto actual; playing → vuelve al punto marcado. */
  const handleCue = () => {
    if (playing) {
      if (cuePositionMs != null) {
        setPositionMs(cuePositionMs);
      }
    } else {
      setCuePositionMs(positionMs);
    }
  };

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

  const menuLabels: Record<MenuOption, string> = {
    grid: "Grid",
    cue: "Cue",
    transporte: "Transporte",
  };

  return (
    <section className="player">
      <div className="player-info">
        <div className="player-artwork" aria-hidden="true"></div>
        <div className="player-meta">
          <div className="player-title">—</div>
          <div className="player-artist">Sin pista cargada</div>
        </div>
      </div>

      <div className="player-waveform">
        {/* Placeholder waveform; will be replaced by real analysis data */}
        <div className="player-progress">
          <div
            className="player-progress-fill"
            style={{ width: `${Math.min(positionMs, 100)}%` }}
          />
        </div>
      </div>

      <div className="player-controls">
        {/* Left section: Transport controls */}
        <div className="player-controls-left">
          <span className="player-time">{fmt(positionMs)}</span>
          <button
            className="player-btn player-btn-play"
            onClick={handlePlayPause}
            aria-label={playing ? "Pausar" : "Reproducir"}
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
        <span className="player-time">{fmt(0)} </span>
        <div className="player-bpm">
          <label>BPM</label>
          <input type="number" defaultValue="128" min="40" max="220" />
        </div>
        <div className="player-key">
          <label>Key</label>
          <input type="text" defaultValue="8A" size={4} />
        </div>
      </div>
    </section>
  );
}