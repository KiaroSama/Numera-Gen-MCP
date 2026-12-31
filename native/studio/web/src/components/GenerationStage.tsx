"use client";

import { useEffect, useRef } from "react";
import { AlertTriangle, CheckCircle2, Film, XCircle } from "lucide-react";
import { apiUrl } from "@/lib/api";
import { TERMINAL_PHASES } from "@/lib/preview-contract";
import type { PreviewEvent } from "@/lib/types";
import { GpuPlaceholder } from "./GpuPlaceholder";
import { MediaPreview } from "./MediaPreview";

interface GenerationStageProps {
  modality: string;
  event: PreviewEvent | null;
  stale: boolean;
  finalMediaUrl?: string;
  finalMime?: string;
  downloadUrl?: string;
  onCancel?: () => void;
  cancelPending?: boolean;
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

export function GenerationStage({
  modality,
  event,
  stale,
  finalMediaUrl,
  finalMime,
  downloadUrl,
  onCancel,
  cancelPending,
}: GenerationStageProps) {
  const phase = event?.phase ?? "submitting";
  const terminal = TERMINAL_PHASES.has(phase);
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const element = host.current;
    if (!element) {
      return;
    }
    let visible = true;
    const sync = () => (element.dataset.paused = String(document.hidden || !visible));
    document.addEventListener("visibilitychange", sync);
    const observer =
      typeof IntersectionObserver !== "undefined"
        ? new IntersectionObserver(([entry]) => {
            visible = entry?.isIntersecting ?? true;
            sync();
          })
        : null;
    observer?.observe(element);
    sync();
    return () => {
      document.removeEventListener("visibilitychange", sync);
      observer?.disconnect();
    };
  }, []);
  const previewSrc =
    !terminal && event?.is_real_preview && event.preview_asset_id
      ? apiUrl(`api/previews/${encodeURIComponent(event.preview_asset_id)}`)
      : null;
  const progress = event?.progress;
  const pct =
    !terminal &&
    progress?.total &&
    Number.isFinite(progress.total) &&
    progress.total > 0 &&
    Number.isFinite(progress.current) &&
    progress.current >= 0 &&
    progress.current <= progress.total
      ? Math.round((progress.current / progress.total) * 100)
      : null;
  return (
    <div
      ref={host}
      className="studio-card generation-stage overflow-hidden"
      data-generation-kind={modality}
    >
      <div className="relative flex min-h-[240px] flex-col items-center justify-center overflow-hidden bg-[var(--bg-input)] p-5">
        {finalMediaUrl ? (
          <MediaPreview
            src={finalMediaUrl}
            mime={finalMime}
            kind={modality}
            downloadUrl={downloadUrl}
          />
        ) : previewSrc ? (
          <MediaPreview src={previewSrc} mime={event?.preview_mime} alt="Live provider preview" />
        ) : terminal ? (
          <p className="text-sm text-[var(--fg-muted)]">{PHASE_LABEL[phase] ?? phase}</p>
        ) : modality === "image" || modality === "3d" ? (
          <GpuPlaceholder kind={modality} />
        ) : modality === "video" ? (
          <div className="gen-sweep flex w-full flex-col items-center gap-4" aria-hidden="true">
            <Film size={30} className="text-[var(--accent)]" />
            <div className="w-full max-w-md overflow-hidden rounded-lg border border-[var(--border)]">
              <div className="gen-film flex w-[150%] gap-2 p-2">
                {Array.from({ length: 9 }, (_, index) => (
                  <div key={index} className="h-14 flex-1 rounded bg-[var(--accent-soft)]" />
                ))}
              </div>
            </div>
          </div>
        ) : modality === "audio" ? (
          <div className="flex flex-col items-center gap-4" aria-hidden="true">
            <div className="gen-orb h-20 w-20 rounded-full bg-gradient-to-tr from-sky-500 via-indigo-400 to-cyan-300 opacity-85" />
            <div className="flex h-10 items-end gap-1.5">
              {Array.from({ length: 11 }, (_, index) => (
                <span
                  key={index}
                  className="gen-bar w-1.5 rounded-full bg-[var(--accent)]"
                  style={{ height: 34, animationDelay: `${index * 80}ms` }}
                />
              ))}
            </div>
          </div>
        ) : (
          <p className="text-sm text-[var(--fg-muted)]">Waiting for provider status.</p>
        )}
      </div>
      <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border)] px-4 py-3">
        <div className="min-w-0 flex-1 space-y-1" role="status" aria-live="polite">
          <div className="flex flex-wrap items-center gap-2 text-sm font-medium">
            {phase === "completed" && <CheckCircle2 size={15} className="text-[var(--ok)]" />}
            {phase === "failed" && <XCircle size={15} className="text-[var(--bad)]" />}
            {stale && <AlertTriangle size={15} className="text-[var(--warn)]" />}
            <span>{PHASE_LABEL[phase] ?? phase}</span>
            <span className="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--accent)]">
              {finalMediaUrl
                ? "Saved output"
                : terminal
                  ? "Receipt state"
                  : previewSrc
                    ? "Live provider preview"
                    : "Decorative animation"}
            </span>
          </div>
          <p className="text-xs text-[var(--fg-muted)]">
            {event?.terminal_reason || event?.label || "Waiting for provider updates."}
          </p>
          {stale && (
            <p className="text-xs text-[var(--warn)]">
              Status connection is stale. Use Reload receipt or Check provider; generation is not
              retried.
            </p>
          )}
          {pct !== null && (
            <div className="mt-1 flex items-center gap-2">
              <progress
                max={100}
                value={pct}
                aria-label="Verified provider progress"
                className="h-1.5 flex-1 accent-[var(--accent)]"
              />
              <span className="mono text-[11px] text-[var(--fg-muted)]">{pct}%</span>
            </div>
          )}
          {progress && !terminal && (
            <p className="text-[11px] text-[var(--fg-soft)]">
              {progress.current}
              {progress.total ? ` / ${progress.total}` : ""} {progress.unit} · {progress.source}
            </p>
          )}
        </div>
        {!terminal && onCancel && (
          <button
            type="button"
            className="btn btn-danger !px-3 !py-1.5 !text-xs"
            disabled={cancelPending}
            onClick={onCancel}
          >
            {cancelPending ? "Requesting…" : "Cancel wait"}
          </button>
        )}
      </div>
    </div>
  );
}
