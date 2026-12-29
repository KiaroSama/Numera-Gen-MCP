"use client";

import { Plus, Trash2, Upload } from "lucide-react";

export type CreateTab = "image" | "video" | "audio" | "3d";

export interface RefAttachment {
  id: string;
  name: string;
  mime: string;
  kind: "image" | "audio";
  role: "image" | "audio" | "mask";
  dataUrl: string;
}

export interface SpeakerRow {
  speaker: string;
  voice: string;
}

export const MODE_OPTIONS: Record<CreateTab, Array<{ value: string; label: string }>> = {
  image: [
    { value: "text-to-image", label: "Text to image" },
    { value: "image-to-image", label: "Image to image / Edit" },
  ],
  video: [
    { value: "text-to-video", label: "Text to video" },
    { value: "image-to-video", label: "Image to video" },
  ],
  audio: [
    { value: "text-to-audio", label: "Text to speech / audio" },
    { value: "text-to-music", label: "Text to music" },
    { value: "audio-to-audio", label: "Audio to audio" },
  ],
  "3d": [
    { value: "text-to-3d", label: "Text to 3D" },
    { value: "image-to-3d", label: "Image to 3D" },
  ],
};

const MAX_REF_BYTES = 10 * 1024 * 1024;

interface CreateControlsProps {
  tab: CreateTab;
  mode: string;
  onModeChange: (mode: string) => void;
  refs: Array<RefAttachment>;
  onAddRef: (ref: RefAttachment) => void;
  onRemoveRef: (id: string) => void;
  onError: (msg: string | null) => void;
  resolution: string;
  onResolutionChange: (v: string) => void;
  aspectRatio: string;
  onAspectRatioChange: (v: string) => void;
  duration: string;
  onDurationChange: (v: string) => void;
  voice: string;
  onVoiceChange: (v: string) => void;
  audioFormat: string;
  onAudioFormatChange: (v: string) => void;
  speed: string;
  onSpeedChange: (v: string) => void;
  speakers: Array<SpeakerRow>;
  onSpeakersChange: React.Dispatch<React.SetStateAction<Array<SpeakerRow>>>;
}

export function CreateControls({
  tab,
  mode,
  onModeChange,
  refs,
  onAddRef,
  onRemoveRef,
  onError,
  resolution,
  onResolutionChange,
  aspectRatio,
  onAspectRatioChange,
  duration,
  onDurationChange,
  voice,
  onVoiceChange,
  audioFormat,
  onAudioFormatChange,
  speed,
  onSpeedChange,
  speakers,
  onSpeakersChange,
}: CreateControlsProps) {
  const handleFileAttach = (ev: React.ChangeEvent<HTMLInputElement>, forceMask: boolean) => {
    const list = ev.target.files;
    if (!list || list.length === 0) {
      return;
    }
    onError(null);
    for (const file of Array.from(list)) {
      if (file.size > MAX_REF_BYTES) {
        onError(`File "${file.name}" exceeds the 10 MB reference limit.`);
        continue;
      }
      const isAudio = file.type.startsWith("audio/");
      const isImage = file.type.startsWith("image/");
      if (!isAudio && !isImage) {
        onError(`Unsupported reference type for "${file.name}". Use an image or audio file.`);
        continue;
      }
      if (forceMask && !isImage) {
        onError("Mask files must be images.");
        continue;
      }
      const kind: "image" | "audio" = isAudio ? "audio" : "image";
      const role: "image" | "audio" | "mask" = forceMask ? "mask" : kind;
      const reader = new FileReader();
      reader.onload = () => {
        const result = reader.result;
        if (typeof result === "string") {
          onAddRef({
            id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
            name: file.name,
            mime: file.type,
            kind,
            role,
            dataUrl: result,
          });
        }
      };
      reader.readAsDataURL(file);
    }
    ev.target.value = "";
  };

  return (
    <div className="space-y-4">
      <div className="grid gap-4 md:grid-cols-2">
        <div>
          <label className="mb-1.5 block text-xs font-medium text-[var(--fg-muted)]">Mode</label>
          <select
            value={mode}
            onChange={(ev) => onModeChange(ev.target.value)}
            className="studio-select w-full"
          >
            {MODE_OPTIONS[tab].map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>
        <div className="flex flex-wrap items-end gap-2">
          <label className="btn cursor-pointer !text-xs">
            <Upload size={14} />
            Add reference
            <input
              type="file"
              accept="image/*,audio/*"
              multiple
              className="sr-only"
              onChange={(ev) => handleFileAttach(ev, false)}
            />
          </label>
          {tab === "image" && (
            <label className="btn cursor-pointer !text-xs">
              <Upload size={14} />
              Add mask
              <input
                type="file"
                accept="image/*"
                className="sr-only"
                onChange={(ev) => handleFileAttach(ev, true)}
              />
            </label>
          )}
        </div>
      </div>

      {refs.length > 0 && (
        <div className="flex flex-wrap gap-2">
          {refs.map((r) => (
            <span
              key={r.id}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-1 text-xs"
            >
              <span className="max-w-[160px] truncate">{r.name}</span>
              <span className="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--accent)]">
                {r.role}
              </span>
              <button
                type="button"
                aria-label={`Remove ${r.name}`}
                onClick={() => onRemoveRef(r.id)}
                className="text-[var(--fg-soft)] hover:text-[var(--bad)]"
              >
                <Trash2 size={12} />
              </button>
            </span>
          ))}
        </div>
      )}

      {(tab === "image" || tab === "video") && (
        <div className="grid gap-4 sm:grid-cols-3">
          <div>
            <label className="mb-1.5 block text-xs font-medium text-[var(--fg-muted)]">
              Resolution
            </label>
            <select
              value={resolution}
              onChange={(ev) => onResolutionChange(ev.target.value)}
              className="studio-select w-full"
            >
              <option value="">Provider default</option>
              <option value="1K">1K</option>
              <option value="2K">2K</option>
              <option value="4K">4K</option>
            </select>
          </div>
          <div>
            <label className="mb-1.5 block text-xs font-medium text-[var(--fg-muted)]">
              Aspect ratio
            </label>
            <select
              value={aspectRatio}
              onChange={(ev) => onAspectRatioChange(ev.target.value)}
              className="studio-select w-full"
            >
              <option value="">Provider default</option>
              <option value="1:1">1:1 (Square)</option>
              <option value="16:9">16:9 (Wide)</option>
              <option value="9:16">9:16 (Vertical)</option>
              <option value="4:3">4:3</option>
              <option value="3:4">3:4</option>
            </select>
          </div>
          {tab === "video" && (
            <div>
              <label className="mb-1.5 block text-xs font-medium text-[var(--fg-muted)]">
                Duration (seconds)
              </label>
              <input
                type="number"
                min={1}
                max={60}
                value={duration}
                onChange={(ev) => onDurationChange(ev.target.value)}
                className="studio-input"
              />
            </div>
          )}
        </div>
      )}

      {tab === "audio" && (
        <div className="space-y-4">
          <div className="grid gap-4 sm:grid-cols-3">
            <div>
              <label className="mb-1.5 block text-xs font-medium text-[var(--fg-muted)]">
                Voice ID
              </label>
              <input
                type="text"
                value={voice}
                onChange={(ev) => onVoiceChange(ev.target.value)}
                placeholder="e.g. Kore"
                className="studio-input"
              />
            </div>
            <div>
              <label className="mb-1.5 block text-xs font-medium text-[var(--fg-muted)]">
                Output format
              </label>
              <select
                value={audioFormat}
                onChange={(ev) => onAudioFormatChange(ev.target.value)}
                className="studio-select w-full"
              >
                <option value="mp3">MP3</option>
                <option value="wav">WAV</option>
                <option value="opus">Opus (Ogg)</option>
                <option value="flac">FLAC</option>
              </select>
            </div>
            <div>
              <label className="mb-1.5 block text-xs font-medium text-[var(--fg-muted)]">
                Speed (0.5–2.0)
              </label>
              <input
                type="number"
                step="0.1"
                min="0.5"
                max="2.0"
                value={speed}
                onChange={(ev) => onSpeedChange(ev.target.value)}
                className="studio-input"
              />
            </div>
          </div>

          <div className="space-y-2 rounded-xl border border-[var(--border)] bg-[var(--bg-input)] p-3">
            <div className="flex items-center justify-between">
              <span className="text-xs font-medium text-[var(--fg-muted)]">
                Multi-speaker voices (optional)
              </span>
              <button
                type="button"
                className="btn !px-2.5 !py-1 !text-xs"
                onClick={() =>
                  onSpeakersChange((prev) => [
                    ...prev,
                    { speaker: `Speaker ${prev.length + 1}`, voice: "" },
                  ])
                }
              >
                <Plus size={12} />
                Add speaker
              </button>
            </div>
            {speakers.map((row, idx) => (
              <div key={idx} className="grid grid-cols-[1fr_1fr_auto] gap-2">
                <input
                  type="text"
                  value={row.speaker}
                  placeholder="Speaker label"
                  aria-label={`Speaker ${idx + 1} label`}
                  onChange={(ev) =>
                    onSpeakersChange((prev) =>
                      prev.map((s, i) => (i === idx ? { ...s, speaker: ev.target.value } : s)),
                    )
                  }
                  className="studio-input !py-1.5 !text-xs"
                />
                <input
                  type="text"
                  value={row.voice}
                  placeholder="Voice ID (e.g. Puck)"
                  aria-label={`Speaker ${idx + 1} voice`}
                  onChange={(ev) =>
                    onSpeakersChange((prev) =>
                      prev.map((s, i) => (i === idx ? { ...s, voice: ev.target.value } : s)),
                    )
                  }
                  className="studio-input !py-1.5 !text-xs"
                />
                <button
                  type="button"
                  aria-label={`Remove speaker ${idx + 1}`}
                  onClick={() => onSpeakersChange((prev) => prev.filter((_, i) => i !== idx))}
                  className="btn !px-2 !py-1.5 !text-xs"
                >
                  <Trash2 size={12} />
                </button>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
