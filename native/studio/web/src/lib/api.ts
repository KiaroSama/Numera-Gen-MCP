import type { PreviewEvent } from "./types";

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

export async function apiGet<T>(relPath: string): Promise<T> {
  const resp = await fetch(apiUrl(relPath), {
    credentials: "same-origin",
    headers: { Accept: "application/json" },
  });
  const text = await resp.text();
  if (!resp.ok) {
    throw new Error(parseErrorMessage(text, resp.status));
  }
  return parseJson<T>(text);
}

export async function apiPost<T>(relPath: string, body: unknown): Promise<T> {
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

const TERMINAL = new Set(["completed", "partial", "failed", "cancelled", "outcome_unknown"]);

function isPreviewEvent(v: unknown): v is PreviewEvent {
  return (
    typeof v === "object" &&
    v !== null &&
    "seq" in v &&
    typeof v.seq === "number" &&
    "request_id" in v &&
    typeof v.request_id === "string" &&
    "phase" in v &&
    typeof v.phase === "string"
  );
}

/** Subscribe to a job's live preview feed via SSE with automatic JSON polling fallback. */
export function subscribeJobEvents(
  requestId: string,
  onEvent: (ev: PreviewEvent) => void,
  onStaleChange?: (stale: boolean) => void,
): () => void {
  let closed = false;
  let lastSeq = 0;
  let source: EventSource | null = null;
  let timer: number | null = null;
  let failures = 0;

  const stop = () => {
    closed = true;
    if (source) {
      source.close();
      source = null;
    }
    if (timer !== null) {
      window.clearTimeout(timer);
      timer = null;
    }
  };

  const handle = (ev: PreviewEvent) => {
    if (closed || ev.seq <= lastSeq) {
      return;
    }
    lastSeq = ev.seq;
    failures = 0;
    onStaleChange?.(false);
    onEvent(ev);
    if (TERMINAL.has(ev.phase)) {
      stop();
    }
  };

  const pollOnce = () => {
    if (closed) {
      return;
    }
    if (document.hidden) {
      timer = window.setTimeout(pollOnce, 2500);
      return;
    }
    apiGet<{ events: Array<PreviewEvent> }>(
      `api/jobs/${encodeURIComponent(requestId)}/events?after=${lastSeq}`,
    )
      .then((data) => {
        for (const ev of data.events) {
          handle(ev);
        }
      })
      .catch(() => {
        failures += 1;
        if (failures >= 2) {
          onStaleChange?.(true);
        }
      })
      .finally(() => {
        if (!closed) {
          const delay = Math.min(4000, 900 + failures * 600);
          timer = window.setTimeout(pollOnce, delay);
        }
      });
  };

  const openSse = () => {
    if (closed) {
      return;
    }
    if (typeof EventSource === "undefined") {
      pollOnce();
      return;
    }
    const url = apiUrl(`api/jobs/${encodeURIComponent(requestId)}/events?after=${lastSeq}`);
    const es = new EventSource(url);
    source = es;
    es.addEventListener("preview", (msg) => {
      try {
        if (
          typeof msg === "object" &&
          msg !== null &&
          "data" in msg &&
          typeof msg.data === "string"
        ) {
          const parsed: unknown = JSON.parse(msg.data);
          if (isPreviewEvent(parsed)) {
            handle(parsed);
          }
        }
      } catch {
        // Ignore malformed event chunk without failing job display.
      }
    });
    es.onerror = () => {
      es.close();
      if (closed) {
        return;
      }
      failures += 1;
      if (failures >= 3) {
        onStaleChange?.(true);
        pollOnce();
      } else {
        timer = window.setTimeout(openSse, 800 * failures);
      }
    };
  };

  openSse();
  return stop;
}
