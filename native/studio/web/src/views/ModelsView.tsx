"use client";

import { useEffect, useState } from "react";
import { Play } from "lucide-react";
import { MODE_OPTIONS } from "@/components/CreateControls";
import { ProviderIcon } from "@/components/ProviderIcon";
import { apiGet, apiPost } from "@/lib/api";
import type { ConnectionItem, ModelItem } from "@/lib/types";

interface ModelsViewProps {
  connections: Array<ConnectionItem>;
  onNavigate: (route: string) => void;
}

export function ModelsView({ connections, onNavigate }: ModelsViewProps) {
  const [models, setModels] = useState<Array<ModelItem>>([]);
  const [offset, setOffset] = useState(0);
  const [total, setTotal] = useState(0);
  const [query, setQuery] = useState("");
  const [mode, setMode] = useState("");
  const [sort, setSort] = useState("provider_asc");
  const [availOnly, setAvailOnly] = useState(false);
  const [testMsg, setTestMsg] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    const qs = new URLSearchParams({ limit: "100", sort, offset: String(offset) });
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
        if (!active) {
          return;
        }
        setModels(res.models);
        setTotal(res.total);
      })
      .catch(() => {
        if (active) {
          setModels([]);
          setTotal(0);
        }
      });
    return () => {
      active = false;
    };
  }, [query, mode, sort, availOnly, offset]);

  const handleUse = (m: ModelItem) => {
    const connection = connections.find((c) => c.provider === m.provider && c.enabled !== false);
    if (!connection) {
      setTestMsg(`Connect a ${m.provider} account first to use ${m.id}.`);
      return;
    }
    const modes = mode ? [mode] : m.modes;
    for (const candidate of modes) {
      const tab = Object.entries(MODE_OPTIONS).find(([, options]) =>
        options.some((opt) => opt.value === candidate),
      )?.[0];
      if (tab && m.modes.includes(candidate)) {
        const params = new URLSearchParams({
          connection: connection.name,
          model: m.id,
          tab,
          mode: candidate,
        });
        onNavigate(`create?${params.toString()}`);
        return;
      }
    }
    setTestMsg("This model has no matching Create mode.");
  };

  const handleTest = async (m: ModelItem) => {
    const conn = connections.find((c) => c.provider === m.provider && c.enabled !== false);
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
          onChange={(ev) => {
            setOffset(0);
            setQuery(ev.target.value);
          }}
          placeholder="Search model ID or name…"
          className="studio-input !max-w-xs !py-1.5 !text-sm"
        />
        <select
          value={mode}
          onChange={(ev) => {
            setOffset(0);
            setMode(ev.target.value);
          }}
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
          onChange={(ev) => {
            setOffset(0);
            setSort(ev.target.value);
          }}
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
            onChange={(ev) => {
              setOffset(0);
              setAvailOnly(ev.target.checked);
            }}
          />
          Available only
        </label>
        <span className="ml-auto text-xs text-[var(--fg-soft)]">
          {total.toLocaleString()} routes
        </span>
      </div>

      {total > 100 && (
        <nav aria-label="Model pages" className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            className="btn"
            disabled={!offset}
            onClick={() => setOffset(Math.max(0, offset - 100))}
          >
            Previous
          </button>
          <span className="text-sm">
            {offset + 1}–{Math.min(total, offset + 100)}
          </span>
          <button
            type="button"
            className="btn"
            disabled={offset + 100 >= total}
            onClick={() => setOffset(offset + 100)}
          >
            Next
          </button>
        </nav>
      )}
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
                    {typeof (m.unit_usd ?? m.limits?.unit_usd) === "number"
                      ? `${(m.unit_usd ?? m.limits?.unit_usd)?.toFixed(4)}`
                      : "—"}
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
                        onClick={() => handleUse(m)}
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
