import type { PreviewEvent } from "./types";
import {
  isRecord,
  normalizeJobPhase,
  parsePreviewEvent,
  statusEvent,
  TERMINAL_PHASES,
} from "./preview-contract.ts";

let csrfToken = "";

const TOKEN_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";

export function getStudioBase(): string {
  if (typeof window === "undefined") {
    return "/";
  }
  const match = window.location.pathname.match(/^\/desk\/([A-Za-z0-9_-]{8,128})\//);
  if (!match) {
    return "/";
  }
  const raw = match[1];
  let clean = "";
  for (let i = 0; i < raw.length; i += 1) {
    const idx = TOKEN_ALPHABET.indexOf(raw[i] ?? "");
    if (idx < 0) {
      return "/";
    }
    clean += TOKEN_ALPHABET[idx];
  }
  return `/desk/${clean}/`;
}

export function safeHttpsUrl(raw?: string): string | null {
  if (!raw) {
    return null;
  }
  try {
    const parsed = new URL(raw);
    if (parsed.protocol !== "https:") {
      return null;
    }
    return parsed.toString();
  } catch {
    return null;
  }
}

export function setCsrfToken(token: string): void {
  csrfToken = token;
}

export function apiUrl(relPath: string): string {
  const cleaned = relPath.replace(/^\/+/, "");
  const lower = cleaned.toLowerCase();
  if (
    relPath.startsWith("//") ||
    lower.startsWith("javascript:") ||
    lower.startsWith("data:") ||
    lower.startsWith("vbscript:")
  ) {
    return getStudioBase();
  }
  return `${getStudioBase()}${cleaned}`;
}

function parseErrorMessage(text: string, status: number): string {
  try {
    const parsed: unknown = JSON.parse(text);
    if (
      typeof parsed === "object" &&
      parsed !== null &&
      "error" in parsed &&
      typeof parsed.error === "object" &&
      parsed.error !== null &&
      "message" in parsed.error &&
      typeof parsed.error.message === "string"
    ) {
      return parsed.error.message;
    }
  } catch {
    if (text.trim()) {
      return text.trim().slice(0, 180);
    }
  }
  return `Request failed (${status})`;
}

function parseJson<T>(text: string): T {
  const val: unknown = JSON.parse(text);
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- authenticated same-origin Studio API JSON boundary
  return val as T;
}

const readCache = new Map<string, { at: number; text: string }>();
const inflightReads = new Map<string, Promise<string>>();
const READ_TTL_MS = 5000;

function isCacheableRead(relPath: string): boolean {
  const path = relPath.split("?")[0] ?? "";
  return (
    path === "api/providers" ||
    path === "api/models" ||
    path === "api/preview-coverage" ||
    path.startsWith("api/providers/")
  );
}

/** Clear cached read responses immediately after any Studio mutation. */
export function invalidateApiCache(): void {
  readCache.clear();
}

export async function apiGet<T>(relPath: string, signal?: AbortSignal): Promise<T> {
  const cacheable = !signal && isCacheableRead(relPath);
  const now = Date.now();
  if (cacheable) {
    const hit = readCache.get(relPath);
    if (hit && now - hit.at < READ_TTL_MS) {
      return parseJson<T>(hit.text);
    }
    const existing = inflightReads.get(relPath);
    if (existing) {
      return parseJson<T>(await existing);
    }
  }
  const run = (async () => {
    const resp = await fetch(apiUrl(relPath), {
      credentials: "same-origin",
      cache: "no-store",
      signal,
      headers: { Accept: "application/json" },
    });
    const text = await resp.text();
    if (!resp.ok) {
      throw new Error(parseErrorMessage(text, resp.status));
    }
    if (cacheable) {
      if (readCache.size >= 64) {
        readCache.clear();
      }
      readCache.set(relPath, { at: Date.now(), text });
    }
    return text;
  })();
  if (cacheable) {
    inflightReads.set(relPath, run);
  }
  try {
    return parseJson<T>(await run);
  } finally {
    if (cacheable) {
      inflightReads.delete(relPath);
    }
  }
}

export async function apiPost<T>(relPath: string, body: unknown): Promise<T> {
  invalidateApiCache();
  const encoded = JSON.stringify(body);
  if (new TextEncoder().encode(encoded).length > 4 * 1024 * 1024) {
    throw new Error(
      "The complete Studio request exceeds 4 MiB. Reduce the attachment size or batch length.",
    );
  }
  const resp = await fetch(apiUrl(relPath), {
    method: "POST",
    credentials: "same-origin",
    headers: {
      "Content-Type": "application/json",
      Accept: "application/json",
      "X-Numera-CSRF": csrfToken,
    },
    body: encoded,
  });
  const text = await resp.text();
  if (!resp.ok) {
    throw new Error(parseErrorMessage(text, resp.status));
  }
  return parseJson<T>(text);
}

export async function apiDelete<T>(relPath: string): Promise<T> {
  invalidateApiCache();
  const resp = await fetch(apiUrl(relPath), {
    method: "DELETE",
    credentials: "same-origin",
    headers: {
      Accept: "application/json",
      "X-Numera-CSRF": csrfToken,
    },
  });
  const text = await resp.text();
  if (!resp.ok) {
    throw new Error(`Delete failed (${resp.status})`);
  }
  return parseJson<T>(text);
}

/** Subscribe read-only; durable snapshots decide when to stop, never a paid retry. */
export function subscribeJobEvents(
  requestId: string,
  onEvent: (ev: PreviewEvent) => void,
  onStaleChange?: (stale: boolean) => void,
): () => void {
  const doc = document;
  let closed = false;
  let lastSeq = 0;
  let latestPhase = "";
  let source: EventSource | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let pending: AbortController | null = null;
  let failures = 0;
  let polling = false;

  const clearTimer = () => {
    if (timer !== null) {
      clearTimeout(timer);
    }
    timer = null;
  };
  const stop = () => {
    if (closed) {
      return;
    }
    closed = true;
    source?.close();
    source = null;
    pending?.abort();
    pending = null;
    clearTimer();
    doc.removeEventListener("visibilitychange", onVisibility);
  };
  const handle = (value: unknown) => {
    const event = parsePreviewEvent(value, requestId);
    if (closed || !event || event.seq <= lastSeq) {
      return;
    }
    lastSeq = event.seq;
    latestPhase = event.phase;
    onEvent(event);
  };

  const pollOnce = async () => {
    if (closed || pending) {
      return;
    }
    clearTimer();
    if (doc.hidden) {
      timer = setTimeout(() => void pollOnce(), 2500);
      return;
    }
    const controller = new AbortController();
    pending = controller;
    const requestTimeout = setTimeout(() => controller.abort(), 10_000);
    try {
      const data = await apiGet<unknown>(
        `api/jobs/${encodeURIComponent(requestId)}/events?after=${lastSeq}`,
        controller.signal,
      );
      if (closed) {
        return;
      }
      if (!isRecord(data) || data.request_id !== requestId || !Array.isArray(data.events)) {
        throw new Error("Invalid job event response.");
      }
      if (
        data.cursor_reset === true ||
        (typeof data.latest_seq === "number" && data.latest_seq < lastSeq)
      ) {
        lastSeq = 0;
      }
      const durableStatus = normalizeJobPhase(data.status);
      // A persisted terminal state wins over older non-terminal events in the ring.
      if (durableStatus && TERMINAL_PHASES.has(durableStatus)) {
        const snapshot = isRecord(data.snapshot) ? data.snapshot : null;
        const modality = typeof snapshot?.modality === "string" ? snapshot.modality : "generic";
        onEvent(statusEvent(requestId, durableStatus, modality));
        onStaleChange?.(false);
        stop();
        return;
      }
      for (const event of data.events) {
        handle(event);
      }
      if (
        durableStatus &&
        (lastSeq === 0 || data.cursor_reset === true || TERMINAL_PHASES.has(latestPhase))
      ) {
        onEvent(statusEvent(requestId, durableStatus));
      }
      failures = 0;
      onStaleChange?.(false);
    } catch {
      if (!closed) {
        failures += 1;
        if (failures >= 2) {
          onStaleChange?.(true);
        }
      }
    } finally {
      clearTimeout(requestTimeout);
      pending = null;
      if (!closed) {
        timer = setTimeout(
          () => void pollOnce(),
          Math.min(8000, 1000 * 2 ** Math.min(failures, 3)),
        );
      }
    }
  };
  const beginPolling = () => {
    if (closed || polling) {
      return;
    }
    polling = true;
    source?.close();
    source = null;
    clearTimer();
    void pollOnce();
  };
  function onVisibility() {
    if (!doc.hidden && polling && !pending && !closed) {
      clearTimer();
      void pollOnce();
    }
  }
  doc.addEventListener("visibilitychange", onVisibility);

  if (typeof EventSource === "undefined" || doc.hidden) {
    beginPolling();
  } else {
    try {
      const es = new EventSource(
        apiUrl(`api/jobs/${encodeURIComponent(requestId)}/events?after=0`),
      );
      source = es;
      es.addEventListener("preview", (message) => {
        if (!("data" in message) || typeof message.data !== "string") {
          return;
        }
        try {
          const value: unknown = JSON.parse(message.data);
          const verified = parsePreviewEvent(value, requestId);
          handle(value);
          if (verified && TERMINAL_PHASES.has(verified.phase)) {
            beginPolling();
          }
        } catch {
          // Malformed chunks are isolated from final output and job state.
        }
      });
      es.addEventListener("snapshot", beginPolling);
      // The bounded Rust SSE response ends normally; EOF switches to local polling.
      es.onerror = beginPolling;
      timer = setTimeout(beginPolling, 5000);
    } catch {
      beginPolling();
    }
  }
  return stop;
}
