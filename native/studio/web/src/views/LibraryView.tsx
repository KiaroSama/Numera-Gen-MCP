"use client";

import { useEffect, useState } from "react";
import { Copy, Download, Maximize2, Trash2 } from "lucide-react";
import { GlbViewer } from "@/components/GlbViewer";
import { Lightbox } from "@/components/Lightbox";
import { ProviderIcon } from "@/components/ProviderIcon";
import { apiDelete, apiGet, apiUrl } from "@/lib/api";
import type { LibraryItem } from "@/lib/types";

export function LibraryView() {
  const [items, setItems] = useState<Array<LibraryItem>>([]);
  const [total, setTotal] = useState(0);
  const [kind, setKind] = useState("all");
  const [query, setQuery] = useState("");
  const [appliedQuery, setAppliedQuery] = useState("");
  const [offset, setOffset] = useState(0);
  const [refresh, setRefresh] = useState(0);
  const requestKey = JSON.stringify([kind, appliedQuery, offset, refresh]);
  const [settledKey, setSettledKey] = useState("");
  const loading = settledKey !== requestKey;
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<LibraryItem | null>(null);
  const [lightbox, setLightbox] = useState<{ src: string; alt: string } | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    const qs = new URLSearchParams({ limit: "60", offset: String(offset) });
    if (kind !== "all") {
      qs.set("kind", kind);
    }
    if (appliedQuery) {
      qs.set("q", appliedQuery);
    }
    apiGet<{ items: Array<LibraryItem>; total: number }>(`api/library?${qs.toString()}`)
      .then((res) => {
        if (!active) {
          return;
        }
        setError(null);
        setItems(res.items);
        setTotal(res.total);
        if (offset >= res.total && offset > 0) {
          setOffset(Math.max(0, Math.floor((res.total - 1) / 60) * 60));
        }
      })
      .catch((error_: unknown) => {
        if (active) {
          setItems([]);
          setTotal(0);
          setError(error_ instanceof Error ? error_.message : "Could not load library.");
        }
      })
      .finally(() => {
        if (active) {
          setSettledKey(requestKey);
        }
      });
    return () => {
      active = false;
    };
  }, [kind, appliedQuery, offset, requestKey]);

  const load = () => {
    setOffset(0);
    setAppliedQuery(query.trim());
    setRefresh((v) => v + 1);
  };

  const showToast = (msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast(null), 2600);
  };

  const copyPath = async (text: string) => {
    await navigator.clipboard.writeText(text);
    showToast("Path copied.");
  };

  const handleDelete = async (id: string) => {
    await apiDelete(`api/library/${encodeURIComponent(id)}`);
    setSelected(null);
    setRefresh((v) => v + 1);
    showToast("Output deleted.");
  };

  return (
    <div className="space-y-4">
      <div className="studio-card flex flex-wrap items-center justify-between gap-3 p-4">
        <div className="flex flex-wrap items-center gap-2">
          {["all", "image", "video", "audio", "3d"].map((k) => (
            <button
              key={k}
              type="button"
              onClick={() => {
                setKind(k);
                setOffset(0);
              }}
              className={`btn !px-3 !py-1.5 !text-xs ${kind === k ? "btn-primary" : ""}`}
            >
              {k === "all" ? `All (${total})` : k.toUpperCase()}
            </button>
          ))}
        </div>
        <div className="flex min-w-0 max-w-full items-center gap-2">
          <input
            type="search"
            value={query}
            onChange={(ev) => setQuery(ev.target.value)}
            aria-label="Filter by model or prompt"
            placeholder="Filter by model or prompt…"
            className="studio-input min-w-0 !w-56 !py-1.5 !text-xs"
          />
          <button type="button" className="btn !py-1.5 !text-xs" onClick={() => void load()}>
            Filter
          </button>
        </div>
      </div>

      {toast && (
        <div
          className="rounded-lg bg-[var(--ok-soft)] px-3 py-2 text-xs text-[var(--ok)]"
          role="status"
        >
          {toast}
        </div>
      )}

      {loading ? (
        <div role="status" className="studio-card p-6 text-sm">
          Loading outputs…
        </div>
      ) : error ? (
        <div role="alert" className="text-xs text-[var(--bad)]">
          {error}
        </div>
      ) : items.length === 0 ? (
        <div className="studio-card py-14 text-center text-sm text-[var(--fg-soft)]">
          No saved outputs match this filter.
        </div>
      ) : (
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
          {items.map((item) => (
            <div key={item.output_id} className="studio-card flex flex-col overflow-hidden">
              <button
                type="button"
                onClick={() => setSelected(item)}
                className="relative aspect-square overflow-hidden bg-[var(--bg-input)]"
              >
                {item.kind === "image" ? (
                  <img
                    src={apiUrl(`thumbnail?id=${encodeURIComponent(item.output_id)}`)}
                    alt={item.model || "Output"}
                    className="h-full w-full object-cover transition hover:scale-[1.03]"
                  />
                ) : (
                  <div className="flex h-full items-center justify-center text-xs font-medium uppercase text-[var(--fg-soft)]">
                    {item.kind}
                  </div>
                )}
              </button>
              <div className="flex flex-1 flex-col gap-2 p-3 text-xs">
                <div className="flex items-center gap-2">
                  <ProviderIcon icon={item.icon} providerId={item.provider} size={18} />
                  <span className="truncate font-medium">
                    {item.model || item.provider || "Unknown model"}
                  </span>
                </div>
                <div className="flex items-center justify-between text-[var(--fg-soft)]">
                  <span>
                    {item.width && item.height ? `${item.width}×${item.height}` : item.kind}
                  </span>
                  <span>
                    {typeof item.cost_usd === "number" ? `$${item.cost_usd.toFixed(4)}` : "—"}
                  </span>
                </div>
                <div className="mt-auto flex items-center gap-1.5 pt-1">
                  <a
                    href={apiUrl(`download?id=${encodeURIComponent(item.output_id)}`)}
                    className="btn flex-1 !py-1 !text-[11px]"
                  >
                    <Download size={12} /> Download
                  </a>
                  <button
                    type="button"
                    className="btn btn-danger !px-2 !py-1 !text-[11px]"
                    aria-label="Delete output"
                    onClick={() => void handleDelete(item.output_id)}
                  >
                    <Trash2 size={12} />
                  </button>
                </div>
              </div>
            </div>
          ))}
        </div>
      )}

      {!loading && total > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <button
            type="button"
            className="btn"
            disabled={offset === 0}
            onClick={() => setOffset(Math.max(0, offset - 60))}
          >
            Previous
          </button>
          <span className="text-xs">
            {offset + 1}–{Math.min(offset + 60, total)} of {total}
          </span>
          <button
            type="button"
            className="btn"
            disabled={offset + 60 >= total}
            onClick={() => setOffset(offset + 60)}
          >
            Next
          </button>
        </div>
      )}

      {selected && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4"
          role="dialog"
          aria-modal="true"
        >
          <div className="max-h-[92vh] w-full max-w-3xl overflow-y-auto rounded-2xl border border-[var(--border-strong)] bg-[var(--bg-elev)] p-5 shadow-[var(--shadow)]">
            <div className="mb-3 flex items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <ProviderIcon icon={selected.icon} providerId={selected.provider} size={22} />
                <strong className="text-sm">{selected.model || selected.output_id}</strong>
              </div>
              <button
                type="button"
                className="btn !px-3 !py-1 !text-xs"
                onClick={() => setSelected(null)}
              >
                Close
              </button>
            </div>

            {selected.kind === "image" && (
              <div className="relative overflow-hidden rounded-xl bg-black/40">
                <img
                  src={apiUrl(`original?id=${encodeURIComponent(selected.output_id)}`)}
                  alt={selected.model || "Output"}
                  className="mx-auto max-h-[420px] w-auto object-contain"
                />
                <button
                  type="button"
                  onClick={() =>
                    setLightbox({
                      src: apiUrl(`original?id=${encodeURIComponent(selected.output_id)}`),
                      alt: selected.model || "Output",
                    })
                  }
                  className="btn absolute right-3 top-3 !px-2.5 !py-1 !text-xs"
                >
                  <Maximize2 size={12} /> Zoom
                </button>
              </div>
            )}

            {selected.kind === "video" && (
              <video
                src={apiUrl(`original?id=${encodeURIComponent(selected.output_id)}`)}
                controls
                className="max-h-[420px] w-full rounded-xl bg-black"
              />
            )}

            {selected.kind === "audio" && (
              <audio
                src={apiUrl(`original?id=${encodeURIComponent(selected.output_id)}`)}
                controls
                className="w-full"
              />
            )}

            {selected.kind === "3d" && (
              <GlbViewer src={apiUrl(`original?id=${encodeURIComponent(selected.output_id)}`)} />
            )}

            {selected.path && (
              <div className="mt-4 flex items-center gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-input)] p-2.5">
                <code className="mono min-w-0 flex-1 truncate text-xs">{selected.path}</code>
                <button
                  type="button"
                  className="btn !px-2.5 !py-1 !text-xs"
                  onClick={() => {
                    if (selected.path) {
                      void copyPath(selected.path);
                    }
                  }}
                >
                  <Copy size={12} /> Copy
                </button>
              </div>
            )}
          </div>
        </div>
      )}

      {lightbox && (
        <Lightbox src={lightbox.src} alt={lightbox.alt} onClose={() => setLightbox(null)} />
      )}
    </div>
  );
}
