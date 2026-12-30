"use client";

import { useEffect, useRef } from "react";
import { AlertTriangle, CheckCircle2, Film, Music, Sparkles, XCircle } from "lucide-react";
import { apiUrl } from "@/lib/api";
import type { PreviewEvent } from "@/lib/types";
import { GlbViewer } from "./GlbViewer";

interface GenerationStageProps {
  modality: string;
  event: PreviewEvent | null;
  stale: boolean;
  finalMediaUrl?: string;
  finalMime?: string;
  onCancel?: () => void;
}

const PHASE_LABEL: Record<string, string> = {
  queued: "Queued",
  submitting: "Submitting",
  running: "Generating",
  finalizing: "Finalizing",
  completed: "Completed",
  partial: "Partial result",
  failed: "Failed",
  cancelled: "Cancelled",
  outcome_unknown: "Outcome unknown",
};

function Particle3DCanvas() {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) {
      return;
    }
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      return;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) {
      return;
    }
    let raf = 0;
    const pts = Array.from({ length: 48 }, (_, i) => ({
      a: (i / 48) * Math.PI * 2,
      r: 34 + (i % 5) * 14,
      y: ((i % 7) - 3) * 11,
      s: 1.5 + (i % 3) * 0.8,
    }));
    let t = 0;
    const draw = () => {
      if (!document.hidden) {
        t += 0.014;
        ctx.clearRect(0, 0, canvas.width, canvas.height);
        const cx = canvas.width / 2;
        const cy = canvas.height / 2;
        for (const p of pts) {
          const x = cx + Math.cos(p.a + t) * p.r;
          const z = Math.sin(p.a + t);
          const y = cy + p.y + z * 10;
          ctx.fillStyle = `rgba(96, 165, 250, ${0.35 + (z + 1) * 0.3})`;
          ctx.beginPath();
          ctx.arc(x, y, p.s * (0.75 + (z + 1) * 0.25), 0, Math.PI * 2);
          ctx.fill();
        }
      }
      raf = window.requestAnimationFrame(draw);
    };
    raf = window.requestAnimationFrame(draw);
    return () => window.cancelAnimationFrame(raf);
  }, []);
  return <canvas ref={ref} width={280} height={150} className="mx-auto block opacity-90" />;
}

function AudioWaveformPlayer({ src, mime }: { src: string; mime?: string }) {
  const audioRef = useRef<HTMLAudioElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const ctxRef = useRef<AudioContext | null>(null);
  const rafRef = useRef(0);

  useEffect(
    () => () => {
      window.cancelAnimationFrame(rafRef.current);
      if (ctxRef.current) {
        void ctxRef.current.close();
        ctxRef.current = null;
      }
    },
    [],
  );

  const attachAnalyser = () => {
    const el = audioRef.current;
    const canvas = canvasRef.current;
    if (!el || !canvas || ctxRef.current) {
      return;
    }
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      return;
    }
    if (typeof AudioContext === "undefined") {
      return;
    }
    const audioCtx = new AudioContext();
    ctxRef.current = audioCtx;
    const source = audioCtx.createMediaElementSource(el);
    const analyser = audioCtx.createAnalyser();
    analyser.fftSize = 256;
    source.connect(analyser);
    analyser.connect(audioCtx.destination);
    const data = new Uint8Array(analyser.frequencyBinCount);
    const g = canvas.getContext("2d");
    if (!g) {
      return;
    }
    const draw = () => {
      if (!el.paused && !document.hidden) {
        analyser.getByteTimeDomainData(data);
        g.clearRect(0, 0, canvas.width, canvas.height);
        g.strokeStyle = "#38bdf8";
        g.lineWidth = 2;
        g.beginPath();
        const slice = canvas.width / data.length;
        for (let i = 0; i < data.length; i += 1) {
          const y = ((data[i] ?? 128) / 128) * (canvas.height / 2);
          if (i === 0) {
            g.moveTo(0, y);
          } else {
            g.lineTo(i * slice, y);
          }
        }
        g.stroke();
      }
      rafRef.current = window.requestAnimationFrame(draw);
    };
    rafRef.current = window.requestAnimationFrame(draw);
  };

  return (
    <div className="w-full max-w-md space-y-3 text-center">
      <div className="mx-auto flex h-14 w-14 items-center justify-center rounded-full bg-gradient-to-br from-sky-500/30 to-indigo-500/30">
        <Music size={24} className="text-sky-300" />
      </div>
      <canvas
        ref={canvasRef}
        width={380}
        height={54}
        className="mx-auto block w-full rounded-lg bg-white/5"
        aria-hidden="true"
      />
      <audio
        ref={audioRef}
        src={src}
        controls
        preload="metadata"
        onPlay={attachAnalyser}
        className="w-full"
      />
      {mime && <p className="text-xs text-white/60">{mime}</p>}
    </div>
  );
}

export function GenerationStage({
  modality,
  event,
  stale,
  finalMediaUrl,
  finalMime,
  onCancel,
}: GenerationStageProps) {
  const phase = event?.phase ?? "submitting";
  const terminal = ["completed", "partial", "failed", "cancelled", "outcome_unknown"].includes(
    phase,
  );
  const previewSrc =
    !terminal && event?.is_real_preview && event.preview_asset_id
      ? apiUrl(`api/previews/${encodeURIComponent(event.preview_asset_id)}`)
      : null;
  const pct =
    event?.progress?.total &&
    Number.isFinite(event.progress.total) &&
    event.progress.total > 0 &&
    Number.isFinite(event.progress.current) &&
    event.progress.current >= 0 &&
    event.progress.current <= event.progress.total
      ? Math.round((event.progress.current / event.progress.total) * 100)
      : null;

  return (
    <div className="studio-card overflow-hidden" data-generation-kind={modality}>
      <div className="relative flex min-h-[240px] flex-col items-center justify-center overflow-hidden bg-[#0c1018] p-5 text-white">
        {finalMediaUrl && (phase === "completed" || phase === "partial") ? (
          modality === "image" ? (
            <img
              src={finalMediaUrl}
              alt="Generated output"
              className="max-h-[420px] w-auto rounded-lg object-contain shadow-xl"
            />
          ) : modality === "video" ? (
            <video
              src={finalMediaUrl}
              controls
              preload="metadata"
              className="max-h-[420px] w-full rounded-lg bg-black"
            />
          ) : modality === "audio" ? (
            <AudioWaveformPlayer src={finalMediaUrl} mime={finalMime} />
          ) : (
            <div className="w-full">
              <GlbViewer src={finalMediaUrl} height={320} />
            </div>
          )
        ) : previewSrc ? (
          event?.preview_mime?.startsWith("image/") ? (
            <img
              src={previewSrc}
              alt="Live provider preview"
              className="max-h-[360px] w-auto rounded-lg object-contain transition-opacity duration-300"
            />
          ) : event?.preview_mime?.startsWith("audio/") ? (
            <audio src={previewSrc} controls preload="metadata" className="w-full max-w-md" />
          ) : event?.preview_mime?.startsWith("video/") ? (
            <video src={previewSrc} controls preload="metadata" className="max-h-[420px] w-full" />
          ) : event?.preview_mime === "model/gltf-binary" ? (
            <div className="w-full">
              <GlbViewer src={previewSrc} height={320} />
            </div>
          ) : (
            <p className="text-sm">Preview format unavailable.</p>
          )
        ) : terminal ? (
          <p className="text-sm text-white/80">{PHASE_LABEL[phase] ?? phase}</p>
        ) : modality === "image" ? (
          <div className="gen-sweep gen-mosaic absolute inset-0 flex items-center justify-center">
            <Sparkles size={32} className="text-sky-300/80" />
          </div>
        ) : modality === "video" ? (
          <div className="gen-sweep flex w-full flex-col items-center gap-4">
            <Film size={30} className="text-indigo-300/85" />
            <div className="w-full max-w-md overflow-hidden rounded-lg border border-white/10">
              <div className="gen-film flex w-[150%] gap-2 p-2">
                {Array.from({ length: 9 }).map((_, i) => (
                  <div key={i} className="h-14 flex-1 rounded bg-white/10" />
                ))}
              </div>
            </div>
          </div>
        ) : modality === "audio" ? (
          <div className="flex flex-col items-center gap-4">
            <div className="gen-orb h-20 w-20 rounded-full bg-gradient-to-tr from-sky-500 via-indigo-400 to-cyan-300 opacity-85 blur-[1px]" />
            <div className="flex h-10 items-end gap-1.5" aria-hidden="true">
              {Array.from({ length: 11 }).map((_, i) => (
                <span
                  key={i}
                  className="gen-bar w-1.5 rounded-full bg-sky-300/85"
                  style={{ height: 34, animationDelay: `${i * 80}ms` }}
                />
              ))}
            </div>
          </div>
        ) : (
          <Particle3DCanvas />
        )}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border)] px-4 py-3">
        <div className="min-w-0 flex-1 space-y-1">
          <div className="flex flex-wrap items-center gap-2 text-sm font-medium">
            {phase === "completed" && <CheckCircle2 size={15} className="text-[var(--ok)]" />}
            {phase === "failed" && <XCircle size={15} className="text-[var(--bad)]" />}
            {stale && <AlertTriangle size={15} className="text-[var(--warn)]" />}
            <span>{PHASE_LABEL[phase] ?? phase}</span>
            <span className="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--accent)]">
              {terminal
                ? "Final state"
                : previewSrc
                  ? "Live provider preview"
                  : "Decorative animation"}
            </span>
          </div>
          <p className="truncate text-xs text-[var(--fg-muted)]">
            {event?.terminal_reason || event?.label || "Waiting for provider updates."}
          </p>
          {pct !== null && (
            <div className="mt-1 flex items-center gap-2">
              <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-[var(--bg-hover)]">
                <div
                  className="h-full rounded-full bg-[var(--accent)] transition-all duration-300"
                  style={{ width: `${pct}%` }}
                />
              </div>
              <span className="mono text-[11px] text-[var(--fg-muted)]">{pct}%</span>
            </div>
          )}
        </div>

        {!terminal && onCancel && (
          <button
            type="button"
            className="btn btn-danger !px-3 !py-1.5 !text-xs"
            onClick={onCancel}
          >
            Cancel wait
          </button>
        )}
      </div>
    </div>
  );
}
