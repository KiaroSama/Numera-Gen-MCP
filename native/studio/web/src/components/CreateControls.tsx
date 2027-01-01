"use client";

import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { isJson } from "@/lib/types";
import type { ModelItem, JsonValue, JsonObject } from "@/lib/types";

export type CreateTab = "image" | "video" | "audio" | "3d";

export const MODE_OPTIONS: Record<CreateTab, Array<{ value: string; label: string }>> = {
  image: [
    { value: "text-to-image", label: "Text to image" },
    { value: "image-to-image", label: "Image to image / Edit" },
    { value: "image-to-gif", label: "Image to GIF" },
  ],
  video: [
    { value: "text-to-video", label: "Text to video" },
    { value: "image-to-video", label: "Image to video" },
    { value: "video-to-video", label: "Video to video" },
    { value: "audio-to-video", label: "Audio to video" },
  ],
  audio: [
    { value: "text-to-audio", label: "Text to speech / music / audio" },
    { value: "image-to-audio", label: "Image to music" },
    { value: "audio-to-audio", label: "Audio to audio" },
    { value: "video-to-audio", label: "Video to audio" },
  ],
  "3d": [
    { value: "text-to-3d", label: "Text to 3D" },
    { value: "image-to-3d", label: "Image to 3D" },
    { value: "3d-to-3d", label: "3D to 3D" },
  ],
};

const numeric = new Set(
  "duration duration_seconds seed extra_noise_seed output_compression output_quality width height n num_outputs variants n_samples steps samplingSteps num_inference_steps num_frames stability similarity_boost style enhanceCreativity speed sample_rate bit_rate face_count lora_scale pitch volume temperature cfg_scale cfgScale guidance_scale scale upscale_factor creativity declared_blur_sigma batchSize image_width image_height num_images safety_tolerance target_polycount face_limit defry".split(
    " ",
  ),
);
const flags = new Set(
  "keep_original_sound grounding enable_copyright_detection audio generate_audio hdr enhance should_texture enable_pbr pbr texture prompt_upsampling force_instrumental loop safe_mode hide_watermark embed_exif_metadata return_binary use_speaker_boost human_confirmed".split(
    " ",
  ),
);

function fieldType(model: ModelItem, key: string) {
  return (
    model.parameters?.[key]?.type ??
    (numeric.has(key)
      ? "number"
      : flags.has(key)
        ? "boolean"
        : key === "contextImages"
          ? "array"
          : "string")
  );
}

function parseValue(value: string, key: string): JsonValue {
  try {
    const parsed: unknown = JSON.parse(value);
    if (!isJson(parsed)) {
      throw new Error("Invalid value");
    }
    return parsed;
  } catch {
    throw new Error(`Enter valid JSON for ${key}.`);
  }
}

export function readParameters(form: FormData, model: ModelItem) {
  const parameters: JsonObject = {};
  for (const key of model.controls ?? []) {
    const value = form.get(`param.${key}`);
    if (typeof value !== "string" || !value.trim()) {
      continue;
    }
    const type = fieldType(model, key);
    parameters[key] = type === "string" ? value.trim() : parseValue(value, key);
  }
  if (form.has("speaker")) {
    const voices = form.getAll("speakerVoice");
    parameters.speakers = form
      .getAll("speaker")
      .map((name, i) => ({ speaker: String(name).trim(), voice: String(voices[i]).trim() }));
  }
  const extra = String(form.get("extra") ?? "").trim();
  if (extra) {
    const parsed = parseValue(extra, "advanced parameters");
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      throw new Error("Advanced parameters must be a JSON object.");
    }
    for (const key of Object.keys(parsed)) {
      if (Object.hasOwn(parameters, key)) {
        throw new Error(`Set ${key} only once.`);
      }
    }
    return { ...parameters, ...parsed };
  }
  return parameters;
}

function dataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("Could not read reference file."));
    reader.readAsDataURL(file);
  });
}

export async function readReferences(form: FormData, count: number) {
  const files = form.getAll("source");
  const roles = form.getAll("role");
  const kinds = form.getAll("kind");
  let size = 0;
  for (const file of files) {
    if (typeof file !== "string") {
      size += Math.ceil(file.size / 3) * 4;
    }
  }
  if (size * count > 4 * 1024 * 1024) {
    throw new Error(
      "Attachments exceed the 4 MiB request limit. Use smaller files, HTTPS references or fewer prompts.",
    );
  }
  return Promise.all(
    files.map(async (file, i) => {
      const role = String(roles[i]).trim();
      const kind = String(kinds[i]);
      if (typeof file !== "string") {
        if (!file.size) {
          throw new Error("Select a file or remove the empty reference.");
        }
        return { kind, role, data_url: await dataUrl(file) };
      }
      if (!file.trim().startsWith("https://")) {
        throw new Error("Provide an HTTPS reference or remove the empty row.");
      }
      return { kind, role, url: file.trim() };
    }),
  );
}

function ReferenceRow({
  mode,
  model,
  remove,
}: {
  mode: string;
  model: ModelItem;
  remove: () => void;
}) {
  const source = mode.split("-to-")[0];
  const initial = source === "text" ? "image" : source;
  const [remote, setRemote] = useState(Boolean(model.public_urls));
  const [kind, setKind] = useState(initial);
  const [role, setRole] = useState(initial === "3d" ? "mesh" : initial);
  return (
    <div className="grid gap-2 rounded-xl border border-[var(--border)] p-3">
      <div className="flex flex-wrap items-center gap-2">
        <select
          className="studio-select"
          name="kind"
          aria-label="Reference kind"
          value={kind}
          onChange={(ev) => {
            const next = ev.target.value;
            setKind(next);
            setRole(next === "3d" ? "mesh" : next);
          }}
        >
          {["image", "audio", "video", "3d"].map((k) => (
            <option key={k}>{k}</option>
          ))}
        </select>
        <label className="flex-1">
          Role
          <input
            name="role"
            className="studio-input"
            list="reference-roles"
            value={role}
            onChange={(ev) => setRole(ev.target.value)}
          />
        </label>
        <button type="button" className="btn" aria-label="Remove reference" onClick={remove}>
          <Trash2 size={14} />
        </button>
      </div>
      <label>
        <input
          type="checkbox"
          checked={remote}
          disabled={model.public_urls}
          onChange={(ev) => setRemote(ev.target.checked)}
        />{" "}
        Public HTTPS URL
      </label>
      {remote ? (
        <input
          key="url"
          className="studio-input"
          name="source"
          type="url"
          aria-label="Reference URL"
          placeholder="https://…"
        />
      ) : (
        <input
          key={kind}
          name="source"
          aria-label="Reference file"
          type="file"
          accept={kind === "3d" ? ".glb,.gltf,.obj" : `${kind}/*`}
        />
      )}
    </div>
  );
}

export function CreateControls({ model, mode }: { model: ModelItem; mode: string }) {
  const [rows, setRows] = useState<Array<string>>([]);
  const [duet, setDuet] = useState(false);
  const controls = model.controls ?? [];
  const roles = Object.keys(model.bindings ?? {}).filter((k) => k !== "prompt");
  const registeredPixai =
    model.provider === "pixai" && model.engine === "pixai-image" && model.id === "tsubaki-inpaint";
  return (
    <div className="space-y-4 text-xs">
      {controls.includes("speakers") && (
        <>
          <label>
            <input type="checkbox" checked={duet} onChange={(ev) => setDuet(ev.target.checked)} />{" "}
            Two speakers · match the names in your script
            {model.id.startsWith("gemini-3.8-") && duet && (
              <span className="block mt-2">
                Use one turn per line, for example “Alex: Hello” then “Sam: Hi”. Separate batch
                scripts with a blank line.
              </span>
            )}
          </label>
          {duet &&
            [1, 2].map((i) => (
              <div key={i} className="grid grid-cols-2 gap-2">
                <input
                  className="studio-input"
                  name="speaker"
                  aria-label={`Speaker ${i}`}
                  placeholder={`Speaker ${i}`}
                />
                <input
                  className="studio-input"
                  name="speakerVoice"
                  aria-label={`Voice ${i}`}
                  placeholder={i === 1 ? "Kore" : "Puck"}
                />
              </div>
            ))}
        </>
      )}
      <div className="grid gap-3 md:grid-cols-2">
        {controls
          .filter(
            (k) =>
              k !== "speakers" &&
              (!duet || k !== "voice") &&
              !(model.engine === "kling" && mode === "image-to-video" && k === "aspect_ratio"),
          )
          .map((key) => {
            const spec = model.parameters?.[key];
            const type = fieldType(model, key);
            const values = spec?.values ?? (type === "boolean" ? [true, false] : undefined);
            const name = `param.${key}`;
            return (
              <label key={key} className="grid gap-1 break-all">
                {key}
                {model.required?.includes(key) || (model.engine === "kling" && key === "duration")
                  ? " (required)"
                  : ""}
                {values ? (
                  <select className="studio-select" name={name}>
                    <option value="">Default</option>
                    {values.map((v) => (
                      <option key={String(v)} value={String(v)}>
                        {String(v)}
                      </option>
                    ))}
                  </select>
                ) : (
                  <input
                    className="studio-input"
                    name={name}
                    type={["integer", "number"].includes(type) ? "number" : "text"}
                    step={type === "integer" ? 1 : "any"}
                    min={spec?.min}
                    max={spec?.max}
                    placeholder={
                      type === "array" || type === "object"
                        ? "JSON"
                        : spec?.min !== undefined && spec.max !== undefined
                          ? `${spec.min} – ${spec.max}`
                          : "Default"
                    }
                  />
                )}
              </label>
            );
          })}
      </div>
      <details>
        <summary>Advanced parameters (JSON)</summary>
        <textarea
          className="studio-input mono mt-2"
          rows={3}
          name="extra"
          aria-label="Advanced parameters"
          placeholder="{}"
        />
      </details>
      {registeredPixai ? (
        <p className="rounded-lg border border-[var(--border)] p-3 text-[var(--fg-muted)]">
          Existing PixAI media IDs only. Provide the base image ID; for outpaint or a masked edit,
          supply both the mask ID and the gray-masked image ID. Omit both for a whole-image redraw.
          Numera does not upload or verify the geometry of these registered images.
        </p>
      ) : (
        <div className="space-y-2">
          {roles.length > 0 && <p>Reference roles · {roles.join(", ")}</p>}
          <datalist id="reference-roles">
            {(roles.length > 0
              ? roles
              : [
                  "image",
                  "mask",
                  "reference",
                  "first_frame",
                  "last_frame",
                  "audio",
                  "video",
                  "mesh",
                ]
            ).map((r) => (
              <option key={r} value={r} />
            ))}
          </datalist>
          {rows.map((id) => (
            <ReferenceRow
              key={id}
              mode={mode}
              model={model}
              remove={() => setRows((prev) => prev.filter((r) => r !== id))}
            />
          ))}
          <button
            className="btn"
            type="button"
            disabled={rows.length >= 50}
            onClick={() => setRows((prev) => [...prev, crypto.randomUUID()])}
          >
            <Plus size={14} />
            Add reference
          </button>
        </div>
      )}
    </div>
  );
}
