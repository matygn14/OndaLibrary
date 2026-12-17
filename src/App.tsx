import { useCallback, useEffect, useRef, useState } from "react";
import TopMenuBar, { MenuAction } from "./components/TopMenuBar";
import Player from "./components/Player";
import Library from "./components/Library";
import PreferencesDialog from "./components/PreferencesDialog";
import { listTracks } from "./api/library";
import { analyzeBatch, onAnalysisProgress } from "./api/analysis";
import type { AnalysisProgress } from "./types/analysis";
import "./App.css";

function App() {
  const [menuMsg, setMenuMsg] = useState<string | null>(null);
  const [analyzing, setAnalyzing] = useState(false);
  const [progressMsg, setProgressMsg] = useState("");
  const [prefsOpen, setPrefsOpen] = useState(false);
  const unlistenRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    onAnalysisProgress((p: AnalysisProgress) => {
      setProgressMsg(`${p.message} (${Math.round(p.progress * 100)}%)`);
      if (p.stage === "complete" || p.message.startsWith("Failed")) {
        setAnalyzing(false);
        setProgressMsg(p.message.startsWith("Failed") ? p.message : "Análisis completado");
      }
    }).then((unlisten) => {
      unlistenRef.current = unlisten;
    });
    return () => {
      unlistenRef.current?.();
    };
  }, []);

  const handleAnalyzeLibrary = useCallback(async (force: boolean) => {
    setAnalyzing(true);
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
      setProgressMsg(`Error al iniciar análisis: ${e}`);
    }
  }, []);

  const handleAction = (action: MenuAction) => {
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
        <Player />
        <Library />
      </div>
      <footer className="status-bar">
        <span>{analyzing ? progressMsg || "Analizando…" : menuMsg ?? "Listo"}</span>
        <span>OndaLibrary</span>
      </footer>
      <PreferencesDialog open={prefsOpen} onClose={() => setPrefsOpen(false)} />
    </div>
  );
}

export default App;
