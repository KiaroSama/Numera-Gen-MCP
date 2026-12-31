import type { PreviewEvent, VerifiedProgress } from "./types";

export const JOB_PHASES = new Set([
  "queued",
  "submitting",
  "running",
  "finalizing",
  "completed",
  "partial",
  "failed",
  "cancelled",
  "outcome_unknown",
]);
export const TERMINAL_PHASES = new Set([
  "completed",
  "partial",
  "failed",
  "cancelled",
  "outcome_unknown",
]);

export type MediaKind = "image" | "video" | "audio" | "3d" | "generic";
export interface MediaOutput {
  output_id: string;
  mime?: string;
  kind: MediaKind;
}

// oxlint-disable-next-line quality/no-unsafe-dictionary-type -- runtime guard for untrusted JSON; callers validate individual fields
export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function mediaKind(mime?: string, fallback?: string): MediaKind {
  const type = mime?.split(";", 1)[0]?.trim().toLowerCase();
  if (type) {
    if (["image/png", "image/jpeg", "image/webp", "image/gif", "image/avif"].includes(type)) {
      return "image";
    }
    if (type.startsWith("audio/")) {
      return "audio";
    }
    if (type.startsWith("video/")) {
      return "video";
    }
    if (type === "model/gltf-binary") {
      return "3d";
    }
    return "generic";
  }
  return fallback === "image" || fallback === "video" || fallback === "audio" || fallback === "3d"
    ? fallback
    : "generic";
}

export function modalityFromMode(mode?: string): MediaKind {
  const normalized = mode?.toLowerCase() ?? "";
  const value = normalized.split("-to-").at(-1) ?? normalized;
  if (
    value.includes("audio") ||
    value.includes("speech") ||
    value === "tts" ||
    value.includes("music")
  ) {
    return "audio";
  }
  if (value.includes("3d") || value.includes("mesh")) {
    return "3d";
  }
  if (value.includes("video")) {
    return "video";
  }
  if (value.includes("image")) {
    return "image";
  }
  return "generic";
}

function shortText(value: unknown, max = 280): value is string {
  return typeof value === "string" && value.length <= max;
}

function validProgress(value: unknown): value is VerifiedProgress {
  if (
    !isRecord(value) ||
    typeof value.current !== "number" ||
    !Number.isFinite(value.current) ||
    value.current < 0
  ) {
    return false;
  }
  if (!shortText(value.unit, 80) || !value.unit || !shortText(value.source, 120) || !value.source) {
    return false;
  }
  return (
    value.total === undefined ||
    value.total === null ||
    (typeof value.total === "number" &&
      Number.isFinite(value.total) &&
      value.total > 0 &&
      value.current <= value.total)
  );
}

/** Validate every optional field before a live event reaches a renderer. */
export function parsePreviewEvent(value: unknown, requestId: string): PreviewEvent | null {
  if (
    !isRecord(value) ||
    value.request_id !== requestId ||
    typeof value.seq !== "number" ||
    !Number.isSafeInteger(value.seq) ||
    value.seq <= 0 ||
    !shortText(value.phase, 40) ||
    !JOB_PHASES.has(value.phase) ||
    !shortText(value.modality, 40) ||
    !shortText(value.label) ||
    !shortText(value.timestamp, 64) ||
    !Number.isFinite(Date.parse(value.timestamp)) ||
    typeof value.is_real_preview !== "boolean"
  ) {
    return null;
  }
  const event: PreviewEvent = {
    seq: value.seq,
    request_id: requestId,
    phase: value.phase,
    modality: value.modality,
    label: value.label,
    timestamp: value.timestamp,
    is_real_preview: false,
  };
  if (validProgress(value.progress)) {
    event.progress = {
      current: value.progress.current,
      total: value.progress.total ?? undefined,
      unit: value.progress.unit,
      source: value.progress.source,
    };
  }
  if (shortText(value.terminal_reason)) {
    event.terminal_reason = value.terminal_reason;
  }
  if (
    value.is_real_preview &&
    typeof value.preview_asset_id === "string" &&
    /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(
      value.preview_asset_id,
    ) &&
    shortText(value.preview_mime, 100) &&
    mediaKind(value.preview_mime) !== "generic"
  ) {
    event.is_real_preview = true;
    event.preview_asset_id = value.preview_asset_id;
    event.preview_mime = value.preview_mime;
  }
  return event;
}

export function normalizeJobPhase(status: unknown): string | null {
  if (status === "prepared") {
    return "queued";
  }
  return typeof status === "string" && JOB_PHASES.has(status) ? status : null;
}

export function statusEvent(requestId: string, status: string, modality = "generic"): PreviewEvent {
  return {
    seq: 0,
    request_id: requestId,
    phase: normalizeJobPhase(status) ?? "outcome_unknown",
    modality,
    label: "State from the local job receipt.",
    is_real_preview: false,
    timestamp: new Date().toISOString(),
  };
}

export function parseOutputs(value: unknown, fallback?: string): Array<MediaOutput> {
  if (!Array.isArray(value)) {
    return [];
  }
  const seen = new Set<string>();
  const outputs: Array<MediaOutput> = [];
  for (const entry of value.slice(0, 128)) {
    if (
      !isRecord(entry) ||
      !shortText(entry.output_id, 160) ||
      !entry.output_id ||
      seen.has(entry.output_id)
    ) {
      continue;
    }
    seen.add(entry.output_id);
    const mime = shortText(entry.mime_type, 100)
      ? entry.mime_type
      : shortText(entry.mime, 100)
        ? entry.mime
        : undefined;
    const kind = shortText(entry.kind, 40) ? entry.kind : fallback;
    outputs.push({ output_id: entry.output_id, mime, kind: mediaKind(mime, kind) });
  }
  return outputs;
}
