import { Buffer } from "node:buffer";
import { setImmediate } from "node:timers";
import test from "node:test";
import assert from "node:assert/strict";
import {
  parsePreviewEvent,
  parseOutputs,
  modalityFromMode,
  normalizeJobPhase,
} from "../src/lib/preview-contract.ts";
import { validateGlb, readLocalMedia } from "../src/lib/media-bounds.ts";
import { subscribeJobEvents } from "../src/lib/api.ts";
import type { PreviewEvent } from "../src/lib/types.ts";
import { log } from "../scripts/log.ts";

log("INFO", "Running offline Studio preview regression tests.");
const requestId = "request-1";
interface EventPayload {
  seq: number;
  request_id: string;
  phase: string;
  modality: string;
  label: string;
  timestamp: string;
  is_real_preview: boolean;
  progress?: { current: number; total?: number; unit: string; source: string };
  preview_mime?: string | object;
  preview_asset_id?: string;
}

const event = (seq = 1, extra: Partial<EventPayload> = {}): EventPayload => ({
  seq,
  request_id: requestId,
  phase: "running",
  modality: "image",
  label: "Provider working.",
  timestamp: "2026-12-30T12:00:00Z",
  is_real_preview: false,
  ...extra,
});
const tick = (): Promise<void> =>
  new Promise((resolve) => {
    setImmediate(resolve);
  });

class MockEventSource extends EventTarget {
  static instances: Array<MockEventSource> = [];
  closed = false;
  onerror: (() => void) | null = null;
  constructor() {
    super();
    MockEventSource.instances.push(this);
  }
  close(): void {
    this.closed = true;
  }
  send(value: unknown): void {
    this.dispatchEvent(new MessageEvent("preview", { data: JSON.stringify(value) }));
  }
  end(): void {
    this.onerror?.();
  }
}

function environment(
  t: { after: (fn: () => void) => void },
  fetcher: typeof fetch,
): typeof MockEventSource {
  MockEventSource.instances = [];
  const previous = {
    window: Object.getOwnPropertyDescriptor(globalThis, "window"),
    document: Object.getOwnPropertyDescriptor(globalThis, "document"),
    fetch: globalThis.fetch,
    EventSource: Object.getOwnPropertyDescriptor(globalThis, "EventSource"),
  };
  Object.defineProperty(globalThis, "window", {
    configurable: true,
    value: {
      location: {
        pathname: "/desk/fixture123/create",
        href: "http://localhost/desk/fixture123/create",
        origin: "http://localhost",
      },
    },
  });
  Object.defineProperty(globalThis, "document", {
    configurable: true,
    value: Object.assign(new EventTarget(), { hidden: false }),
  });
  globalThis.fetch = fetcher;
  Object.defineProperty(globalThis, "EventSource", {
    configurable: true,
    value: MockEventSource,
  });
  t.after(() => {
    for (const key of ["window", "document", "EventSource"] as const) {
      const desc = previous[key];
      if (desc) {
        Object.defineProperty(globalThis, key, desc);
      } else {
        Reflect.deleteProperty(globalThis, key);
      }
    }
    globalThis.fetch = previous.fetch;
  });
  return MockEventSource;
}

function glb(metadata: object, binary: Uint8Array | null = null): ArrayBuffer {
  const json = Buffer.from(JSON.stringify(metadata));
  const padded = Buffer.concat([json, Buffer.alloc((4 - (json.length % 4)) % 4, 32)]);
  const body = binary ? Buffer.concat([binary, Buffer.alloc((4 - (binary.length % 4)) % 4)]) : null;
  const bytes = new ArrayBuffer(20 + padded.length + (body ? 8 + body.length : 0));
  const view = new DataView(bytes);
  view.setUint32(0, 0x46_54_6c_67, true);
  view.setUint32(4, 2, true);
  view.setUint32(8, bytes.byteLength, true);
  view.setUint32(12, padded.length, true);
  view.setUint32(16, 0x4e_4f_53_4a, true);
  new Uint8Array(bytes, 20).set(padded);
  if (body) {
    view.setUint32(20 + padded.length, body.length, true);
    view.setUint32(24 + padded.length, 0x00_4e_49_42, true);
    new Uint8Array(bytes, 28 + padded.length).set(body);
  }
  return bytes;
}

void test("event boundary rejects wrong identity, invalid sequence, phase and malformed optional fields", () => {
  for (const value of [
    null,
    {},
    event(0),
    event(1.5),
    event(1, { request_id: "other" }),
    event(1, { phase: "finished" }),
    event(1, { timestamp: "bad" }),
  ]) {
    assert.equal(parsePreviewEvent(value, requestId), null);
  }
  const parsed = parsePreviewEvent(
    event(2, {
      progress: { current: 200, total: 100, unit: "steps", source: "provider" },
      preview_mime: {},
      is_real_preview: true,
      preview_asset_id: "../secret",
    }),
    requestId,
  );
  assert.equal(parsed?.progress, undefined);
  assert.equal(parsed?.is_real_preview, false);
  const real = parsePreviewEvent(
    event(3, {
      is_real_preview: true,
      preview_asset_id: "f5358cf5-2640-49d5-8b0c-0c7282a8c638",
      preview_mime: "image/png",
      progress: { current: 2, unit: "steps", source: "provider" },
    }),
    requestId,
  );
  assert.equal(real?.is_real_preview, true);
  assert.equal(real?.progress?.total, undefined);
});

void test("all distinct outputs use authoritative MIME, including mixed and audio-from-video results", () => {
  const outputs = parseOutputs(
    [
      { output_id: "a", mime_type: "audio/wav" },
      { output_id: "b", mime: "image/png" },
      { output_id: "b" },
      { output_id: "c", mime_type: "text/html", kind: "3d" },
    ],
    "video",
  );
  assert.deepEqual(
    outputs.map((value) => value.kind),
    ["audio", "image", "generic"],
  );
  assert.equal(modalityFromMode("video-to-audio"), "audio");
  assert.equal(modalityFromMode("text-to-3d"), "3d");
  assert.equal(modalityFromMode("audio-to-video"), "video");
  assert.equal(modalityFromMode("video-to-image"), "image");
  assert.equal(normalizeJobPhase("prepared"), "queued");
});

void test("GLB validation rejects URI resources, compressed decoders, hostile counts and truncation", () => {
  validateGlb(glb({ asset: { version: "2.0" }, nodes: [] }));
  for (const uri of ["https://remote.example/private.png", "data:image/png;base64,AAAA"]) {
    assert.throws(
      () => validateGlb(glb({ asset: { version: "2.0" }, buffers: [{ uri }] })),
      /external/i,
    );
    assert.throws(
      () => validateGlb(glb({ asset: { version: "2.0" }, images: [{ uri }] })),
      /external/i,
    );
  }
  assert.throws(
    () =>
      validateGlb(
        glb({ asset: { version: "2.0" }, extensionsRequired: ["KHR_draco_mesh_compression"] }),
      ),
    /unsupported decoder/i,
  );
  assert.throws(() => validateGlb(new ArrayBuffer(10)), /invalid/i);
});

void test("bounded media reader rejects oversized streams without trusting headers", async (t) => {
  environment(t, async () => {
    const stream = new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(new Uint8Array(64));
        controller.enqueue(new Uint8Array(64));
        controller.close();
      },
    });
    return new Response(stream);
  });
  const controller = new AbortController();
  await assert.rejects(
    () => readLocalMedia("/desk/fixture123/original?id=1", 100, controller.signal),
    /preview limit/i,
  );
});

void test("SSE disconnects fall back to snapshot polling and stop on terminal phase", async (t) => {
  let reads = 0;
  const Source = environment(t, async () => {
    reads += 1;
    return Response.json({ request_id: requestId, status: "partial", events: [event(3)] });
  });
  const received: Array<PreviewEvent> = [];
  const stop = subscribeJobEvents(requestId, (value) => {
    received.push(value);
  });
  t.after(stop);
  Source.instances[0].send(event(1));
  Source.instances[0].end();
  await tick();
  await tick();
  assert.equal(reads, 1);
  assert.deepEqual(
    received.map((value) => value.phase),
    ["running", "partial"],
  );
  assert.equal(Source.instances[0].closed, true);
});

void test("event sequence rejects duplicates/gaps out of order and binds the request", (t) => {
  const Source = environment(t, async () => {
    throw new Error("Unexpected read");
  });
  const received: Array<number> = [];
  const stop = subscribeJobEvents(requestId, (value) => {
    received.push(value.seq);
  });
  t.after(stop);
  for (const seq of [2, 1, 2, 7]) {
    Source.instances[0].send(event(seq));
  }
  Source.instances[0].send(event(8, { request_id: "other" }));
  assert.deepEqual(received, [2, 7]);
  stop();
  Source.instances[0].send(event(9));
  assert.deepEqual(received, [2, 7]);
});

void test("feed restart resets cursor without replaying a paid request", async (t) => {
  const Source = environment(t, async (_url: string | URL | Request, options?: RequestInit) => {
    assert.equal(options?.method, undefined);
    return Response.json({
      request_id: requestId,
      status: "running",
      latest_seq: 1,
      cursor_reset: true,
      events: [event(1)],
    });
  });
  const received: Array<number> = [];
  const stop = subscribeJobEvents(requestId, (value) => {
    received.push(value.seq);
  });
  t.after(stop);
  Source.instances[0].send(event(12));
  Source.instances[0].end();
  await tick();
  await tick();
  assert.deepEqual(received, [12, 1, 0]);
});

void test("unmount aborts an in-flight GET and ignores late callbacks", async (t) => {
  let signal: AbortSignal | null | undefined;
  let resolve: ((r: Response) => void) | undefined;
  const Source = environment(t, (_url: string | URL | Request, options?: RequestInit) => {
    signal = options?.signal;
    return new Promise((done: (r: Response) => void) => {
      resolve = done;
    });
  });
  const received: Array<PreviewEvent> = [];
  const stop = subscribeJobEvents(requestId, (value) => {
    received.push(value);
  });
  Source.instances[0].end();
  stop();
  assert.equal(signal?.aborted, true);
  resolve?.(Response.json({ request_id: requestId, status: "completed", events: [] }));
  await tick();
  await tick();
  assert.deepEqual(received, []);
});

void test("GLB embedded textures enforce dimensions before decoding and aggregate geometry is bounded", () => {
  const png = Buffer.alloc(24);
  png.writeUInt32BE(0x89_50_4e_47, 0);
  png.writeUInt32BE(0x0d_0a_1a_0a, 4);
  png.writeUInt32BE(65_535, 16);
  png.writeUInt32BE(65_535, 20);
  const metadata = {
    asset: { version: "2.0" },
    buffers: [{ byteLength: 24 }],
    bufferViews: [{ buffer: 0, byteLength: 24 }],
    images: [{ bufferView: 0, mimeType: "image/png" }],
  };
  assert.throws(() => validateGlb(glb(metadata, png)), /texture dimensions/);
  assert.throws(
    () =>
      validateGlb(
        glb({ asset: { version: "2.0" }, accessors: [{ count: 1_000_000, type: "MAT4" }] }),
      ),
    /decoded geometry/,
  );
});
