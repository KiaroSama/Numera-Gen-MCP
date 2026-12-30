"use client";

import { useEffect, useMemo, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { ProviderIcon } from "@/components/ProviderIcon";
import { SearchableCombobox } from "@/components/SearchableCombobox";
import type { ComboOption } from "@/components/SearchableCombobox";
import { apiGet, apiPost } from "@/lib/api";
import type { ConnectionItem, ProviderItem } from "@/lib/types";

interface ConnectionsViewProps {
  onConnections: (connections: Array<ConnectionItem>) => void;
  onNavigate: (route: string) => void;
}

export function ConnectionsView({ onNavigate, onConnections }: ConnectionsViewProps) {
  const [connections, setConnections] = useState<Array<ConnectionItem>>([]);
  const [providers, setProviders] = useState<Array<ProviderItem>>([]);
  const [name, setName] = useState("");
  const [provider, setProvider] = useState("fal");
  const [apiKey, setApiKey] = useState("");
  const [baseUrl, setBaseUrl] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = async () => {
    const [c, p] = await Promise.all([
      apiGet<{ connections: Array<ConnectionItem> }>("api/connections"),
      apiGet<{ providers: Array<ProviderItem> }>("api/providers"),
    ]);
    setConnections(c.connections);
    onConnections(c.connections);
    setProviders(p.providers);
  };

  useEffect(() => {
    let active = true;
    Promise.all([
      apiGet<{ connections: Array<ConnectionItem> }>("api/connections"),
      apiGet<{ providers: Array<ProviderItem> }>("api/providers"),
    ])
      .then(([c, p]) => {
        if (!active) {
          return;
        }
        setConnections(c.connections);
        onConnections(c.connections);
        setProviders(p.providers);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [onConnections]);

  const providerOptions: Array<ComboOption> = useMemo(
    () =>
      providers.map((p) => ({
        value: p.id,
        label: p.name,
        subtitle: `${p.category} · ${p.total_models} models`,
        providerId: p.id,
        icon: p.icon,
      })),
    [providers],
  );

  const handleAdd = async (ev: React.FormEvent) => {
    ev.preventDefault();
    setError(null);
    setNotice(null);
    if (!name.trim()) {
      setError("Enter a connection name.");
      return;
    }
    try {
      await apiPost("api/connections", {
        action: "upsert",
        name: name.trim(),
        provider,
        api_key: apiKey.trim() || undefined,
        base_url: baseUrl.trim() || undefined,
      });
      setName("");
      setApiKey("");
      setBaseUrl("");
      setNotice("Connection saved.");
      await load();
    } catch (error_) {
      setError(error_ instanceof Error ? error_.message : "Could not save connection.");
    }
  };

  const handleDelete = async (connName: string) => {
    try {
      await apiPost("api/connections", { action: "delete", name: connName });
      setNotice(`Removed ${connName}.`);
      await load();
    } catch (error_) {
      setError(error_ instanceof Error ? error_.message : "Could not remove connection.");
    }
  };

  return (
    <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_360px]">
      <section className="studio-card overflow-hidden">
        <div className="border-b border-[var(--border)] px-4 py-3 text-sm font-semibold">
          Configured connections ({connections.length})
        </div>
        {connections.length === 0 ? (
          <p className="py-12 text-center text-xs text-[var(--fg-soft)]">
            No connections configured yet. Add one on the right.
          </p>
        ) : (
          <div className="divide-y divide-[var(--border)]">
            {connections.map((c) => (
              <div
                key={c.name}
                className="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
              >
                <div className="flex min-w-0 items-center gap-3">
                  <ProviderIcon icon={c.icon} providerId={c.provider || c.adapter} size={24} />
                  <div className="min-w-0">
                    <div className="truncate text-sm font-medium">{c.name}</div>
                    <div className="truncate text-xs text-[var(--fg-soft)]">
                      {c.provider || c.adapter}
                      {c.models ? ` · ${c.models.length} models` : ""}
                    </div>
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    className="btn !px-2.5 !py-1 !text-xs"
                    onClick={() => onNavigate(`create?connection=${encodeURIComponent(c.name)}`)}
                  >
                    Use
                  </button>
                  <button
                    type="button"
                    className="btn btn-danger !px-2 !py-1 !text-xs"
                    aria-label={`Delete ${c.name}`}
                    onClick={() => void handleDelete(c.name)}
                  >
                    <Trash2 size={13} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      <form
        onSubmit={(ev) => {
          void handleAdd(ev);
        }}
        className="studio-card h-fit space-y-4 p-5"
      >
        <h2 className="text-sm font-semibold">Add connection</h2>
        <SearchableCombobox
          label="Provider"
          value={provider}
          options={providerOptions}
          placeholder="Select provider"
          searchPlaceholder="Search providers…"
          onChange={setProvider}
        />
        <div>
          <label className="mb-1 block text-xs text-[var(--fg-muted)]">Connection name</label>
          <input
            type="text"
            value={name}
            onChange={(ev) => setName(ev.target.value)}
            placeholder="e.g. fal-main"
            className="studio-input"
          />
        </div>
        <div>
          <label className="mb-1 block text-xs text-[var(--fg-muted)]">
            API key (optional for Flow/local)
          </label>
          <input
            type="password"
            value={apiKey}
            onChange={(ev) => setApiKey(ev.target.value)}
            placeholder="Stored privately in local config"
            className="studio-input"
          />
        </div>
        <div>
          <label className="mb-1 block text-xs text-[var(--fg-muted)]">
            Base URL override (optional)
          </label>
          <input
            type="url"
            value={baseUrl}
            onChange={(ev) => setBaseUrl(ev.target.value)}
            placeholder="Provider default"
            className="studio-input"
          />
        </div>
        {error && (
          <p
            className="rounded-lg bg-[var(--bad-soft)] px-3 py-2 text-xs text-[var(--bad)]"
            role="alert"
          >
            {error}
          </p>
        )}
        {notice && (
          <p
            className="rounded-lg bg-[var(--ok-soft)] px-3 py-2 text-xs text-[var(--ok)]"
            role="status"
          >
            {notice}
          </p>
        )}
        <button type="submit" className="btn btn-primary w-full">
          <Plus size={14} /> Save connection
        </button>
      </form>
    </div>
  );
}
