import { useCallback, useEffect, useRef, useState } from "react";
import TopMenuBar, { MenuAction } from "./components/TopMenuBar";
import Player from "./components/Player";
import Library from "./components/Library";
import PreferencesDialog from "./components/PreferencesDialog";
import { listTracks, importTrack, importFolder, pickImportFolder, pickImportTrack, importRekordboxXml } from "./api/library";
import { getSettings } from "./api/settings";
import { analyzeBatch, onAnalysisProgress } from "./api/analysis";
import type { AnalysisProgress } from "./types/analysis";
import type { TrackWithAnalysis } from "./types/track";
import "./App.css";

function App() {
  const [menuMsg, setMenuMsg] = useState<string | null>(null);
  const [analyzing, setAnalyzing] = useState(false);
  const [progressMsg, setProgressMsg] = useState("");
  const [progress, setProgress] = useState(0);
  const [prefsOpen, setPrefsOpen] = useState(false);
  const [playerTrack, setPlayerTrack] = useState<TrackWithAnalysis | null>(null);
  const [debugEnabled, setDebugEnabled] = useState(false);
  const unlistenRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    onAnalysisProgress((p: AnalysisProgress) => {
      setProgress(p.progress);
      if (p.stage === "complete" || p.message.startsWith("Failed")) {
        setAnalyzing(false);
        setProgressMsg(p.message.startsWith("Failed") ? p.message : "Análisis completado");
      } else {
        // Any non-terminal event (including the 0.0 start event) flips the footer
        // into the analyzing state so progress feedback is visible immediately.
        setAnalyzing(true);
        setProgressMsg(`${p.message} (${Math.round(p.progress * 100)}%)`);
      }
    })
      .then((unlisten) => {
        unlistenRef.current = unlisten;
      })
      .catch((err) => {
        // A silent failure here means no analysis events ever reach the UI; surface it.
        console.error("No se pudo suscribir a los eventos de análisis:", err);
        setMenuMsg("No se habilitó la barra de progreso de análisis");
      });

    // Listen for settings updates to apply UI scaling dynamically
    const handleSettingsUpdated = async () => {
      try {
        const cfg = await getSettings();
        const root = document.documentElement;
        root.style.setProperty('--ui-text-size', `${cfg.ui.text_size}px`);
        root.style.setProperty('--ui-line-height', String(cfg.ui.line_height));
      } catch (e) {
        console.error("Failed to load settings for UI scaling:", e);
      }
    };

    window.addEventListener("onda:settings-updated", handleSettingsUpdated);
    return () => {
      unlistenRef.current?.();
      window.removeEventListener("onda:settings-updated", handleSettingsUpdated);
    };
  }, []);

  const handleAnalyzeLibrary = useCallback(async (force: boolean) => {
    setAnalyzing(true);
    setProgress(0);
    setProgressMsg("Buscando pistas a analizar…");
    try {
      const unanalyzed = await listTracks({ has_analysis: false }, {
        offset: 0,
        limit: 10000,
      });
      const all = await listTracks({}, { offset: 0, limit: 10000 });
      const ids = (force
        ? all.items
        : unanalyzed.items
      ).map((t) => t.id);
      if (ids.length === 0) {
        setProgressMsg(
          force
            ? "No hay pistas en la biblioteca para analizar"
            : "Todas las pistas ya fueron analizadas"
        );
        setAnalyzing(false);
        return;
      }
      await analyzeBatch(ids, force);
      setProgressMsg(`Analizando ${ids.length} pista(s)…`);
    } catch (e) {
      setAnalyzing(false);
      setProgress(0);
      setProgressMsg(`Error al iniciar análisis: ${e}`);
    }
  }, []);

  const handleAnalyzeTrackStarted = useCallback((trackTitle: string) => {
    setAnalyzing(true);
    setProgress(0);
    setProgressMsg(`Analizando «${trackTitle}»…`);
  }, []);

  // Analysis failed to start (e.g. worker not initialized): stop the
  // spinner and keep the error visible in the footer.
  const handleAnalyzeTrackFailed = useCallback((message: string) => {
    setAnalyzing(false);
    setProgress(0);
    setProgressMsg("");
    setMenuMsg(message);
  }, []);

  const handleAction = async (action: MenuAction) => {
    switch (action) {
      case "analyze-library":
        void handleAnalyzeLibrary(false);
        return;
      case "analyze-library-force":
        void handleAnalyzeLibrary(true);
        return;
      case "preferences":
        setPrefsOpen(true);
        return;
      case "import-track": {
        void pickImportTrack().then((path) => {
          if (path) {
            void importTrack(path);
            setMenuMsg(`Importando pista: ${path}`);
          }
        });
        return;
      }
      case "import-folder": {
        void pickImportFolder().then((path) => {
          if (path) {
            void importFolder(path);
            setMenuMsg(`Importando carpeta: ${path}`);
          }
        });
        return;
      }
      case "import-playlist": {
        const { open } = await import('@tauri-apps/plugin-dialog');
        const path = await open({
          title: "Seleccionar archivo XML de Rekordbox",
          filters: [{ name: "Archivos XML", extensions: ["xml"] }],
        });
        if (path) {
          void importRekordboxXml(path);
          setMenuMsg(`Importando lista de reproducción: ${path}`);
        }
        return;
      }
      default:
        setMenuMsg(`Menú: ${action} (pendiente de implementar)`);
    }
  };

  // Ctrl+, opens the Preferences dialog (matches the Archivo menu shortcut).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.shiftKey && (e.key === "," || e.code === "Comma")) {
        e.preventDefault();
        setPrefsOpen(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="app">
      <TopMenuBar onAction={handleAction} />
      <div className="main">
        <Player trackId={undefined} trackData={playerTrack as TrackWithAnalysis | undefined} debugEnabled={debugEnabled} />
        <Library onTrackSelect={setPlayerTrack} onAnalysisStarted={handleAnalyzeTrackStarted} onAnalysisFailed={handleAnalyzeTrackFailed} />
      </div>
      <footer className="status-bar">
        <span className="status-bar-text">
          {analyzing ? progressMsg || "Analizando…" : menuMsg ?? "Listo"}
        </span>
        {analyzing && (
          <div
            className="status-bar-progress"
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(progress * 100)}
          >
            <div
              className="status-bar-progress-fill"
              style={{ width: `${Math.round(progress * 100)}%` }}
            />
          </div>
        )}
        <span className="status-bar-brand">OndaLibrary</span>
        <button
          className="status-bar-btn"
          onClick={() => setDebugEnabled(!debugEnabled)}
          title="Modo debug"
        >
          {debugEnabled ? "Debug ON" : "Debug OFF"}
        </button>
      </footer>
      <PreferencesDialog open={prefsOpen} onClose={() => setPrefsOpen(false)} />
    </div>
  );
}

export default App;