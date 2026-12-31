"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import { Box, Film, Image as ImageIcon, Layers, Music, Sparkles } from "lucide-react";
import {
  CreateControls,
  MODE_OPTIONS,
  readParameters,
  readReferences,
} from "@/components/CreateControls";
import type { CreateTab } from "@/components/CreateControls";
import { CreatePlanModal } from "@/components/CreatePlanModal";
import { JobPreview } from "@/components/JobPreview";
import { SearchableCombobox } from "@/components/SearchableCombobox";
import type { ComboOption } from "@/components/SearchableCombobox";
import { apiGet, apiPost } from "@/lib/api";
import { modalityFromMode, TERMINAL_PHASES } from "@/lib/preview-contract";
import type { BootstrapData, JobItem, ModelItem, PlanTicket } from "@/lib/types";

interface ActiveJob {
  requestId: string;
  modality: string;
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

export function CreateView({ bootstrap, initialQuery, onNavigate }: CreateViewProps) {
  const initialMode = initialQuery.get("mode");
  const initialTab = parseTab(initialQuery.get("tab") ?? initialMode?.split("-to-")[1] ?? null);
  const enabled = useMemo(
    () => bootstrap.connections.filter((c) => c.enabled !== false),
    [bootstrap.connections],
  );
  const [tab, setTab] = useState<CreateTab>(initialTab);
  const [mode, setMode] = useState<string>(
    () =>
      MODE_OPTIONS[initialTab].find((o) => o.value === initialMode)?.value ??
      MODE_OPTIONS[initialTab][0].value,
  );
  const [batchMode, setBatchMode] = useState(false);
  const enabled = useMemo(
    () => bootstrap.connections.filter((c) => c.enabled !== false),
    [bootstrap.connections],
  );
  const [connection, setConnection] = useState(
    initialQuery.get("connection") || enabled[0]?.name || "",
  );
  const [catalog, setCatalog] = useState<{ connection: string; models: Array<ModelItem> } | null>(
    null,
  );
  const [preferred, setModelId] = useState(initialQuery.get("model") || "");
  const [prompt, setPrompt] = useState("");
  const [batchPrompts, setBatchPrompts] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [planning, setPlanning] = useState(false);
  const [plans, setPlans] = useState<Array<PlanTicket> | null>(null);
  const [planTotalUsd, setPlanTotalUsd] = useState<number | null>(null);
  const [sending, setSending] = useState(false);
  const [modalError, setModalError] = useState<string | null>(null);
  const [activeJobs, setActiveJobs] = useState<Array<ActiveJob>>([]);
  const submissionLock = useRef(false);
  const planningLock = useRef(false);

  const selectedConn = useMemo(
    () => enabled.find((c) => c.name === connection) ?? null,
    [enabled, connection],
  );

  useEffect(() => {
    if (!connection) {
      return;
    }
    const qs = new URLSearchParams({ connection });
    let cancelled = false;
    apiGet<{ models: Array<ModelItem> }>(`api/models?${qs.toString()}`)
      .then((res) => {
        if (cancelled) {
          return;
        }
        setCatalog({ connection, models: res.models });
      })
      .catch(() => {
        if (!cancelled) {
          setCatalog(null);
          setError("Could not load models for this connection.");
        }
      });
    return () => {
      cancelled = true;
    };
  }, [connection]);
  const models = useMemo(
    () =>
      catalog?.connection === connection
        ? catalog.models.filter((m) => m.modes.includes(mode))
        : [],
    [catalog, connection, mode],
  );
  const modelId = preferred || models[0]?.id || "";

  const connOptions: Array<ComboOption> = useMemo(
    () =>
      enabled.map((c) => ({
        value: c.name,
        label: c.name,
        subtitle: c.provider || c.adapter || "connection",
        providerId: c.provider || c.adapter,
        icon: c.icon,
      })),
    [enabled],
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

  const forbidden = selectedModel?.prompt_rule === "forbidden";
  const batch = batchMode && !forbidden;
  const handlePlan = async (ev: React.FormEvent<HTMLFormElement>) => {
    ev.preventDefault();
    if (planningLock.current) {
      return;
    }
    setError(null);
    if (planning || plans) {
      return;
    }
    if (!connection || !selectedConn?.provider) {
      setError("Connect a provider before generating.");
      return;
    }
    if (!selectedModel) {
      setError("Select a model for this modality.");
      return;
    }
    const form = new FormData(ev.currentTarget);
    planningLock.current = true;
    setPlanning(true);
    try {
      const parameters = readParameters(form, selectedModel);
      const lines = batch
        ? batchPrompts
            .split(Array.isArray(parameters.speakers) ? /\r?\n[ \t]*\r?\n/ : /\r?\n/)
            .map((s) => s.trim())
            .filter(Boolean)
        : [prompt];
      if (lines.length < 1 || lines.length > 20) {
        throw new Error(
          batch
            ? "Batch mode accepts between 1 and 20 prompt items. Split the batch to continue."
            : "Enter a prompt before generating.",
        );
      }
      const references = await readReferences(form, lines.length);
      if (batch) {
        const items = lines.map((p) => ({
          connection,
          provider: selectedModel.provider,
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
        if (!prompt.trim() && selectedModel.prompt_rule === "required") {
          setError("Enter a prompt before continuing.");
          return;
        }
        const res = await apiPost<PlanTicket>("api/create/plan", {
          connection,
          provider: selectedModel.provider,
          model: modelId,
          mode,
          prompt: forbidden ? undefined : prompt.trim() || undefined,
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
      planningLock.current = false;
      setPlanning(false);
    }
  };

  useEffect(() => {
    const controller = new AbortController();
    apiGet<{ jobs: Array<JobItem> }>("api/jobs?limit=40", controller.signal)
      .then((data) => {
        if (controller.signal.aborted) {
          return;
        }
        const recovered = data.jobs
          .filter((job) => !TERMINAL_PHASES.has(job.status))
          .map((job) => ({ requestId: job.request_id, modality: modalityFromMode(job.mode) }));
        setActiveJobs((previous) => {
          const known = new Set(previous.map((job) => job.requestId));
          return [...previous, ...recovered.filter((job) => !known.has(job.requestId))].slice(
            0,
            20,
          );
        });
      })
      .catch(() => {
        if (!controller.signal.aborted) {
          setError("Could not restore active jobs. Open Jobs to reload the local receipts.");
        }
      });
    return () => controller.abort();
  }, []);

  const addJobs = (jobs: Array<{ request_id: string; modality: string }>) => {
    setActiveJobs((previous) => {
      const created = jobs.map((job) => ({ requestId: job.request_id, modality: job.modality }));
      const ids = new Set(created.map((job) => job.requestId));
      return [...created, ...previous.filter((job) => !ids.has(job.requestId))].slice(0, 20);
    });
  };

  const handleConfirmSend = async () => {
    if (!plans?.length || submissionLock.current) {
      return;
    }
    submissionLock.current = true;
    setSending(true);
    setModalError(null);
    const approved = plans;
    try {
      if (approved.length > 1) {
        const response = await apiPost<{
          jobs: Array<{ request_id: string; modality: string }>;
          errors?: Array<{ message?: string }>;
          partial_admission?: boolean;
        }>("api/create/batch/submit", { ticket_ids: approved.map((plan) => plan.ticket_id) });
        addJobs(response.jobs);
        if (response.partial_admission || response.errors?.length) {
          setError(
            `${response.jobs.length} batch requests were accepted. Other requests were not confirmed. Check the local receipts before creating another batch.`,
          );
        }
      } else {
        const response = await apiPost<{ request_id: string; modality: string }>(
          "api/create/submit",
          {
            ticket_id: approved[0].ticket_id,
          },
        );
        addJobs([response]);
      }
    } catch {
      // A lost acknowledgement is ambiguous: never replay a paid submission.
      addJobs(approved.map((plan) => ({ request_id: plan.request_id, modality: plan.modality })));
      setError(
        "Submission could not be confirmed. The approved request IDs are shown below for read-only recovery. Check Jobs or the provider before submitting again; this request has not been retried.",
      );
    } finally {
      setPlans(null);
      submissionLock.current = false;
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
        className="studio-card min-w-0 space-y-5 p-3 sm:p-5"
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div
            className="inline-flex flex-wrap rounded-xl border border-[var(--border)] bg-[var(--bg-input)] p-1"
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
                    if (tab === t.id) {
                      return;
                    }
                    setTab(t.id);
                    setMode(MODE_OPTIONS[t.id][0].value);
                    resetModels();
                  }}
                  className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition ${
                    active
                      ? "bg-[var(--accent)] text-[var(--accent-fg)]"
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
            disabled={forbidden}
            onClick={() => setBatchMode((b) => !b)}
            className={`btn !px-3 !py-1.5 !text-xs ${batch ? "btn-primary" : ""}`}
          >
            <Layers size={14} />
            {batch ? "Batch mode on" : "Batch mode"}
          </button>
        </div>

        {enabled.length === 0 ? (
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
                if (connection !== val) {
                  setConnection(val);
                  resetModels();
                }
              }}
            />
            <SearchableCombobox
              label="Model"
              value={modelId}
              options={modelOptions}
              placeholder={modelOptions.length ? "Select model" : "No model for this mode"}
              searchPlaceholder="Search models…"
              onChange={(id) => {
                if (id !== modelId) {
                  setModelId(id);
                  setNegative("");
                }
              }}
            />
          </div>
        )}

        <label className="block text-sm font-medium text-[var(--fg-muted)]" htmlFor="create-mode">
          Mode
          <select
            id="create-mode"
            className="studio-select mt-1.5 w-full"
            value={mode}
            onChange={(ev) => {
              setMode(ev.target.value);
              setModelId("");
              setError(null);
            }}
          >
            {MODE_OPTIONS[tab].map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </select>
        </label>
        {!forbidden && (
          <div>
            <label
              htmlFor="create-prompt"
              className="mb-1.5 block text-sm font-medium text-[var(--fg-muted)]"
            >
              {batch
                ? "Up to 20 prompts · one per line or a blank line between dialogues"
                : tab === "audio"
                  ? "Spoken script or music direction"
                  : "Prompt"}
            </label>
            {batch ? (
              <textarea
                id="create-prompt"
                dir="auto"
                rows={5}
                value={batchPrompts}
                onChange={(ev) => setBatchPrompts(ev.target.value)}
                placeholder={"A quiet harbor at sunrise\nA red lantern in rain"}
                className="studio-input min-h-[120px] resize-y"
              />
            ) : (
              <textarea
                id="create-prompt"
                dir="auto"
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
        )}
        {selectedModel ? (
          <CreateControls
            key={JSON.stringify([connection, modelId, mode])}
            mode={mode}
            model={selectedModel}
          />
        ) : (
          catalog?.connection === connection && (
            <p className="text-sm text-[var(--warn)]" role="status">
              Select a configured model, another mode, or another connection.
            </p>
          )
        )}

        {error && (
          <p
            className="rounded-lg bg-[var(--bad-soft)] px-3 py-2 text-xs text-[var(--bad)]"
            role="alert"
          >
            {error}
          </p>
        )}

        <div className="flex items-center justify-end gap-2.5 pt-1">
          <button
            type="submit"
            className="btn btn-primary"
            disabled={planning || !selectedModel || !selectedConn?.provider}
          >
            <Sparkles size={15} />
            {planning ? "Preparing…" : batch ? "Review batch" : "Generate"}
          </button>
        </div>
      </form>

      <aside className="min-w-0 space-y-4">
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
            <JobPreview key={job.requestId} requestId={job.requestId} modality={job.modality} />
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
          onCancel={() => {
            if (sending) {
              return;
            }
            void apiPost("api/create/discard", { ticket_ids: plans.map((p) => p.ticket_id) }).catch(
              () => setError("Could not discard this plan. It will expire automatically."),
            );
            setPlans(null);
          }}
        />
      )}
    </div>
  );
}
