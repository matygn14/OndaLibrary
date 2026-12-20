import { useCallback, useEffect, useRef, useState } from "react";
import { listTracks } from "../api/library";
import { analyzeBatch, onAnalysisProgress } from "../api/analysis";
import type { AnalysisProgress } from "../types/analysis";

// ===== Panel de debug: progreso del análisis =====
// SOLO PARA DEBUG — se agrega para diagnosticar por qué el análisis no
// muestra nada (ni en el footer ni en la terminal) y se borra después.
// Marca todos los bloqueos con [DEBUG] para poder localizarlos de golpe.

type LaunchState =
  | { status: "launching" }
  | { status: "launched"; jobIds: number[]; total: number }
  | { status: "error"; message: string };

interface LogEntry {
  job_id: number;
  track_id: number;
  stage: string;
  progress: number;
  message: string;
  time: string;
}

/** Mapa track_id → { job, stage, progreso 0..1, mensaje, estado terminal } */
type TrackState = {
  job_id: number;
  stage: string;
  progress: number;
  message: string;
  done: boolean;
  failed: boolean;
};

const STAGE_LABELS: Record<string, string> = {
  decoding: "Decodificando",
  computing_onsets: "Detectando onsets",
  estimating_tempo: "Estimando tempo",
  detecting_key: "Detectando tonalidad",
  measuring_loudness: "Midiendo loudness",
  generating_waveform: "Generando waveform",
  generating_beatgrid: "Generando beatgrid",
  saving: "Guardando",
  complete: "Completado",
};

const stageLabel = (s: string) => STAGE_LABELS[s] ?? s;

const now = () => new Date().toLocaleTimeString("es", {
  hour12: false,
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});

export default function AnalyzeDebugPanel({ onClose }: { onClose: () => void }) {
  const [launch, setLaunch] = useState<LaunchState>({ status: "launching" });
  const [tracks, setTracks] = useState<Map<number, TrackState>>(new Map());
  const [log, setLog] = useState<LogEntry[]>([]);
  const [idleMsg, setIdleMsg] = useState<string | null>(null);
  const logRef = useRef<HTMLDivElement>(null);
  const idleTimerRef = useRef<number | null>(null);

  // Marca el timeout de inactividad: si pasaron 15 s sin recibir eventos y
  // hubo al menos un lanzamiento, deja claro que el silencio no es "esperando".
  const armIdle = useCallback(() => {
    if (idleTimerRef.current != null) window.clearTimeout(idleTimerRef.current);
    idleTimerRef.current = window.setTimeout(() => {
      setIdleMsg(
        "Sin eventos desde hace 15 s. Si los jobs quedaron en curso, " +
          "el pipeline se quedó sin emitir progreso (comparar con la " +
          "terminal: deberían verse líneas [analysis-progress] / [analysis])."
      );
    }, 15000);
  }, []);

  const dismissIdle = useCallback(() => {
    if (idleTimerRef.current != null) {
      window.clearTimeout(idleTimerRef.current);
      idleTimerRef.current = null;
    }
    setIdleMsg(null);
  }, []);

  // Suscripción a eventos de progreso (global: llega lo que emita cualquier
  // job del backend, incluidos los que no lanzó este panel).
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    void onAnalysisProgress((p: AnalysisProgress) => {
      dismissIdle();
      setLog((l) => [
        ...l,
        {
          job_id: p.job_id,
          track_id: p.track_id,
          stage: p.stage,
          progress: p.progress,
          message: p.message,
          time: now(),
        },
      ]);
      setTracks((prev) => {
        const next = new Map(prev);
        const entry =
          next.get(p.track_id) ??
          ({ job_id: p.job_id, stage: "", progress: 0, message: "", done: false, failed: false } as TrackState);
        const failed =
          p.message.startsWith("Failed") ||
          (p.stage === "complete" && p.message.toLowerCase().includes("fail"));
        next.set(p.track_id, {
          ...entry,
          job_id: p.job_id,
          stage: p.stage,
          progress: p.progress,
          message: p.message,
          done: p.stage === "complete",
          failed: failed || (entry.failed && p.stage !== "decoding"),
        });
        return next;
      });
      armIdle();
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (idleTimerRef.current != null) window.clearTimeout(idleTimerRef.current);
      unlisten?.();
    };
  }, [armIdle, dismissIdle]);

  // [DEBUG] Lanzamiento: trae todas las pistas (paginado hasta cubrir el total)
  // y arranca el batch sin forzar.
  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const PAGE = 1000;
        const seen = new Set<number>();
        let offset = 0;
        while (true) {
          const res = await listTracks({}, { offset, limit: PAGE });
          for (const t of res.items) seen.add(t.id);
          if (seen.size >= res.total || res.items.length === 0) break;
          offset += PAGE;
        }
        if (cancelled) return;
        const ids = [...seen];
        if (ids.length === 0) {
          setLaunch({ status: "error", message: "La librería está vacía: no hay pistas que analizar." });
          return;
        }
        const jobs = await analyzeBatch(ids, false);
        if (cancelled) return;
        setLaunch({ status: "launched", jobIds: jobs, total: ids.length });
        armIdle();
      } catch (err) {
        if (cancelled) return;
        setLaunch({
          status: "error",
          message: `La invocación falló (rejection): ${err instanceof Error ? err.message : String(err)}`,
        });
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [armIdle]);

  // Scroll automático del log hacia abajo.
  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [log]);

  const doneCount = [...tracks.values()].filter((t) => t.done && !t.failed).length;
  const failedCount = [...tracks.values()].filter((t) => t.failed).length;
  const runningCount =
    launch.status === "launched"
      ? Math.max(0, launch.total - doneCount - failedCount)
      : 0;

  return (
    <div className="dialog-overlay" role="dialog" aria-label="Debug de análisis">
      <div className="dialog" style={{ width: "min(680px, calc(100vw - 32px))" }}>
        <div className="dialog-title">
          [DEBUG] Análisis — ventana de progreso
        </div>
        <div className="dialog-body" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          {/* Estado del lanzamiento */}
          {launch.status === "launching" && (
            <div style={{ color: "var(--text)" }}>
              [DEBUG] Arrancando análisis de todas las pistas…
            </div>
          )}
          {launch.status === "launched" && (
            <div style={{ color: "var(--text)" }}>
              [DEBUG] Batch lanzado: {launch.total} pista(s), {launch.jobIds.length} job(s). IDs:{" "}
              <code>{launch.jobIds.join(", ")}</code>
            </div>
          )}
          {launch.status === "error" && (
            <div style={{ color: "#f87171" }}>[DEBUG] {launch.message}</div>
          )}

          {idleMsg && launch.status === "launched" && (
            <div style={{ color: "#facc15", fontSize: 12 }}>{idleMsg}</div>
          )}

          {/* Resumen */}
          {launch.status === "launched" && (
            <div style={{ fontSize: 12, color: "var(--text-dim)" }}>
              Completados: {doneCount} · Fallidos: {failedCount} · En curso: {runningCount}
            </div>
          )}

          {/* Progreso por pista */}
          {launch.status === "launched" && tracks.size > 0 && (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              {[...tracks.entries()]
                .sort((a, b) => a[0] - b[0])
                .slice(0, 50)
                .map(([trackId, s]) => (
                  <div key={trackId} style={{ fontSize: 12 }}>
                    <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                      <span
                        style={{
                          color: s.failed ? "#f87171" : s.done ? "#4ade80" : "var(--text)",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                        title={s.message || `track ${trackId}`}
                      >
                        {s.failed ? "✗ " : s.done ? "✓ " : "… "}track {trackId} · job {s.job_id} ·{" "}
                        {s.done ? (s.failed ? "fallido" : "completado") : stageLabel(s.stage)}
                        {s.message ? ` (${s.message})` : ""}
                      </span>
                      <span style={{ color: "var(--text-dim)", flexShrink: 0 }}>
                        {Math.round(s.progress * 100)}%
                      </span>
                    </div>
                    <div
                      style={{
                        height: 4,
                        borderRadius: 2,
                        background: "var(--bg-2)",
                        overflow: "hidden",
                      }}
                    >
                      <div
                        style={{
                          width: `${Math.round(s.progress * 100)}%`,
                          height: "100%",
                          background: s.failed ? "#f87171" : s.done ? "#4ade80" : "var(--accent)",
                        }}
                      />
                    </div>
                  </div>
                ))}
            </div>
          )}

          {/* Log de eventos crudos */}
          <div
            ref={logRef}
            style={{
              maxHeight: 180,
              overflowY: "auto",
              background: "var(--bg-2)",
              border: "1px solid var(--border)",
              borderRadius: 6,
              padding: 8,
              fontFamily: "ui-monospace, Consolas, monospace",
              fontSize: 11,
              lineHeight: 1.5,
            }}
          >
            {log.length === 0 ? (
              <div style={{ color: "var(--text-dim)" }}>
                [DEBUG] Todavía no llegan eventos «analysis-progress».
              </div>
            ) : (
              log.map((e, i) => (
                <div key={i} style={{ color: e.message.startsWith("Failed") ? "#f87171" : "var(--text-dim)" }}>
                  {e.time} · job {e.job_id} · track {e.track_id} · {stageLabel(e.stage)}{" "}
                  {Math.round(e.progress * 100)}% {e.message ? `· ${e.message}` : ""}
                </div>
              ))
            )}
          </div>
        </div>

        <div className="dialog-actions">
          <button className="dialog-btn" onClick={onClose}>
            Cerrar
          </button>
        </div>
      </div>
    </div>
  );
}
