"use client";

import { ArrowRight, Box, Film, Image as ImageIcon, Music, Sparkles } from "lucide-react";
import { apiUrl } from "@/lib/api";
import type { BootstrapData } from "@/lib/types";

interface OverviewViewProps {
  data: BootstrapData;
  onNavigate: (route: string) => void;
}

export function OverviewView({ data, onNavigate }: OverviewViewProps) {
  const stats = [
    { label: "Providers", value: String(data.provider_count), hint: "Packaged profiles" },
    { label: "Model routes", value: data.route_count.toLocaleString(), hint: "Catalog entries" },
    { label: "Connections", value: String(data.connections.length), hint: "Configured locally" },
    {
      label: "Monthly spend",
      value: `$${data.usage_summary.monthly_cost_usd.toFixed(2)}`,
      hint: data.usage_summary.utc_month,
    },
  ];

  const launches = [
    {
      label: "Create image",
      tab: "image",
      icon: ImageIcon,
      desc: "Generate or edit PNG, WebP, JPEG, GIF",
    },
    { label: "Create video", tab: "video", icon: Film, desc: "Text or image to MP4 clips" },
    {
      label: "Create audio",
      tab: "audio",
      icon: Music,
      desc: "Speech, music, SFX, and multi-speaker TTS",
    },
    { label: "Create 3D", tab: "3d", icon: Box, desc: "Text or image to GLB with local viewer" },
  ];

  return (
    <div className="space-y-6">
      <section className="studio-card flex flex-wrap items-center justify-between gap-4 p-6">
        <div className="space-y-1.5">
          <h2 className="text-xl font-semibold tracking-tight">Local AI media studio</h2>
          <p className="max-w-2xl text-sm text-[var(--fg-muted)]">
            Route image, video, audio, and 3D requests across {data.provider_count} providers with
            live previews, explicit destinations, and single-send durability.
          </p>
        </div>
        <button type="button" className="btn btn-primary" onClick={() => onNavigate("create")}>
          <Sparkles size={15} />
          Open Create
        </button>
      </section>

      <section className="grid grid-cols-2 gap-4 lg:grid-cols-4">
        {stats.map((s) => (
          <div key={s.label} className="studio-card p-4">
            <div className="text-xs font-medium text-[var(--fg-muted)]">{s.label}</div>
            <div className="mt-1 text-2xl font-semibold tracking-tight">{s.value}</div>
            <div className="mt-0.5 text-xs text-[var(--fg-soft)]">{s.hint}</div>
          </div>
        ))}
      </section>

      <section className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        {launches.map((item) => {
          const Icon = item.icon;
          return (
            <button
              key={item.tab}
              type="button"
              onClick={() => onNavigate(`create?tab=${item.tab}`)}
              className="studio-card group flex flex-col items-start gap-2.5 p-4 text-left transition hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]"
            >
              <span className="flex h-9 w-9 items-center justify-center rounded-lg bg-[var(--accent-soft)] text-[var(--accent)]">
                <Icon size={18} />
              </span>
              <strong className="text-sm font-semibold">{item.label}</strong>
              <span className="text-xs text-[var(--fg-muted)]">{item.desc}</span>
            </button>
          );
        })}
      </section>

      <section className="grid gap-4 lg:grid-cols-2">
        <div className="studio-card p-4">
          <div className="mb-3 flex items-center justify-between">
            <h3 className="text-sm font-semibold">Recent jobs</h3>
            <button
              type="button"
              className="text-xs font-medium text-[var(--accent)] hover:underline"
              onClick={() => onNavigate("jobs")}
            >
              View all <ArrowRight size={12} className="inline" />
            </button>
          </div>
          {data.recent_jobs.length === 0 ? (
            <p className="py-6 text-center text-xs text-[var(--fg-soft)]">
              No jobs recorded yet. Launch a request from Create.
            </p>
          ) : (
            <div className="divide-y divide-[var(--border)]">
              {data.recent_jobs.slice(0, 6).map((j) => (
                <div
                  key={j.request_id}
                  className="flex items-center justify-between gap-3 py-2 text-xs"
                >
                  <div className="min-w-0">
                    <div className="truncate font-medium">{j.model || j.request_id}</div>
                    <div className="truncate text-[var(--fg-soft)]">
                      {j.connection || j.provider || "local"}
                    </div>
                  </div>
                  <span className="shrink-0 rounded-full bg-[var(--bg-hover)] px-2 py-0.5 text-[11px]">
                    {j.status}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="studio-card p-4">
          <div className="mb-3 flex items-center justify-between">
            <h3 className="text-sm font-semibold">Recent outputs</h3>
            <button
              type="button"
              className="text-xs font-medium text-[var(--accent)] hover:underline"
              onClick={() => onNavigate("library")}
            >
              Open Library <ArrowRight size={12} className="inline" />
            </button>
          </div>
          {data.recent_outputs.length === 0 ? (
            <p className="py-6 text-center text-xs text-[var(--fg-soft)]">
              Saved outputs will appear here once generated.
            </p>
          ) : (
            <div className="grid grid-cols-3 gap-2">
              {data.recent_outputs.slice(0, 6).map((o) => (
                <button
                  key={o.output_id}
                  type="button"
                  onClick={() => onNavigate("library")}
                  className="aspect-square overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--bg-input)]"
                >
                  {o.kind === "image" ? (
                    <img
                      src={apiUrl(`thumbnail?id=${encodeURIComponent(o.output_id)}`)}
                      alt={o.model || "Output"}
                      className="h-full w-full object-cover"
                    />
                  ) : (
                    <div className="flex h-full items-center justify-center text-xs uppercase text-[var(--fg-soft)]">
                      {o.kind}
                    </div>
                  )}
                </button>
              ))}
            </div>
          )}
        </div>
      </section>
    </div>
  );
}
