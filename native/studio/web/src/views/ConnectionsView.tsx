"use client";

import { useEffect, useMemo, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { isJson } from "@/lib/types";
import { ProviderIcon } from "@/components/ProviderIcon";
import { SearchableCombobox } from "@/components/SearchableCombobox";
import type { ComboOption } from "@/components/SearchableCombobox";
import { apiGet, apiPost } from "@/lib/api";
import type { ConnectionItem, ProviderItem, ModelItem, JsonObject } from "@/lib/types";

interface ConnectionsViewProps {
  onConnections: (connections: Array<ConnectionItem>) => void;
  onNavigate: (route: string) => void;
}

export function ConnectionsView({ onNavigate, onConnections }: ConnectionsViewProps) {
  const [connections, setConnections] = useState<Array<ConnectionItem>>([]);
  const [connectionsLoaded, setConnectionsLoaded] = useState(false);
  const [connectionsError, setConnectionsError] = useState(false);
  const [reloadToken, setReloadToken] = useState(0);
  const [providers, setProviders] = useState<Array<ProviderItem>>([]);
  const [models, setModels] = useState<Array<ModelItem>>([]);
  const [selected, setSelected] = useState<Array<string>>([]);
  const [query, setQuery] = useState("");
  const [saving, setSaving] = useState(false);
  const [name, setName] = useState("");
  const [provider, setProvider] = useState("fal");
  const [apiKey, setApiKey] = useState("");
  const [baseUrl, setBaseUrl] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = async () => {
    setConnectionsLoaded(false);
    setConnectionsError(false);
    const [c, p] = await Promise.all([
      apiGet<{ connections: Array<ConnectionItem> }>("api/connections"),
      apiGet<{ providers: Array<ProviderItem> }>("api/providers"),
    ]).catch((error: unknown) => {
      setConnectionsError(true);
      throw error;
    });
    setConnections(c.connections);
    onConnections(c.connections);
    setProviders(p.providers);
    setConnectionsLoaded(true);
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
        setConnectionsLoaded(true);
      })
      .catch(() => {
        if (active) {
          setConnectionsError(true);
        }
      });
    return () => {
      active = false;
    };
  }, [onConnections, reloadToken]);

  useEffect(() => {
    let active = true;
    apiGet<{ models: Array<ModelItem> }>(`api/providers/${encodeURIComponent(provider)}`)
      .then((data) => {
        if (active) {
          const enabled = data.models.filter((m) =>
            ["api", "gflow", "cookie", "local_workflow"].includes(m.availability),
          );
          setModels(enabled);
          setSelected(enabled.map((m) => m.id));
        }
      })
      .catch(() => {
        if (active) {
          setError("Cannot load the provider's model list.");
        }
      });
    return () => {
      active = false;
    };
  }, [provider]);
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

  const handleAdd = async (ev: React.FormEvent<HTMLFormElement>) => {
    ev.preventDefault();
    setError(null);
    setNotice(null);
    if (!name.trim()) {
      setError("Enter a connection name.");
      return;
    }
    if (!connectionsLoaded || saving || selected.length === 0) {
      return;
    }
    if (connections.some((c) => c.name === name.trim())) {
      setError("That connection already exists. Use a different name to keep its settings.");
      return;
    }
    const form = new FormData(ev.currentTarget);
    const settings: JsonObject = {};
    for (const field of ["project_id", "location", "client_id"]) {
      const val = form.get(field);
      if (typeof val === "string") {
        settings[field] = val.trim();
      }
    }
    const workflow = form.get("workflow");
    if (typeof workflow === "string") {
      try {
        const graph: unknown = JSON.parse(workflow);
        if (!isJson(graph) || !graph || Array.isArray(graph) || typeof graph !== "object") {
          throw new Error("Expected a workflow object.");
        }
        settings.workflow = graph;
      } catch {
        setError("Provide the ComfyUI workflow in API JSON format.");
        return;
      }
    }
    setSaving(true);
    try {
      await apiPost("api/connections", {
        ...settings,
        models: selected,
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
    } finally {
      setSaving(false);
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
        {connectionsError ? (
          <div className="p-4 text-xs">
            <p role="alert">
              Cannot load configured connections. Retry before adding a connection.
            </p>
            <button
              type="button"
              className="btn mt-2"
              onClick={() => {
                setConnectionsLoaded(false);
                setConnectionsError(false);
                setReloadToken((value) => value + 1);
              }}
            >
              Retry
            </button>
          </div>
        ) : !connectionsLoaded ? (
          <p className="p-4 text-xs" role="status">
            Loading configured connections…
          </p>
        ) : connections.length === 0 ? (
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
                      {c.routes ? ` · ${Object.keys(c.routes).length} models` : " · Disabled"}
                    </div>
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    className="btn !px-2.5 !py-1 !text-xs"
                    disabled={!c.routes || Object.keys(c.routes).length === 0}
                    onClick={() =>
                      onNavigate(
                        `create?${new URLSearchParams({ connection: c.name, mode: Object.values(c.routes ?? {})[0]?.[0] ?? "text-to-image" }).toString()}`,
                      )
                    }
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
          onChange={(id) => {
            if (id === provider) {
              return;
            }
            setProvider(id);
            setSelected([]);
            setModels([]);
            setQuery("");
            setError(null);
            setApiKey("");
            setBaseUrl("");
          }}
        />
        <details className="text-xs">
          <summary>
            Models ({selected.length} of {models.length} enabled)
          </summary>
          <input
            className="studio-input mt-2"
            value={query}
            placeholder="Filter models"
            onChange={(ev) => setQuery(ev.target.value)}
          />
          <div className="flex gap-2">
            <button
              className="btn"
              type="button"
              onClick={() => setSelected(models.map((m) => m.id))}
            >
              Select all
            </button>
            <button className="btn" type="button" onClick={() => setSelected([])}>
              Clear all
            </button>
          </div>
          <div className="max-h-60 space-y-1 overflow-auto">
            {models
              .filter((m) => `${m.id} ${m.name}`.toLowerCase().includes(query.trim().toLowerCase()))
              .map((m) => (
                <label key={m.id} className="block break-all">
                  <input
                    type="checkbox"
                    checked={selected.includes(m.id)}
                    onChange={(ev) =>
                      setSelected(
                        ev.target.checked
                          ? [...selected, m.id]
                          : selected.filter((id) => id !== m.id),
                      )
                    }
                  />{" "}
                  {m.id}
                </label>
              ))}
          </div>
        </details>
        {provider === "vertex" && (
          <>
            <input
              required
              className="studio-input"
              name="project_id"
              placeholder="Google Cloud project ID"
            />
            <input
              required
              className="studio-input"
              name="location"
              placeholder="Vertex location"
            />
          </>
        )}
        {provider === "adobe" && (
          <input required className="studio-input" name="client_id" placeholder="Adobe client ID" />
        )}
        {provider === "comfyui" && (
          <textarea
            required
            className="studio-input"
            name="workflow"
            rows={6}
            placeholder="Workflow in API JSON format"
          />
        )}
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
        <button
          type="submit"
          disabled={!connectionsLoaded || saving || !selected.length}
          className="btn btn-primary w-full"
        >
          <Plus size={14} /> Save connection
        </button>
      </form>
    </div>
  );
}
