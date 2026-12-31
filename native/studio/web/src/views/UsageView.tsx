"use client";

import { useEffect, useState } from "react";
import { Download } from "lucide-react";
import { apiGet, apiUrl } from "@/lib/api";
import type { UsageSummary } from "@/lib/types";

export function UsageView() {
  const [summary, setSummary] = useState<UsageSummary | null>(null);
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [exportErr, setExportErr] = useState<string | null>(null);

  const load = async () => {
    const qs = new URLSearchParams();
    if (from) {
      qs.set("from", from);
    }
    if (to) {
      qs.set("to", to);
    }
    const res = await apiGet<UsageSummary>(`api/usage?${qs.toString()}`);
    setSummary(res);
  };

  useEffect(() => {
    let active = true;
    apiGet<UsageSummary>("api/usage")
      .then((res) => {
        if (active) {
          setSummary(res);
        }
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  const downloadCsv = async () => {
    setExportErr(null);
    const qs = new URLSearchParams();
    if (from) {
      qs.set("from", from);
    }
    if (to) {
      qs.set("to", to);
    }
    try {
      const target = apiUrl(`api/usage/export?${qs.toString()}`);
      const res = await fetch(target, { credentials: "same-origin" });
      if (!res.ok) {
        throw new Error("Could not export CSV for this date range.");
      }
      const blob = await res.blob();
      const objectUrl = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.href = objectUrl;
      link.download = "numera-usage.csv";
      document.body.append(link);
      link.click();
      link.remove();
      window.setTimeout(() => URL.revokeObjectURL(objectUrl), 1000);
    } catch (error) {
      setExportErr(error instanceof Error ? error.message : "CSV export failed.");
    }
  };

  return (
    <div className="space-y-5">
      <div className="studio-card flex flex-wrap items-end justify-between gap-3 p-4">
        <div className="flex flex-wrap items-end gap-3">
          <div>
            <label htmlFor="usage-from" className="mb-1 block text-xs text-[var(--fg-muted)]">
              From (UTC)
            </label>
            <input
              id="usage-from"
              type="date"
              value={from}
              onChange={(ev) => setFrom(ev.target.value)}
              className="studio-input !py-1.5 !text-sm"
            />
          </div>
          <div>
            <label htmlFor="usage-to" className="mb-1 block text-xs text-[var(--fg-muted)]">
              To (UTC)
            </label>
            <input
              id="usage-to"
              type="date"
              value={to}
              onChange={(ev) => setTo(ev.target.value)}
              className="studio-input !py-1.5 !text-sm"
            />
          </div>
          <button type="button" className="btn !py-2 !text-sm" onClick={() => void load()}>
            Apply range
          </button>
        </div>
        <button type="button" className="btn !py-2 !text-sm" onClick={() => void downloadCsv()}>
          <Download size={14} /> Export CSV
        </button>
      </div>
      {exportErr && (
        <p
          role="alert"
          className="rounded-lg bg-[var(--bad-soft)] px-3 py-2 text-xs text-[var(--bad)]"
        >
          {exportErr}
        </p>
      )}

      {summary && (
        <>
          <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
            <div className="studio-card p-4">
              <div className="text-xs text-[var(--fg-muted)]">Total tracked spend</div>
              <div className="mt-1 text-2xl font-semibold tabular-nums">
                ${summary.total_cost_usd.toFixed(4)}
              </div>
            </div>
            <div className="studio-card p-4">
              <div className="text-xs text-[var(--fg-muted)]">Today ({summary.utc_date})</div>
              <div className="mt-1 text-2xl font-semibold tabular-nums">
                ${summary.daily_cost_usd.toFixed(4)}
              </div>
            </div>
            <div className="studio-card p-4">
              <div className="text-xs text-[var(--fg-muted)]">Month ({summary.utc_month})</div>
              <div className="mt-1 text-2xl font-semibold tabular-nums">
                ${summary.monthly_cost_usd.toFixed(4)}
              </div>
            </div>
            <div className="studio-card p-4">
              <div className="text-xs text-[var(--fg-muted)]">Requests / Outputs</div>
              <div className="mt-1 text-2xl font-semibold tabular-nums">
                {summary.request_count} / {summary.output_count}
              </div>
            </div>
          </div>

          <section className="studio-card overflow-hidden">
            <div className="border-b border-[var(--border)] px-4 py-3 text-sm font-semibold">
              Breakdown by provider and model
            </div>
            <div className="overflow-x-auto">
              <table className="w-full text-left text-sm">
                <thead className="border-b border-[var(--border)] bg-[var(--bg-input)] text-[var(--fg-muted)]">
                  <tr>
                    <th className="px-4 py-2.5">Provider</th>
                    <th className="px-4 py-2.5">Model</th>
                    <th className="px-4 py-2.5">Requests</th>
                    <th className="px-4 py-2.5">Outputs</th>
                    <th className="px-4 py-2.5 text-right">Cost (USD)</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border)]">
                  {summary.by_model.length === 0 ? (
                    <tr>
                      <td colSpan={5} className="px-4 py-8 text-center text-[var(--fg-soft)]">
                        No usage recorded for this window.
                      </td>
                    </tr>
                  ) : (
                    summary.by_model.map((row) => (
                      <tr
                        key={`${row.provider}::${row.key}`}
                        className="hover:bg-[var(--bg-hover)]"
                      >
                        <td className="px-4 py-2.5">{row.provider}</td>
                        <td className="mono px-4 py-2.5">{row.key}</td>
                        <td className="px-4 py-2.5 tabular-nums">{row.requests}</td>
                        <td className="px-4 py-2.5 tabular-nums">{row.outputs}</td>
                        <td className="mono px-4 py-2.5 text-right tabular-nums">
                          ${row.cost_usd.toFixed(6)}
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
          </section>
        </>
      )}
    </div>
  );
}
