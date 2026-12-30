"use client";

import { useEffect, useRef, useState } from "react";
import { Download, Music, RefreshCw } from "lucide-react";
import { MAX_AUDIO_BYTES, readLocalMedia } from "@/lib/media-bounds";
import { mediaKind } from "@/lib/preview-contract";
import { GlbViewer } from "./GlbViewer";

function AudioPlayer({ src, onError }: { src: string; onError: () => void }) {
  const audio = useRef<HTMLAudioElement>(null);
  const pending = useRef<AbortController | null>(null);
  const context = useRef<AudioContext | null>(null);
  const [peaks, setPeaks] = useState<Array<number>>([]);
  const [duration, setDuration] = useState(0);
  const [position, setPosition] = useState(0);
  const [loading, setLoading] = useState(false);
  const [waveError, setWaveError] = useState<string | null>(null);
  useEffect(
    () => () => {
      pending.current?.abort();
      void context.current?.close().catch(() => {});
      context.current = null;
    },
    [src],
  );

  const loadWaveform = async () => {
    if (pending.current || !window.AudioContext) {
      return;
    }
    const mediaDuration = audio.current?.duration ?? 0;
    if (!Number.isFinite(mediaDuration) || mediaDuration <= 0 || mediaDuration > 180) {
      setWaveError(
        "Waveform preview requires loaded metadata and audio no longer than 3 minutes. Native playback remains available.",
      );
      return;
    }
    const controller = new AbortController();
    pending.current = controller;
    setLoading(true);
    setWaveError(null);
    try {
      const audioContext = new AudioContext();
      context.current = audioContext;
      await audioContext.resume();
      const bytes = await readLocalMedia(src, MAX_AUDIO_BYTES, controller.signal);
      const decoded = await audioContext.decodeAudioData(bytes);
      if (controller.signal.aborted) {
        return;
      }
      if (
        decoded.duration > 180 ||
        decoded.length * decoded.numberOfChannels > 16_000_000 ||
        decoded.sampleRate > 96_000
      ) {
        throw new Error(
          "Waveform preview exceeds the decoded sample budget. The audio player remains available.",
        );
      }
      const samples = decoded.getChannelData(0);
      const bins = 256;
      const stride = Math.max(1, Math.floor(samples.length / bins));
      const values = Array.from({ length: bins }, (_, bin) => {
        let peak = 0;
        const start = bin * stride;
        const end = Math.min(samples.length, start + stride);
        for (let index = start; index < end; index += Math.max(1, Math.floor(stride / 512))) {
          peak = Math.max(peak, Math.abs(samples[index] ?? 0));
        }
        return peak;
      });
      setPeaks(values);
    } catch (error) {
      if (!controller.signal.aborted) {
        setWaveError(
          error instanceof Error
            ? error.message
            : "Waveform decoding is unavailable for this format.",
        );
      }
    } finally {
      await context.current?.close().catch(() => {});
      context.current = null;
      pending.current = null;
      if (!controller.signal.aborted) {
        setLoading(false);
      }
    }
  };

  return (
    <div className="w-full max-w-md space-y-3">
      <Music size={30} className="mx-auto text-[var(--accent)]" />
      {peaks.length > 0 ? (
        <>
          <svg
            viewBox="0 0 512 90"
            className="w-full rounded-lg bg-[var(--bg-input)]"
            role="img"
            aria-label="Waveform decoded from this audio"
          >
            {peaks.map((peak, index) => (
              <line
                key={index}
                x1={index * 2 + 1}
                x2={index * 2 + 1}
                y1={45 - peak * 40}
                y2={45 + peak * 40}
                stroke="currentColor"
                className="text-[var(--accent)]"
              />
            ))}
            <line
              x1={duration ? (position / duration) * 512 : 0}
              x2={duration ? (position / duration) * 512 : 0}
              y1={0}
              y2={90}
              stroke="currentColor"
              className="text-[var(--fg)]"
            />
          </svg>
          <input
            type="range"
            aria-label="Seek audio"
            min={0}
            max={duration || 1}
            step={0.1}
            value={Math.min(position, duration || 1)}
            disabled={!duration}
            className="w-full"
            onChange={(event) => {
              if (audio.current) {
                audio.current.currentTime = Number(event.target.value);
                setPosition(audio.current.currentTime);
              }
            }}
          />
        </>
      ) : (
        <button
          type="button"
          className="btn mx-auto !text-xs"
          disabled={loading}
          onClick={() => void loadWaveform()}
        >
          {loading ? "Decoding waveform…" : "Show actual waveform"}
        </button>
      )}
      <audio
        ref={audio}
        src={src}
        controls
        preload="metadata"
        className="w-full"
        onError={onError}
        onLoadedMetadata={() => {
          const value = audio.current?.duration ?? 0;
          setDuration(Number.isFinite(value) ? value : 0);
        }}
        onTimeUpdate={() => setPosition(audio.current?.currentTime ?? 0)}
      />
      {waveError && (
        <p role="status" className="text-xs text-[var(--fg-muted)]">
          {waveError}
        </p>
      )}
    </div>
  );
}

export function MediaPreview({
  src,
  mime,
  kind,
  alt = "Generated output",
  downloadUrl,
}: {
  src: string;
  mime?: string;
  kind?: string;
  alt?: string;
  downloadUrl?: string;
}) {
  const [failed, setFailed] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [loaded, setLoaded] = useState<string | null>(null);
  const actual = mediaKind(mime, kind);
  const mediaKey = `${src}:${attempt}`;
  return (
    <div className="w-full space-y-3" data-media-kind={actual}>
      {failed === mediaKey ? (
        <div role="status" className="space-y-3 p-5 text-center text-xs text-[var(--fg-muted)]">
          <p>
            This preview could not be loaded. The original output is still available for download.
          </p>
          <button
            type="button"
            className="btn !text-xs"
            onClick={() => {
              setFailed(null);
              setAttempt((value) => value + 1);
            }}
          >
            <RefreshCw size={14} /> Retry preview
          </button>
        </div>
      ) : actual === "image" ? (
        <img
          key={mediaKey}
          src={src}
          alt={alt}
          onError={() => setFailed(mediaKey)}
          onLoad={() => setLoaded(mediaKey)}
          className={`mx-auto max-h-[420px] w-auto rounded-lg object-contain shadow-xl transition-opacity duration-500 motion-reduce:transition-none ${loaded === mediaKey ? "opacity-100" : "opacity-0"}`}
        />
      ) : actual === "video" ? (
        <video
          key={mediaKey}
          src={src}
          controls
          preload="metadata"
          onError={() => setFailed(mediaKey)}
          className="max-h-[420px] w-full rounded-lg bg-black"
        />
      ) : actual === "audio" ? (
        <div className="flex justify-center">
          <AudioPlayer key={mediaKey} src={src} onError={() => setFailed(mediaKey)} />
        </div>
      ) : actual === "3d" ? (
        <GlbViewer key={mediaKey} src={src} height={320} />
      ) : (
        <p className="p-4 text-center text-sm text-[var(--fg-muted)]">
          This format is available as a download.
        </p>
      )}
      {downloadUrl && (
        <a href={downloadUrl} download className="btn !text-xs">
          <Download size={14} /> Download original
        </a>
      )}
    </div>
  );
}
