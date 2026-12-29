"use client";

import { useEffect, useState } from "react";
import { Play } from "lucide-react";
import { ProviderIcon } from "@/components/ProviderIcon";
import { apiGet, apiPost } from "@/lib/api";
import type { ConnectionItem, ModelItem } from "@/lib/types";

interface ModelsViewProps {
  connections: Array<ConnectionItem>;
  onNavigate: (route: string) => void;
}

export function ModelsView({ connections, onNavigate }: ModelsViewProps) {
  const [models, setModels] = useState<Array<ModelItem>>([]);
  const [total, setTotal] = useState(0);
  const [query, setQuery] = useState("");
  const [mode, setMode] = useState("");
  const [sort, setSort] = useState("provider_asc");
  const [availOnly, setAvailOnly] = useState(false);
  const [testMsg, setTestMsg] = useState<string | null>(null);

  useEffect(() => {
    const qs = new URLSearchParams({ limit: "100", sort });
    if (query.trim()) {
      qs.set("query", query.trim());
    }
    if (mode) {
      qs.set("mode", mode);
    }
    if (availOnly) {
      qs.set("available_only", "true");
    }
    apiGet<{ models: Array<ModelItem>; total: number }>(`api/models?${qs.toString()}`)
      .then((res) => {
        setModels(res.models);
        setTotal(res.total);
      })
      .catch(() => setModels([]));
  }, [query, mode, sort, availOnly]);

  const handleTest = async (m: ModelItem) => {
    const conn = connections.find((c) => c.provider === m.provider) ?? connections[0];
    if (!conn) {
      setTestMsg(`Connect a ${m.provider} account first to test ${m.id}.`);
      return;
    }
    setTestMsg(`Checking route ${conn.name} / ${m.id}…`);
    try {
      const res = await apiPost<{ status?: string; detail?: string }>("api/models/test", {
        connection: conn.name,
        model: m.id,
      });
      setTestMsg(`${m.id}: ${res.status ?? "checked"} ${res.detail ? `— ${res.detail}` : ""}`);
    } catch (error) {
      setTestMsg(error instanceof Error ? error.message : "Route check failed.");
    }
  };

  return (
    <div className="space-y-4">
      <div className="studio-card flex flex-wrap items-center gap-3 p-4">
        <input
          type="search"
          value={query}
          onChange={(ev) => setQuery(ev.target.value)}
          placeholder="Search model ID or name…"
          className="studio-input !max-w-xs !py-1.5 !text-sm"
        />
        <select
          value={mode}
          onChange={(ev) => setMode(ev.target.value)}
          className="studio-select !py-1.5 !text-xs"
        >
          <option value="">All modes</option>
          <option value="text-to-image">text-to-image</option>
          <option value="image-to-image">image-to-image</option>
          <option value="text-to-video">text-to-video</option>
          <option value="image-to-video">image-to-video</option>
          <option value="text-to-audio">text-to-audio</option>
          <option value="audio-to-audio">audio-to-audio</option>
          <option value="text-to-3d">text-to-3d</option>
          <option value="image-to-3d">image-to-3d</option>
        </select>
        <select
          value={sort}
          onChange={(ev) => setSort(ev.target.value)}
          className="studio-select !py-1.5 !text-xs"
        >
          <option value="provider_asc">Sort: Provider A–Z</option>
          <option value="name_asc">Sort: Name A–Z</option>
          <option value="name_desc">Sort: Name Z–A</option>
          <option value="price_asc">Sort: Price low–high</option>
          <option value="price_desc">Sort: Price high–low</option>
          <option value="resolution_desc">Sort: Resolution high–low</option>
          <option value="modes_desc">Sort: Most modes</option>
        </select>
        <label className="flex items-center gap-1.5 text-xs text-[var(--fg-muted)]">
          <input
            type="checkbox"
            checked={availOnly}
            onChange={(ev) => setAvailOnly(ev.target.checked)}
          />
          Available only
        </label>
        <span className="ml-auto text-xs text-[var(--fg-soft)]">
          {total.toLocaleString()} routes
        </span>
      </div>

      {testMsg && (
        <div
          className="rounded-lg bg-[var(--accent-soft)] px-3 py-2 text-xs text-[var(--accent)]"
          role="status"
        >
          {testMsg}
        </div>
      )}

      <div className="studio-card overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-[var(--border)] bg-[var(--bg-input)] text-[var(--fg-muted)]">
              <tr>
                <th className="px-4 py-2.5">Model</th>
                <th className="px-4 py-2.5">Provider</th>
                <th className="px-4 py-2.5">Modes</th>
                <th className="px-4 py-2.5">Unit USD</th>
                <th className="px-4 py-2.5">Status</th>
                <th className="px-4 py-2.5 text-right">Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border)]">
              {models.map((m) => (
                <tr key={`${m.provider}/${m.id}`} className="hover:bg-[var(--bg-hover)]">
                  <td className="px-4 py-2.5">
                    <div className="font-medium">{m.name}</div>
                    <div className="mono text-[11px] text-[var(--fg-soft)]">{m.id}</div>
                  </td>
                  <td className="px-4 py-2.5">
                    <div className="flex items-center gap-2">
                      <ProviderIcon icon={m.icon} providerId={m.provider} size={18} />
                      <span>{m.provider}</span>
                    </div>
                  </td>
                  <td className="px-4 py-2.5 text-[var(--fg-muted)]">{m.modes.join(", ")}</td>
                  <td className="mono px-4 py-2.5">
                    {typeof m.unit_usd === "number" ? `$${m.unit_usd.toFixed(4)}` : "—"}
                  </td>
                  <td className="px-4 py-2.5">
                    <span className="rounded-full bg-[var(--bg-hover)] px-2 py-0.5 text-[11px]">
                      {m.availability}
                    </span>
                  </td>
                  <td className="px-4 py-2.5 text-right">
                    <div className="inline-flex gap-1.5">
                      <button
                        type="button"
                        className="btn !px-2 !py-1 !text-[11px]"
                        onClick={() => void handleTest(m)}
                      >
                        <Play size={11} /> Test
                      </button>
                      <button
                        type="button"
                        className="btn !px-2 !py-1 !text-[11px]"
                        onClick={() => onNavigate(`create?model=${encodeURIComponent(m.id)}`)}
                      >
                        Use
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
