// Deterministic bundler: externalizes inline <script> blocks from Next.js static export
// so Studio runs under strict CSP `script-src 'self'`, then packs `out/` into `../web_bundle.zip`.
import { log } from "./log.ts";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { deflateRawSync } from "node:zlib";

const WEB_ROOT = join(import.meta.dirname, "..");
const OUT_DIR = join(WEB_ROOT, "out");
const BUNDLE_PATH = join(WEB_ROOT, "..", "web_bundle.zip");
const BASE_PREFIX = "/__NUMERA_BASE__";
const VERIFY = process.argv.includes("--verify");

function sha256(buf: Uint8Array): string {
  return createHash("sha256").update(buf).digest("hex");
}

function walkFiles(dir: string): string[] {
  const out: string[] = [];
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) {
      out.push(...walkFiles(full));
    } else {
      out.push(full);
    }
  }
  return out;
}

function crc32(buf: Buffer): number {
  let crc = 0xffffffff;
  for (let i = 0; i < buf.length; i += 1) {
    crc ^= buf[i] ?? 0;
    for (let j = 0; j < 8; j += 1) {
      const mask = -(crc & 1);
      crc = (crc >>> 1) ^ (0xedb88320 & mask);
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function buildDeterministicZip(files: Map<string, Buffer>): Buffer {
  const names = [...files.keys()].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  const localParts: Buffer[] = [];
  const centralParts: Buffer[] = [];
  let offset = 0;
  // Fixed DOS timestamp: 1980-01-01 00:00:00
  const modTime = 0;
  const modDate = (1 << 5) | 1;

  for (const name of names) {
    const raw = files.get(name);
    if (!raw) continue;
    const nameBuf = Buffer.from(name, "utf8");
    const compressed = deflateRawSync(raw, { level: 9 });
    const crc = crc32(raw);

    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x0800, 6);
    local.writeUInt16LE(8, 8);
    local.writeUInt16LE(modTime, 10);
    local.writeUInt16LE(modDate, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(compressed.length, 18);
    local.writeUInt32LE(raw.length, 22);
    local.writeUInt16LE(nameBuf.length, 26);
    local.writeUInt16LE(0, 28);
    localParts.push(local, nameBuf, compressed);

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0x0800, 8);
    central.writeUInt16LE(8, 10);
    central.writeUInt16LE(modTime, 12);
    central.writeUInt16LE(modDate, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(compressed.length, 20);
    central.writeUInt32LE(raw.length, 24);
    central.writeUInt16LE(nameBuf.length, 28);
    central.writeUInt16LE(0, 30);
    central.writeUInt16LE(0, 32);
    central.writeUInt16LE(0, 34);
    central.writeUInt16LE(0, 36);
    central.writeUInt32LE(0, 38);
    central.writeUInt32LE(offset, 42);
    centralParts.push(central, nameBuf);

    offset += local.length + nameBuf.length + compressed.length;
  }

  const centralBuf = Buffer.concat(centralParts);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(names.length, 8);
  eocd.writeUInt16LE(names.length, 10);
  eocd.writeUInt32LE(centralBuf.length, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20);
  return Buffer.concat([...localParts, centralBuf, eocd]);
}

function externalizeInlineScripts(html: string, extraAssets: Map<string, Buffer>): string {
  const scriptRe = /<script\b([^>]*)>([\s\S]*?)<\/script>/gi;
  return html.replace(scriptRe, (full, attrs: string, body: string) => {
    if (/\bsrc\s*=/i.test(attrs)) {
      return full;
    }
    const trimmed = body.trim();
    if (!trimmed) {
      return "";
    }
    if (/\btype\s*=\s*["']application\/ld\+json["']/i.test(attrs)) {
      return full;
    }
    const hash = sha256(Buffer.from(trimmed, "utf8")).slice(0, 12);
    const assetRel = `_next/static/chunks/boot-${hash}.js`;
    if (!extraAssets.has(assetRel)) {
      extraAssets.set(assetRel, Buffer.from(trimmed, "utf8"));
    }
    return `<script src="${BASE_PREFIX}/${assetRel}" defer></script>`;
  });
}

function log(level: "DEBUG" | "INFO" | "WARNING" | "ERROR", message: string): void {
  if (level === "DEBUG" && !process.env.NUMERA_DEBUG) {
    return;
  }
  const stream = level === "ERROR" || level === "WARNING" ? process.stderr : process.stdout;
  stream.write(`${new Date().toISOString()} ${level} ${message}\n`);
}

// Next may serialize page and layout metadata in either order.
function normalizeHead(html: string, missing: boolean): string {
  const end = html.indexOf("</head>");
  if (end < 0) {
    return html;
  }
  const metadata: string[] = [];
  const head = html
    .slice(0, end)
    .replaceAll(
      /<title>[^<]*<\/title>|<meta name="description"[^>]*>|<link rel="icon"[^>]*>/gu,
      (tag) => {
        metadata.push(tag);
        return "";
      },
    );
  const hasMissingTitle = missing && metadata.some((tag) => tag.startsWith("<title>404"));
  const tags = metadata.filter(
    (tag) => !hasMissingTitle || !tag.startsWith("<title>") || tag.startsWith("<title>404"),
  );
  return head + tags.sort().join("") + html.slice(end);
}

function main(): void {
  log("DEBUG", "Reading Studio export");
  const files = new Map<string, Buffer>();
  const all = walkFiles(OUT_DIR);
  for (const abs of all) {
    const rel = relative(OUT_DIR, abs).split(sep).join("/");
    if (rel.endsWith(".txt") && rel.startsWith("index.")) continue;
    if (rel.endsWith(".html")) {
      let html = readFileSync(abs, "utf8");
      // Replace any Next.js root-relative /_next/ refs missed by assetPrefix.
      html = html.replaceAll('"/favicon.ico"', `"${BASE_PREFIX}/logo.png"`);
      html = html.replaceAll('href="/_next/', `href="${BASE_PREFIX}/_next/`);
      html = html.replaceAll('src="/_next/', `src="${BASE_PREFIX}/_next/`);
      html = normalizeHead(
        externalizeInlineScripts(html, files),
        rel === "404.html" || rel === "_not-found.html",
      );
      // Assert zero inline executable scripts remain.
      const checkRe = /<script\b([^>]*)>([\s\S]*?)<\/script>/gi;
      let m: RegExpExecArray | null;
      while ((m = checkRe.exec(html)) !== null) {
        const attrs = m[1] ?? "";
        const body = (m[2] ?? "").trim();
        if (!/\bsrc\s*=/i.test(attrs) && body.length > 0) {
          throw new Error(`Inline executable script remained in ${rel}`);
        }
      }
      files.set(rel, Buffer.from(html, "utf8"));
    } else {
      files.set(rel, readFileSync(abs));
    }
  }
  if (!files.has("index.html")) {
    throw new Error("Next.js static export did not produce out/index.html");
  }
  const zip = buildDeterministicZip(files);
  if (VERIFY) {
    const committed = readFileSync(BUNDLE_PATH);
    if (sha256(committed) !== sha256(zip)) {
      throw new Error(
        `web_bundle.zip hash mismatch (committed=${sha256(committed).slice(0, 12)} built=${sha256(zip).slice(0, 12)})`,
      );
    }
    log("INFO", `Verified web_bundle.zip (${zip.length} bytes, ${files.size} entries).`);
    return;
  }
  writeFileSync(BUNDLE_PATH, zip);
  log("INFO", `Packed web_bundle.zip (${zip.length} bytes, ${files.size} entries).`);
}

try {
  main();
} catch (error) {
  log("ERROR", error instanceof Error ? error.message : "Studio bundle operation failed.");
  process.exitCode = 1;
}
