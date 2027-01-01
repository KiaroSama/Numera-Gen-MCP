"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { RefreshCw } from "lucide-react";
import { JobPreview } from "@/components/JobPreview";
import { modalityFromMode } from "@/lib/preview-contract";
import { ProviderIcon } from "@/components/ProviderIcon";
import { apiGet, apiPost } from "@/lib/api";
import type { JobItem, JsonObject } from "@/lib/types";

export function JobsView() {
  const [jobs, setJobs] = useState<Array<JobItem>>([]);
  const [statusFilter, setStatusFilter] = useState("all");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<JsonObject | null>(null);

  const listVersion = useRef(0);
  const load = useCallback(() => {
    const version = ++listVersion.current;
    const qs = statusFilter === "all" ? "" : `?status=${encodeURIComponent(statusFilter)}`;
    return apiGet<{ jobs: Array<JobItem> }>(`api/jobs${qs}`)
      .then((res) => {
        if (version === listVersion.current) {
          setJobs(res.jobs);
          setError(null);
        }
      })
      .catch(() => {
        if (version === listVersion.current) {
          setError("Could not load local jobs. Try refreshing the list.");
        }
      });
  }, [statusFilter]);

  useEffect(() => {
    void load();
    return () => {
      listVersion.current += 1;
    };
  }, [load]);

  const inspect = async (id: string, refresh = false) => {
    const path = refresh
      ? `api/jobs/${encodeURIComponent(id)}/refresh`
      : `api/jobs/${encodeURIComponent(id)}`;
    try {
      const data = refresh ? await apiPost<JsonObject>(path, {}) : await apiGet<JsonObject>(path);
      setSelected(data);
      setSelectedId(id);
      setError(null);
    } catch {
      setError("Could not inspect this job. Generation has not been retried.");
    }
  };

  return (
    <div className="space-y-4">
      {error && (
        <p role="alert" className="text-sm text-[var(--bad)]">
          {error}
        </p>
      )}
      <div className="studio-card flex flex-wrap items-center justify-between gap-3 p-4">
        <div className="flex flex-wrap gap-1.5">
          {["all", "running", "completed", "partial", "failed", "cancelled", "outcome_unknown"].map(
            (st) => (
              <button
                key={st}
                type="button"
                onClick={() => {
                  if (st !== statusFilter) {
                    listVersion.current += 1;
                    setStatusFilter(st);
                  }
                }}
                className={`btn !px-3 !py-1.5 !text-xs ${statusFilter === st ? "btn-primary" : ""}`}
              >
                {st.replace("_", " ")}
              </button>
            ),
          )}
        </div>
        <button type="button" className="btn !py-1.5 !text-xs" onClick={() => void load()}>
          <RefreshCw size={13} /> Refresh
        </button>
      </div>

      <div className="studio-card overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-[var(--border)] bg-[var(--bg-input)] text-[var(--fg-muted)]">
              <tr>
                <th className="px-4 py-2.5">Model / Request</th>
                <th className="px-4 py-2.5">Connection</th>
                <th className="px-4 py-2.5">Status</th>
                <th className="px-4 py-2.5">Outputs</th>
                <th className="px-4 py-2.5 text-right">Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border)]">
              {jobs.length === 0 ? (
                <tr>
                  <td colSpan={5} className="px-4 py-8 text-center text-[var(--fg-soft)]">
                    No jobs match this status filter.
                  </td>
                </tr>
              ) : (
                jobs.map((j) => (
                  <tr key={j.request_id} className="hover:bg-[var(--bg-hover)]">
                    <td className="px-4 py-2.5">
                      <div className="flex items-center gap-2">
                        <ProviderIcon icon={j.icon} providerId={j.provider} size={18} />
                        <div>
                          <div className="font-medium">{j.model || "—"}</div>
                          <div className="mono text-[11px] text-[var(--fg-soft)]">
                            {j.request_id}
                          </div>
                        </div>
                      </div>
                    </td>
                    <td className="px-4 py-2.5 text-[var(--fg-muted)]">{j.connection || "—"}</td>
                    <td className="px-4 py-2.5">
                      <span className="rounded-full bg-[var(--bg-hover)] px-2 py-0.5 text-[11px]">
                        {j.status}
                      </span>
                    </td>
                    <td className="px-4 py-2.5">{j.output_count ?? 0}</td>
                    <td className="px-4 py-2.5 text-right">
                      <div className="inline-flex gap-1.5">
                        <button
                          type="button"
                          className="btn !px-2 !py-1 !text-[11px]"
                          onClick={() => void inspect(j.request_id, false)}
                        >
                          Receipt
                        </button>
                        <button
                          type="button"
                          className="btn !px-2 !py-1 !text-[11px]"
                          onClick={() => void inspect(j.request_id, true)}
                        >
                          Check
                        </button>
                      </div>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      {selectedId && (
        <JobPreview
          key={selectedId}
          requestId={selectedId}
          modality={modalityFromMode(jobs.find((job) => job.request_id === selectedId)?.mode)}
        />
      )}
      {selected && (
        <section className="studio-card p-4">
          <div className="mb-2 flex items-center justify-between">
            <h3 className="text-sm font-semibold">Job receipt</h3>
            <button
              type="button"
              className="btn !px-2.5 !py-1 !text-xs"
              onClick={() => {
                setSelected(null);
                setSelectedId(null);
              }}
            >
              Close
            </button>
          </div>
          <pre className="mono max-h-96 overflow-auto rounded-lg bg-[var(--bg-input)] p-3 text-[11px]">
            {JSON.stringify(selected, null, 2)}
          </pre>
        </section>
      )}
    </div>
  );
}
