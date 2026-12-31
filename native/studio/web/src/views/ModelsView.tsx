"use client";

import { useEffect, useState } from "react";
import { MODE_OPTIONS } from "@/components/CreateControls";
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
    const qs = new URLSearchParams({ limit: "100", offset: String(offset), sort });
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

  const routeFor = (m: ModelItem) =>
    connections.find(
      (c) =>
        c.provider === m.provider &&
        c.enabled !== false &&
        c.routes?.[m.id]?.some((md) => !mode || md === mode),
    );

  const openModel = (m: ModelItem) => {
    const conn = routeFor(m);
    const selectedMode = mode || conn?.routes?.[m.id]?.[0];
    if (!conn || !selectedMode) {
      setTestMsg(`Enable ${m.id} on a ${m.provider} connection first.`);
      return;
    }
    const tab =
      Object.entries(MODE_OPTIONS).find(([, options]) =>
        options.some((opt) => opt.value === selectedMode),
      )?.[0] ?? "";
    const params = new URLSearchParams({
      connection: conn.name,
      model: m.id,
      mode: selectedMode,
    });
    if (tab) {
      params.set("tab", tab);
    }
    onNavigate(`create?${params.toString()}`);
  };

  const handleTest = async (m: ModelItem) => {
    const conn = routeFor(m);
    if (!conn) {
      setTestMsg(`Connect a ${m.provider} account first to test ${m.id}.`);
      return;
    }
    setTestMsg(`Checking route ${conn.name} / ${m.id}…`);
    try {
      const res = await apiPost<{
        probe?: { access: string; reason?: string; error?: string; model_listed?: boolean | null };
      }>("api/models/test", {
        connection: conn.name,
        model: m.id,
      });
      const probe = res.probe;
      setTestMsg(
        `${conn.name} / ${m.id} · ${probe?.access ?? "unknown"} ${probe?.reason ?? probe?.error ?? ""}${probe?.model_listed === false ? " · Model absent from list" : ""}`,
      );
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
          {Object.values(MODE_OPTIONS)
            .flat()
            .map((o) => (
              <option key={o.value} value={o.value}>
                {o.value}
              </option>
            ))}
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
          {total > 100 && (
            <>
              <button
                type="button"
                className="btn"
                disabled={offset === 0}
                onClick={() => setOffset(offset - 100)}
              >
                Previous
              </button>
              {offset + 1}–{offset + models.length}
              <button
                type="button"
                className="btn"
                disabled={offset + models.length >= total}
                onClick={() => setOffset(offset + 100)}
              >
                Next
              </button>
            </>
          )}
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
<<<<<<< HEAD
                        onClick={() => openModel(m)}
=======
                        onClick={() => handleUse(m)}
>>>>>>> origin/fix/studio-next-model-selection-and-layout-f73d067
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
