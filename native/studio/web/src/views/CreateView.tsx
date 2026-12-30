"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import { Box, Film, Image as ImageIcon, Layers, Music, Sparkles } from "lucide-react";
import { CreateControls, MODE_OPTIONS } from "@/components/CreateControls";
import type { CreateTab, RefAttachment, SpeakerRow } from "@/components/CreateControls";
import { CreatePlanModal } from "@/components/CreatePlanModal";
import { GenerationStage } from "@/components/GenerationStage";
import { SearchableCombobox } from "@/components/SearchableCombobox";
import type { ComboOption } from "@/components/SearchableCombobox";
import { apiGet, apiPost, apiUrl, subscribeJobEvents } from "@/lib/api";
import type { BootstrapData, ModelItem, PlanTicket, PreviewEvent } from "@/lib/types";

interface ActiveJob {
  requestId: string;
  modality: string;
  event: PreviewEvent | null;
  stale: boolean;
  outputs?: Array<{ output_id: string; mime_type?: string; mime?: string }>;
}

interface CreateViewProps {
  bootstrap: BootstrapData;
  initialQuery: URLSearchParams;
  onNavigate: (route: string) => void;
}

const TABS: Array<{ id: CreateTab; label: string; icon: React.ComponentType<{ size?: number }> }> =
  [
    { id: "image", label: "Image", icon: ImageIcon },
    { id: "video", label: "Video", icon: Film },
    { id: "audio", label: "Audio", icon: Music },
    { id: "3d", label: "3D", icon: Box },
  ];

function parseTab(raw: string | null): CreateTab {
  if (raw === "video" || raw === "audio" || raw === "3d") {
    return raw;
  }
  return "image";
}

function cancelJobRequest(requestId: string): void {
  apiPost(`api/jobs/${encodeURIComponent(requestId)}/cancel`, {}).catch(() => {
    // Status stream will reflect actual job state.
  });
}

export function CreateView({ bootstrap, initialQuery, onNavigate }: CreateViewProps) {
  const initialTab = parseTab(initialQuery.get("tab"));
  const [tab, setTab] = useState<CreateTab>(initialTab);
  const [mode, setMode] = useState<string>(MODE_OPTIONS[initialTab][0].value);
  const [batchMode, setBatchMode] = useState(false);
  const [connection, setConnection] = useState(
    initialQuery.get("connection") || bootstrap.connections[0]?.name || "",
  );
  const [models, setModels] = useState<Array<ModelItem>>([]);
  const [modelId, setModelId] = useState(initialQuery.get("model") || "");
  const [prompt, setPrompt] = useState("");
  const [batchPrompts, setBatchPrompts] = useState("");
  const [resolution, setResolution] = useState("");
  const [aspectRatio, setAspectRatio] = useState("");
  const [duration, setDuration] = useState("5");
  const [voice, setVoice] = useState("");
  const [audioFormat, setAudioFormat] = useState("mp3");
  const [speed, setSpeed] = useState("1");
  const [speakers, setSpeakers] = useState<Array<SpeakerRow>>([]);
  const [refs, setRefs] = useState<Array<RefAttachment>>([]);
  const [error, setError] = useState<string | null>(null);
  const [planning, setPlanning] = useState(false);
  const [plans, setPlans] = useState<Array<PlanTicket> | null>(null);
  const [planTotalUsd, setPlanTotalUsd] = useState<number | null>(null);
  const [sending, setSending] = useState(false);
  const [modalError, setModalError] = useState<string | null>(null);
  const [activeJobs, setActiveJobs] = useState<Array<ActiveJob>>([]);
  const subscriptions = useRef(new Map<string, () => void>());

  const selectedConn = useMemo(
    () => bootstrap.connections.find((c) => c.name === connection) ?? null,
    [bootstrap.connections, connection],
  );

  useEffect(() => {
    const prov = selectedConn?.provider || "";
    const qs = new URLSearchParams({
      limit: "200",
      available_only: "true",
      mode,
    });
    if (prov) {
      qs.set("provider", prov);
    }
    let cancelled = false;
    apiGet<{ models: Array<ModelItem> }>(`api/models?${qs.toString()}`)
      .then((res) => {
        if (cancelled) {
          return;
        }
        setModels(res.models);
        if (res.models.length > 0 && !res.models.some((m) => m.id === modelId)) {
          setModelId(res.models[0].id);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setModels([]);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [selectedConn?.provider, mode, modelId]);

  const connOptions: Array<ComboOption> = useMemo(
    () =>
      bootstrap.connections.map((c) => ({
        value: c.name,
        label: c.name,
        subtitle: c.provider || c.adapter || "connection",
        providerId: c.provider || c.adapter,
        icon: c.icon,
      })),
    [bootstrap.connections],
  );

  const modelOptions: Array<ComboOption> = useMemo(
    () =>
      models.map((m) => ({
        value: m.id,
        label: m.name || m.id,
        subtitle: m.id,
        badge: m.availability === "api" ? undefined : m.availability,
        providerId: m.provider,
        icon: m.icon,
      })),
    [models],
  );

  const selectedModel = useMemo(
    () => models.find((m) => m.id === modelId) ?? null,
    [models, modelId],
  );

  const buildParameters = () => {
    const params: {
      resolution?: string;
      aspect_ratio?: string;
      duration?: number;
      voice?: string;
      response_format?: string;
      speed?: number;
      speakers?: Array<SpeakerRow>;
    } = {};
    if (tab === "image") {
      if (resolution) {
        params.resolution = resolution;
      }
      if (aspectRatio) {
        params.aspect_ratio = aspectRatio;
      }
    } else if (tab === "video") {
      if (resolution) {
        params.resolution = resolution;
      }
      if (aspectRatio) {
        params.aspect_ratio = aspectRatio;
      }
      const d = Number(duration);
      if (Number.isFinite(d) && d > 0) {
        params.duration = d;
      }
    } else if (tab === "audio") {
      if (voice.trim()) {
        params.voice = voice.trim();
      }
      if (audioFormat) {
        params.response_format = audioFormat;
      }
      const sp = Number(speed);
      if (Number.isFinite(sp) && sp >= 0.5 && sp <= 2.0) {
        params.speed = sp;
      }
      const activeSpeakers = speakers.filter((s) => s.speaker.trim() && s.voice.trim());
      if (activeSpeakers.length > 0) {
        params.speakers = activeSpeakers;
      }
    }
    return params;
  };

  const buildReferencesPayload = () =>
    refs.map((r) => ({
      kind: r.kind,
      role: r.role,
      mime: r.mime,
      name: r.name,
      data_url: r.dataUrl,
    }));

  const handlePlan = async (ev: React.FormEvent) => {
    ev.preventDefault();
    setError(null);
    if (!connection) {
      setError("Connect a provider before generating.");
      return;
    }
    if (!modelId) {
      setError("Select a model for this modality.");
      return;
    }
    const parameters = buildParameters();
    const references = buildReferencesPayload();
    setPlanning(true);
    try {
      if (batchMode) {
        const lines = batchPrompts
          .split(/\r?\n/)
          .map((s) => s.trim())
          .filter(Boolean)
          .slice(0, 20);
        if (lines.length === 0) {
          setError("Enter at least one prompt line for batch generation.");
          return;
        }
        const items = lines.map((p) => ({
          connection,
          provider: selectedConn?.provider || selectedModel?.provider || "",
          model: modelId,
          mode,
          prompt: p,
          parameters,
          references: references.length > 0 ? references : undefined,
        }));
        const res = await apiPost<{ items: Array<PlanTicket>; estimated_total_usd: number | null }>(
          "api/create/batch/plan",
          { items },
        );
        setPlans(res.items);
        setPlanTotalUsd(res.estimated_total_usd);
      } else {
        if (!prompt.trim() && selectedModel?.prompt_rule !== "forbidden") {
          setError("Enter a prompt before continuing.");
          return;
        }
        const res = await apiPost<PlanTicket>("api/create/plan", {
          connection,
          provider: selectedConn?.provider || selectedModel?.provider || "",
          model: modelId,
          mode,
          prompt: prompt.trim() || undefined,
          parameters,
          references: references.length > 0 ? references : undefined,
        });
        setPlans([res]);
        setPlanTotalUsd(res.cost_estimate.estimated_usd);
      }
      setModalError(null);
    } catch (error_) {
      setError(error_ instanceof Error ? error_.message : "Could not prepare request.");
    } finally {
      setPlanning(false);
    }
  };

  useEffect(() => {
    const streams = subscriptions.current;
    return () => {
      for (const stop of streams.values()) {
        stop();
      }
      streams.clear();
    };
  }, []);

  useEffect(() => {
    const streams = subscriptions.current;
    const ids = new Set(activeJobs.map((job) => job.requestId));
    for (const [id, stop] of streams) {
      if (!ids.has(id)) {
        stop();
        streams.delete(id);
      }
    }
    for (const { requestId } of activeJobs) {
      if (streams.has(requestId)) {
        continue;
      }
      const stop = subscribeJobEvents(
        requestId,
        (ev) => {
          setActiveJobs((prev) =>
            prev.map((j) => (j.requestId === requestId ? { ...j, event: ev } : j)),
          );
          if (ev.phase === "completed" || ev.phase === "partial") {
            void apiGet<{ job: { outputs?: ActiveJob["outputs"] } }>(
              `api/jobs/${encodeURIComponent(requestId)}`,
            )
              .then((detail) => {
                const outputs = (detail.job.outputs ?? []).filter((item) => item.output_id);
                if (streams.has(requestId)) {
                  setActiveJobs((prev) =>
                    prev.map((j) => (j.requestId === requestId ? { ...j, outputs } : j)),
                  );
                }
              })
              .catch(() => {
                if (streams.has(requestId)) {
                  setActiveJobs((prev) =>
                    prev.map((j) => (j.requestId === requestId ? { ...j, stale: true } : j)),
                  );
                }
              });
          }
        },
        (stale) => {
          setActiveJobs((prev) =>
            prev.map((j) => (j.requestId === requestId ? { ...j, stale } : j)),
          );
        },
      );
      streams.set(requestId, stop);
    }
  }, [activeJobs]);

  const handleConfirmSend = async () => {
    if (!plans || plans.length === 0) {
      return;
    }
    setSending(true);
    setModalError(null);
    try {
      if (plans.length > 1) {
        const res = await apiPost<{
          jobs: Array<{ request_id: string; modality: string }>;
        }>("api/create/batch/submit", {
          ticket_ids: plans.map((p) => p.ticket_id),
        });
        const created: Array<ActiveJob> = res.jobs.map((j) => ({
          requestId: j.request_id,
          modality: j.modality,
          event: null,
          stale: false,
        }));
        setActiveJobs((prev) => [...created, ...prev].slice(0, 20));
      } else {
        const res = await apiPost<{ request_id: string; modality: string }>("api/create/submit", {
          ticket_id: plans[0].ticket_id,
        });
        setActiveJobs((prev) =>
          [
            {
              requestId: res.request_id,
              modality: res.modality,
              event: null,
              stale: false,
            },
            ...prev,
          ].slice(0, 20),
        );
      }
      setPlans(null);
    } catch (error_) {
      setModalError(error_ instanceof Error ? error_.message : "Could not send request.");
    } finally {
      setSending(false);
    }
  };

  return (
    <div className="grid gap-6 xl:grid-cols-[minmax(0,1fr)_minmax(0,440px)]">
      <form
        onSubmit={(ev) => {
          void handlePlan(ev);
        }}
        noValidate
        className="studio-card space-y-5 p-5"
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div
            className="inline-flex rounded-xl border border-[var(--border)] bg-[var(--bg-input)] p-1"
            role="tablist"
            aria-label="Output modality"
          >
            {TABS.map((t) => {
              const Icon = t.icon;
              const active = tab === t.id;
              return (
                <button
                  key={t.id}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => {
                    setTab(t.id);
                    setMode(MODE_OPTIONS[t.id][0].value);
                    setModelId("");
                  }}
                  className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition ${
                    active
                      ? "bg-[var(--accent)] text-[#06131f]"
                      : "text-[var(--fg-muted)] hover:text-[var(--fg)]"
                  }`}
                >
                  <Icon size={14} />
                  {t.label}
                </button>
              );
            })}
          </div>

          <button
            type="button"
            onClick={() => setBatchMode((b) => !b)}
            className={`btn !px-3 !py-1.5 !text-xs ${batchMode ? "btn-primary" : ""}`}
          >
            <Layers size={14} />
            {batchMode ? "Batch mode on" : "Batch mode"}
          </button>
        </div>

        {bootstrap.connections.length === 0 ? (
          <div className="rounded-xl border border-dashed border-[var(--border-strong)] p-5 text-center">
            <p className="text-sm text-[var(--fg-muted)]">
              No provider connections configured yet.
            </p>
            <button
              type="button"
              className="btn btn-primary mt-3"
              onClick={() => onNavigate("providers")}
            >
              Connect a provider
            </button>
          </div>
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            <SearchableCombobox
              label="Provider connection"
              value={connection}
              options={connOptions}
              placeholder="Select connection"
              searchPlaceholder="Search connections…"
              onChange={(val) => {
                setConnection(val);
                setModelId("");
              }}
            />
            <SearchableCombobox
              label="Model"
              value={modelId}
              options={modelOptions}
              placeholder="Select model"
              searchPlaceholder="Search models…"
              onChange={setModelId}
            />
          </div>
        )}

        <div>
          <label className="mb-1.5 block text-xs font-medium text-[var(--fg-muted)]">
            {batchMode
              ? "Prompts (one per line, up to 20)"
              : tab === "audio"
                ? "Spoken script or music direction"
                : "Prompt"}
          </label>
          {batchMode ? (
            <textarea
              rows={5}
              value={batchPrompts}
              onChange={(ev) => setBatchPrompts(ev.target.value)}
              placeholder={"A quiet harbor at sunrise\nA red lantern in rain"}
              className="studio-input min-h-[120px] resize-y"
            />
          ) : (
            <textarea
              rows={4}
              value={prompt}
              onChange={(ev) => setPrompt(ev.target.value)}
              placeholder={
                tab === "audio"
                  ? "Write the text to speak or describe the music."
                  : "Describe what you want to create."
              }
              className="studio-input min-h-[104px] resize-y"
            />
          )}
        </div>

        <CreateControls
          tab={tab}
          mode={mode}
          onModeChange={(nextMode) => {
            setMode(nextMode);
            setModelId("");
          }}
          refs={refs}
          onAddRef={(r) => setRefs((prev) => [...prev, r])}
          onRemoveRef={(id) => setRefs((prev) => prev.filter((item) => item.id !== id))}
          onError={setError}
          resolution={resolution}
          onResolutionChange={setResolution}
          aspectRatio={aspectRatio}
          onAspectRatioChange={setAspectRatio}
          duration={duration}
          onDurationChange={setDuration}
          voice={voice}
          onVoiceChange={setVoice}
          audioFormat={audioFormat}
          onAudioFormatChange={setAudioFormat}
          speed={speed}
          onSpeedChange={setSpeed}
          speakers={speakers}
          onSpeakersChange={setSpeakers}
        />

        {error && (
          <p
            className="rounded-lg bg-[var(--bad-soft)] px-3 py-2 text-xs text-[var(--bad)]"
            role="alert"
          >
            {error}
          </p>
        )}

        <div className="flex items-center justify-end gap-2.5 pt-1">
          <button type="submit" className="btn btn-primary" disabled={planning}>
            <Sparkles size={15} />
            {planning ? "Preparing…" : batchMode ? "Review batch" : "Generate"}
          </button>
        </div>
      </form>

      <aside className="space-y-4">
        <h2 className="text-sm font-semibold text-[var(--fg-muted)]">
          Live generation stage {activeJobs.length > 0 ? `(${activeJobs.length})` : ""}
        </h2>
        {activeJobs.length === 0 ? (
          <div className="studio-card flex min-h-[240px] flex-col items-center justify-center gap-2 p-6 text-center text-xs text-[var(--fg-soft)]">
            <Sparkles size={24} className="text-[var(--accent)] opacity-70" />
            <p>Submit a request to watch live provider previews and final outputs here.</p>
          </div>
        ) : (
          activeJobs.map((job) => (
            <div key={job.requestId} className="space-y-3">
              {(job.outputs ?? []).length > 0 ? (
                (job.outputs ?? []).map((output) => (
                  <GenerationStage
                    key={output.output_id}
                    modality={job.modality}
                    event={job.event}
                    stale={job.stale}
                    finalMediaUrl={apiUrl(`original?id=${encodeURIComponent(output.output_id)}`)}
                    finalMime={output.mime_type ?? output.mime}
                  />
                ))
              ) : (
                <GenerationStage
                  modality={job.modality}
                  event={job.event}
                  stale={job.stale}
                  onCancel={() => cancelJobRequest(job.requestId)}
                />
              )}
            </div>
          ))
        )}
      </aside>

      {plans && (
        <CreatePlanModal
          plans={plans}
          estimatedTotalUsd={planTotalUsd}
          icon={selectedConn?.icon}
          sending={sending}
          error={modalError}
          onSend={() => void handleConfirmSend()}
          onCancel={() => setPlans(null)}
        />
      )}
    </div>
  );
}
