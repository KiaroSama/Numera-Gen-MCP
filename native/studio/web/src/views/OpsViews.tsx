"use client";

import { useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import { apiGet, apiPost } from "@/lib/api";
import type { JsonObject } from "@/lib/types";

export function RelayView() {
  const [data, setData] = useState<JsonObject | null>(null);
  const [url, setUrl] = useState("");
  const [enabled, setEnabled] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);

  useEffect(() => {
    apiGet<{ relay?: { enabled?: boolean; url?: string }; managed?: boolean }>("api/relay")
      .then((res) => {
        setData({
          relay: { enabled: Boolean(res.relay?.enabled), url: res.relay?.url ?? "" },
          managed: Boolean(res.managed),
        });
        setEnabled(Boolean(res.relay?.enabled));
        setUrl(res.relay?.url || "");
      })
      .catch(() => {});
  }, []);

  const save = async (ev: React.FormEvent) => {
    ev.preventDefault();
    const res = await apiPost<{ hint?: string; saved?: boolean }>("api/relay", { enabled, url });
    setMsg(res.hint || (res.saved ? "Relay settings saved." : "Updated."));
  };

  return (
    <form
      onSubmit={(ev) => {
        void save(ev);
      }}
      className="studio-card max-w-2xl space-y-4 p-5"
    >
      <h2 className="text-base font-semibold">Proxy & Relay</h2>
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={enabled} onChange={(ev) => setEnabled(ev.target.checked)} />
        Enable relay endpoint
      </label>
      <div>
        <label className="mb-1 block text-xs text-[var(--fg-muted)]">Relay URL</label>
        <input
          type="url"
          value={url}
          onChange={(ev) => setUrl(ev.target.value)}
          placeholder="https://..."
          className="studio-input"
        />
      </div>
      <button type="submit" className="btn btn-primary">
        Save relay settings
      </button>
      {msg && <p className="text-xs text-[var(--accent)]">{msg}</p>}
      {data && (
        <pre className="mono overflow-auto rounded-lg bg-[var(--bg-input)] p-3 text-[11px]">
          {JSON.stringify(data, null, 2)}
        </pre>
      )}
    </form>
  );
}

export function HandoffView() {
  const [profile, setProfile] = useState("comic-builder");
  const [data, setData] = useState<JsonObject | null>(null);

  useEffect(() => {
    apiGet<JsonObject>(`api/handoff?profile=${encodeURIComponent(profile)}`)
      .then(setData)
      .catch(() => setData(null));
  }, [profile]);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap gap-2">
        {[
          "comic-builder",
          "comic-colorizer",
          "revayat-comic",
          "revayat-novel",
          "revayat-scientific",
        ].map((p) => (
          <button
            key={p}
            type="button"
            onClick={() => setProfile(p)}
            className={`btn !px-3 !py-1.5 !text-xs ${profile === p ? "btn-primary" : ""}`}
          >
            {p}
          </button>
        ))}
      </div>
      <div className="studio-card p-5">
        <h2 className="mb-3 text-sm font-semibold">Consumer handoff plan ({profile})</h2>
        <pre className="mono max-h-[520px] overflow-auto rounded-lg bg-[var(--bg-input)] p-3 text-xs">
          {data ? JSON.stringify(data, null, 2) : "Loading…"}
        </pre>
      </div>
    </div>
  );
}

export function StorageView() {
  const [data, setData] = useState<JsonObject | null>(null);
  const [msg, setMsg] = useState<string | null>(null);

  useEffect(() => {
    apiGet<JsonObject>("api/storage")
      .then(setData)
      .catch(() => {});
  }, []);

  const cleanup = async () => {
    const res = await apiPost<JsonObject>("api/storage/cleanup", {});
    setData(res);
    setMsg("Expired previews, temp uploads, and stale probes cleared.");
  };

  return (
    <div className="studio-card max-w-3xl space-y-4 p-5">
      <div className="flex items-center justify-between gap-3">
        <div>
          <h2 className="text-base font-semibold">Storage hygiene</h2>
          <p className="text-xs text-[var(--fg-muted)]">
            Saved media and receipts are never deleted by cleanup.
          </p>
        </div>
        <button type="button" className="btn btn-primary !text-xs" onClick={() => void cleanup()}>
          <Trash2 size={13} /> Clean expired cache
        </button>
      </div>
      {msg && (
        <p className="rounded-lg bg-[var(--ok-soft)] px-3 py-2 text-xs text-[var(--ok)]">{msg}</p>
      )}
      <pre className="mono max-h-[460px] overflow-auto rounded-lg bg-[var(--bg-input)] p-3 text-xs">
        {data ? JSON.stringify(data, null, 2) : "Loading…"}
      </pre>
    </div>
  );
}

export function ToolsView() {
  const [data, setData] = useState<JsonObject | null>(null);

  useEffect(() => {
    apiGet<JsonObject>("api/tools")
      .then(setData)
      .catch(() => {});
  }, []);

  return (
    <div className="studio-card p-5">
      <h2 className="mb-3 text-base font-semibold">MCP Tool Explorer</h2>
      <pre className="mono max-h-[600px] overflow-auto rounded-lg bg-[var(--bg-input)] p-3 text-xs">
        {data ? JSON.stringify(data, null, 2) : "Loading…"}
      </pre>
    </div>
  );
}
