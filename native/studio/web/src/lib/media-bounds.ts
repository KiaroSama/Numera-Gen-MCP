import { isRecord as object } from "./preview-contract.ts";

export const MAX_GLB_BYTES = 64 * 1024 * 1024;
export const MAX_AUDIO_BYTES = 32 * 1024 * 1024;

/** Read authenticated local media with an actual streaming limit, even without Content-Length. */
export async function readLocalMedia(
  src: string,
  maxBytes: number,
  signal: AbortSignal,
): Promise<ArrayBuffer> {
  const url = new URL(src, window.location.href);
  if (url.origin !== window.location.origin) {
    throw new Error("Only local media can be previewed.");
  }
  const response = await fetch(url, { signal, credentials: "same-origin", cache: "no-store" });
  if (!response.ok || !response.body) {
    throw new Error("Media is unavailable. Reload the receipt or download the output.");
  }
  const declared = Number(response.headers.get("Content-Length"));
  if (Number.isFinite(declared) && declared > maxBytes) {
    await response.body.cancel();
    throw new Error(
      "This file exceeds the interactive preview limit. Download it to open locally.",
    );
  }
  const reader = response.body.getReader();
  const chunks: Array<Uint8Array> = [];
  let size = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) {
        break;
      }
      size += value.byteLength;
      if (size > maxBytes) {
        throw new Error(
          "This file exceeds the interactive preview limit. Download it to open locally.",
        );
      }
      chunks.push(value);
    }
  } catch (error) {
    await reader.cancel().catch(() => {});
    throw error;
  } finally {
    reader.releaseLock();
  }
  const result = new Uint8Array(size);
  let offset = 0;
  for (const chunk of chunks) {
    result.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return result.buffer;
}

/** Restrict GLB parsing to bounded self-contained assets; no URI fetches or decoder downloads. */
export function validateGlb(bytes: ArrayBuffer): void {
  if (bytes.byteLength < 20 || bytes.byteLength > MAX_GLB_BYTES) {
    throw new Error("Invalid GLB size.");
  }
  const view = new DataView(bytes);
  if (
    view.getUint32(0, true) !== 0x46_54_6c_67 ||
    view.getUint32(4, true) !== 2 ||
    view.getUint32(8, true) !== bytes.byteLength
  ) {
    throw new Error("Invalid GLB header.");
  }
  const length = view.getUint32(12, true);
  if (
    length === 0 ||
    length > 4 * 1024 * 1024 ||
    length % 4 !== 0 ||
    20 + length > bytes.byteLength ||
    view.getUint32(16, true) !== 0x4e_4f_53_4a
  ) {
    throw new Error("Invalid GLB metadata.");
  }
  const metadata: unknown = JSON.parse(
    new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array(bytes, 20, length)),
  );
  if (!object(metadata) || !object(metadata.asset) || metadata.asset.version !== "2.0") {
    throw new Error("Unsupported GLB version.");
  }
  for (const field of ["buffers", "images"]) {
    const entries = metadata[field];
    if (entries !== undefined && (!Array.isArray(entries) || entries.length > 256)) {
      throw new Error("GLB asset count exceeds preview limits.");
    }
    if (
      Array.isArray(entries) &&
      entries.some((entry: unknown) => !object(entry) || entry.uri !== undefined)
    ) {
      throw new Error(
        "External or data URI resources are disabled. Download this model to inspect it locally.",
      );
    }
  }
  for (const [field, limit] of [
    ["nodes", 10_000],
    ["meshes", 2000],
    ["materials", 2000],
    ["accessors", 10_000],
    ["bufferViews", 10_000],
    ["textures", 256],
  ] as const) {
    const entries = metadata[field];
    if (entries !== undefined && (!Array.isArray(entries) || entries.length > limit)) {
      throw new Error("GLB complexity exceeds preview limits.");
    }
  }
  if (
    Array.isArray(metadata.accessors) &&
    metadata.accessors.some(
      (accessor: unknown) =>
        !object(accessor) ||
        typeof accessor.count !== "number" ||
        !Number.isSafeInteger(accessor.count) ||
        accessor.count < 0 ||
        accessor.count > 2_000_000,
    )
  ) {
    throw new Error("GLB geometry exceeds preview limits.");
  }
  if (Array.isArray(metadata.accessors)) {
    let elements = 0;
    const components: Record<string, number> = {
      SCALAR: 1,
      VEC2: 2,
      VEC3: 3,
      VEC4: 4,
      MAT2: 4,
      MAT3: 9,
      MAT4: 16,
    };
    for (const accessor of metadata.accessors) {
      if (object(accessor) && typeof accessor.count === "number") {
        elements +=
          accessor.count *
          (typeof accessor.type === "string" ? (components[accessor.type] ?? 16) : 16);
      }
    }
    if (elements > 8_000_000) {
      throw new Error("GLB decoded geometry exceeds the preview budget.");
    }
  }
  if (
    Array.isArray(metadata.extensionsRequired) &&
    metadata.extensionsRequired.some(
      (extension: unknown) =>
        typeof extension !== "string" ||
        ["KHR_draco_mesh_compression", "KHR_texture_basisu", "EXT_meshopt_compression"].includes(
          extension,
        ),
    )
  ) {
    throw new Error("This model requires an unsupported decoder. Download it to inspect locally.");
  }
  let offset = 20 + length;
  let binaryStart = 0;
  let binaryLength = 0;
  while (offset < bytes.byteLength) {
    if (offset + 8 > bytes.byteLength) {
      throw new Error("Truncated GLB chunk.");
    }
    const chunkLength = view.getUint32(offset, true);
    if (chunkLength % 4 !== 0 || offset + 8 + chunkLength > bytes.byteLength) {
      throw new Error("Invalid GLB chunk length.");
    }
    if (view.getUint32(offset + 4, true) === 0x00_4e_49_42) {
      if (binaryStart) {
        throw new Error("Duplicate GLB binary chunk.");
      }
      binaryStart = offset + 8;
      binaryLength = chunkLength;
    }
    offset += 8 + chunkLength;
  }
  let totalPixels = 0;
  if (Array.isArray(metadata.images)) {
    for (const image of metadata.images) {
      if (
        !object(image) ||
        typeof image.bufferView !== "number" ||
        !Number.isSafeInteger(image.bufferView) ||
        !Array.isArray(metadata.bufferViews)
      ) {
        throw new Error("Invalid embedded GLB image.");
      }
      const range: unknown = metadata.bufferViews[image.bufferView];
      if (
        !object(range) ||
        range.buffer !== 0 ||
        typeof range.byteLength !== "number" ||
        !Number.isSafeInteger(range.byteLength) ||
        range.byteLength <= 0
      ) {
        throw new Error("Invalid GLB image range.");
      }
      const start = range.byteOffset ?? 0;
      if (
        typeof start !== "number" ||
        !Number.isSafeInteger(start) ||
        start < 0 ||
        start + range.byteLength > binaryLength ||
        !binaryStart
      ) {
        throw new Error("GLB image range exceeds the embedded buffer.");
      }
      totalPixels += imagePixels(new Uint8Array(bytes, binaryStart + start, range.byteLength));
      if (totalPixels > 32_000_000) {
        throw new Error("GLB textures exceed the decoded pixel budget.");
      }
    }
  }
}

function imagePixels(bytes: Uint8Array): number {
  let width = 0;
  let height = 0;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (
    bytes.length >= 24 &&
    view.getUint32(0) === 0x89_50_4e_47 &&
    view.getUint32(4) === 0x0d_0a_1a_0a
  ) {
    width = view.getUint32(16);
    height = view.getUint32(20);
  } else if (bytes[0] === 255 && bytes[1] === 216) {
    let cursor = 2;
    while (cursor + 8 < Math.min(bytes.length, 1_000_000)) {
      if (bytes[cursor] !== 255) {
        break;
      }
      const marker = bytes[cursor + 1];
      if (marker === 255) {
        cursor += 1;
        continue;
      }
      if (marker === 217 || marker === 218) {
        break;
      }
      const size = view.getUint16(cursor + 2);
      if (size < 2 || cursor + 2 + size > bytes.length) {
        break;
      }
      if ([192, 193, 194, 195, 197, 198, 199, 201, 202, 203, 205, 206, 207].includes(marker)) {
        height = view.getUint16(cursor + 5);
        width = view.getUint16(cursor + 7);
        break;
      }
      cursor += 2 + size;
    }
  }
  if (!width || !height || width > 8192 || height > 8192 || width * height > 16_000_000) {
    throw new Error("GLB texture dimensions or image format exceed preview limits.");
  }
  return width * height;
}
