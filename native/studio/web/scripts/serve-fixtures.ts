import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { inflateRawSync } from "node:zlib";
import { log } from "./log.ts";

// This process serves only local, credential-free fixtures. It never proxies a provider.
const zip = readFileSync(join(import.meta.dirname, "..", "..", "web_bundle.zip"));
const assets = new Map<string, Buffer>();
for (let offset = 0; offset + 30 <= zip.length && zip.readUInt32LE(offset) === 0x04034b50;) {
  const size = zip.readUInt32LE(offset + 18);
  const nameLength = zip.readUInt16LE(offset + 26);
  const extraLength = zip.readUInt16LE(offset + 28);
  const name = zip.toString("utf8", offset + 30, offset + 30 + nameLength);
  const start = offset + 30 + nameLength + extraLength;
  assets.set(name, inflateRawSync(zip.subarray(start, start + size)));
  offset = start + size;
}
const png = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=",
  "base64",
);
// One second of synthetic silence; the fixture contains no music or speech.
const wav = Buffer.alloc(44 + 16000);
wav.write("RIFF", 0);
wav.writeUInt32LE(wav.length - 8, 4);
wav.write("WAVEfmt ", 8);
wav.writeUInt32LE(16, 16);
wav.writeUInt16LE(1, 20);
wav.writeUInt16LE(1, 22);
wav.writeUInt32LE(8000, 24);
wav.writeUInt32LE(16000, 28);
wav.writeUInt16LE(2, 32);
wav.writeUInt16LE(16, 34);
wav.write("data", 36);
wav.writeUInt32LE(16000, 40);
const modelJson = Buffer.from(
  JSON.stringify({
    asset: { version: "2.0" },
    scene: 0,
    scenes: [{ nodes: [0] }],
    nodes: [{ mesh: 0 }],
    meshes: [{ primitives: [{ attributes: { POSITION: 0 }, indices: 1, material: 0 }] }],
    materials: [
      {
        pbrMetallicRoughness: {
          baseColorFactor: [0.2, 0.6, 0.9, 1],
          metallicFactor: 0,
          roughnessFactor: 1,
        },
        doubleSided: true,
      },
    ],
    accessors: [
      {
        bufferView: 0,
        componentType: 5126,
        count: 3,
        type: "VEC3",
        min: [-0.5, -0.5, 0],
        max: [0.5, 0.5, 0],
      },
      { bufferView: 1, componentType: 5123, count: 3, type: "SCALAR" },
    ],
    buffers: [{ byteLength: 44 }],
    bufferViews: [
      { buffer: 0, byteOffset: 0, byteLength: 36, target: 34962 },
      { buffer: 0, byteOffset: 36, byteLength: 6, target: 34963 },
    ],
  }),
);
const modelMetadata = Buffer.concat([
  modelJson,
  Buffer.alloc((4 - (modelJson.length % 4)) % 4, 32),
]);
const glb = Buffer.alloc(20 + modelMetadata.length + 8 + 44);
glb.writeUInt32LE(0x46546c67, 0);
glb.writeUInt32LE(2, 4);
glb.writeUInt32LE(glb.length, 8);
glb.writeUInt32LE(modelMetadata.length, 12);
glb.writeUInt32LE(0x4e4f534a, 16);
modelMetadata.copy(glb, 20);
const modelOffset = 20 + modelMetadata.length;
glb.writeUInt32LE(44, modelOffset);
glb.writeUInt32LE(0x004e4942, modelOffset + 4);
[-0.5, -0.5, 0, 0.5, -0.5, 0, 0, 0.5, 0].forEach((value, index) =>
  glb.writeFloatLE(value, modelOffset + 8 + index * 4),
);
[0, 1, 2].forEach((value, index) => glb.writeUInt16LE(value, modelOffset + 44 + index * 2));
interface Job {
  request_id: string;
  status: string;
  mode: string;
  model: string;
  outputs: Array<{ output_id: string; mime_type: string }>;
}
interface Session {
  jobs: Array<Job>;
  submissions: number;
  tickets: Map<string, { request_id: string; modality: string }>;
}
const sessions = new Map<string, Session>();
const usage = {
  utc_date: "2026-12-30",
  utc_month: "2026-12",
  total_cost_usd: 0,
  daily_cost_usd: 0,
  monthly_cost_usd: 0,
  request_count: 0,
  costed_requests: 0,
  output_count: 0,
  avg_cost_per_output_usd: null,
  by_provider: [],
  by_model: [],
  recent: [],
  budget: {
    daily_limit_usd: null,
    monthly_limit_usd: null,
    enforce: false,
    daily_spent_usd: 0,
    monthly_spent_usd: 0,
    warning: false,
    exceeded: false,
  },
};
const csp =
  "default-src 'none'; script-src 'self'; connect-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; img-src 'self' https: data: blob:; media-src 'self' blob:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";
const server = createServer(async (request, response) => {
  try {
    const url = new URL(request.url || "/", "http://127.0.0.1");
    if (url.pathname === "/health") {
      response.end("ok");
      return;
    }
    const match = url.pathname.match(/^\/desk\/([a-z0-9_-]{8,128})\/(.*)$/i);
    if (!match) {
      response.writeHead(404).end();
      return;
    }
    const [, token, path] = match;
    const base = `/desk/${token}`;
    let session = sessions.get(token);
    if (!session) {
      const kinds = ["image", "video", "audio", "3d"];
      session = {
        submissions: 0,
        tickets: new Map(),
        jobs: kinds.map((kind) => ({
          request_id: `fixture-${kind}`,
          status: "running",
          mode: `text-to-${kind}`,
          model: "Offline fixture",
          outputs: [],
        })),
      };
      if (token.startsWith("terminal"))
        session.jobs = [
          {
            request_id: "fixture-mixed",
            status: "partial",
            mode: "text-to-video",
            model: "Offline mixed outputs",
            outputs: [
              { output_id: "image-output", mime_type: "image/png" },
              { output_id: "audio-output", mime_type: "audio/wav" },
              { output_id: "video-output", mime_type: "video/mp4" },
              { output_id: "model-output", mime_type: "model/gltf-binary" },
            ],
          },
        ];
      sessions.set(token, session);
    }
    response.setHeader("Content-Security-Policy", csp);
    response.setHeader("Cache-Control", "no-store");
    response.setHeader("X-Content-Type-Options", "nosniff");
    const json = (value: unknown) => {
      response.setHeader("Content-Type", "application/json");
      response.end(JSON.stringify(value));
    };
    if (path === "api/test-state") {
      json({ submissions: session.submissions });
      return;
    }
    if (path === "api/bootstrap") {
      json({
        version: "fixture",
        product: "Numera Gen Studio",
        repo_url: "https://github.com/KiaroSama/Numera-Gen-MCP",
        theme: "dark",
        csrf: "fixture-csrf",
        base: `${base}/`,
        provider_count: 1,
        route_count: 1,
        connections: [{ name: "fixture", provider: "openai", configured: true, enabled: true }],
        recent_jobs: [],
        recent_outputs: [],
        usage_summary: usage,
        gflow: {
          installed: false,
          binary_path: null,
          version: null,
          latest_version: null,
          update_available: false,
          authenticated: false,
          auth_detail: "offline fixture",
          credits: null,
          submodule_present: false,
          uv_available: false,
        },
        managed_config: true,
      });
      return;
    }
    if (path === "api/models") {
      json({
        models: [
          {
            provider: "openai",
            id: "fixture-model",
            name: "Offline fixture",
            modes: ["text-to-image"],
            engine: "fixture",
            availability: "api",
          },
        ],
      });
      return;
    }
    if (path === "api/jobs") {
      json({ jobs: session.jobs.map((job) => ({ ...job, output_count: job.outputs.length })) });
      return;
    }
    if (path === "api/library") {
      json({
        items: [
          {
            output_id: "image-output",
            kind: "image",
            mime_type: "image/png",
            model: "Offline fixture",
          },
        ],
        total: 1,
      });
      return;
    }
    if (path === "ping") {
      json({ ok: true });
      return;
    }
    if (path.startsWith("api/jobs/")) {
      const [, , id, operation] = path.split("/");
      const job = session.jobs.find((item) => item.request_id === decodeURIComponent(id));
      if (!job) {
        response.writeHead(404);
        json({ error: { message: "Fixture receipt unavailable." } });
        return;
      }
      if (operation === "events") {
        if (request.headers.accept?.includes("text/event-stream")) {
          response.setHeader("Content-Type", "text/event-stream");
          response.end(": bounded fixture\n\n");
          return;
        }
        json({
          request_id: job.request_id,
          status: job.status,
          events: [],
          latest_seq: 0,
          oldest_seq: 0,
          snapshot: { modality: job.mode.replace("text-to-", "") },
        });
        return;
      }
      if (operation === "cancel") {
        json({ local_wait_cancelled: true, upstream_cancellation: "unknown" });
        return;
      }
      json({ job, preview: null });
      return;
    }
    if (request.method === "POST") {
      let body = "";
      for await (const chunk of request) {
        body += chunk;
        if (body.length > 100_000) throw new Error("Fixture request too large.");
      }
      const data = JSON.parse(body || "{}");
      if (path === "api/create/plan") {
        const id = `approved-${session.tickets.size + 1}`;
        session.tickets.set(id, { request_id: id, modality: "image" });
        json({
          ticket_id: id,
          request_id: id,
          operation: "generate_media",
          provider: "openai",
          connection: "fixture",
          model: "fixture-model",
          mode: "text-to-image",
          modality: "image",
          prompt_preview: "Offline test",
          input_count: 0,
          cost_estimate: { estimated_usd: 0 },
          expires_in_seconds: 900,
        });
        return;
      }
      if (path === "api/create/submit") {
        const ticket = session.tickets.get(data.ticket_id);
        if (!ticket) {
          response.writeHead(409);
          json({ error: { message: "Ticket used." } });
          return;
        }
        session.tickets.delete(data.ticket_id);
        session.submissions += 1;
        session.jobs.unshift({
          ...ticket,
          status: "running",
          mode: "text-to-image",
          model: "Offline fixture",
          outputs: [],
        });
        json({ ...ticket, submitted: true });
        return;
      }
      json({ ok: true });
      return;
    }
    if (
      (path === "original" || path === "download") &&
      ["audio-output", "model-output"].includes(url.searchParams.get("id") ?? "")
    ) {
      const data = url.searchParams.get("id") === "audio-output" ? wav : glb;
      response.setHeader("Content-Type", data === wav ? "audio/wav" : "model/gltf-binary");
      response.setHeader("Accept-Ranges", "bytes");
      const range = request.headers.range?.match(/^bytes=(\d+)-(\d*)$/);
      if (range) {
        const start = Number(range[1]);
        const end = range[2] ? Math.min(Number(range[2]), data.length - 1) : data.length - 1;
        if (start > end || start >= data.length) {
          response.writeHead(416).end();
          return;
        }
        response.statusCode = 206;
        response.setHeader("Content-Range", `bytes ${start}-${end}/${data.length}`);
        response.setHeader("Content-Length", end - start + 1);
        response.end(data.subarray(start, end + 1));
      } else {
        response.setHeader("Content-Length", data.length);
        response.end(data);
      }
      return;
    }
    if (path === "font.css") {
      response.setHeader("Content-Type", "text/css");
      response.end("");
      return;
    }
    if (
      path === "logo.png" ||
      path.startsWith("icons/") ||
      path === "thumbnail" ||
      path === "original" ||
      path === "download"
    ) {
      response.setHeader("Content-Type", "image/png");
      response.end(png);
      return;
    }
    const name = assets.has(path) ? path : "index.html";
    const bytes = assets.get(name);
    if (!bytes) {
      response.writeHead(404).end();
      return;
    }
    const ext = name.split(".").at(-1);
    const mime =
      ext === "js"
        ? "text/javascript"
        : ext === "css"
          ? "text/css"
          : ext === "html"
            ? "text/html"
            : "application/octet-stream";
    response.setHeader("Content-Type", mime);
    response.end(
      mime.startsWith("text/")
        ? bytes.toString("utf8").replaceAll("/__NUMERA_BASE__", base)
        : bytes,
    );
  } catch {
    log("ERROR", "Offline fixture request failed.");
    response.writeHead(500).end("Fixture server error.");
  }
});
server.listen(4173, "127.0.0.1", () => log("INFO", "Offline Studio fixture server ready."));
for (const signal of ["SIGINT", "SIGTERM"] as const)
  process.on(signal, () => server.close(() => process.exit(0)));
