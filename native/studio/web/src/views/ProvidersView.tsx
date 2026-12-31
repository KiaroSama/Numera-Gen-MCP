"use client";

import { useEffect, useState } from "react";
import { ArrowLeft, ExternalLink, LogIn, RefreshCw } from "lucide-react";
import { ProviderIcon } from "@/components/ProviderIcon";
import { apiGet, apiPost, safeHttpsUrl } from "@/lib/api";
import type { GflowStatus, ModelItem, ProviderItem } from "@/lib/types";

interface ProvidersViewProps {
  selectedId: string | null;
  onNavigate: (route: string) => void;
}

export function ProvidersView({ selectedId, onNavigate }: ProvidersViewProps) {
  const [providers, setProviders] = useState<Array<ProviderItem>>([]);
  const [search, setSearch] = useState("");
  const [detail, setDetail] = useState<{
    provider: ProviderItem;
    models: Array<ModelItem>;
    gflow?: GflowStatus | null;
  } | null>(null);
  const [browser, setBrowser] = useState("chrome");
  const [busy, setBusy] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    const q = search.trim();
    const qs = q.length >= 2 ? `?q=${encodeURIComponent(q)}` : "";
    apiGet<{ providers: Array<ProviderItem> }>(`api/providers${qs}`)
      .then((res) => setProviders(res.providers))
      .catch(() => setProviders([]));
  }, [search]);

  useEffect(() => {
    let active = true;
    if (!selectedId) {
      return;
    }
    apiGet<{ provider: ProviderItem; models: Array<ModelItem>; gflow?: GflowStatus | null }>(
      `api/providers/${encodeURIComponent(selectedId)}`,
    )
      .then((res) => {
        if (active) {
          setDetail(res);
        }
      })
      .catch(() => {
        if (active) {
          setDetail(null);
        }
      });
    return () => {
      active = false;
    };
  }, [selectedId]);

  const runFlow = async (action: "check" | "install" | "update" | "login") => {
    setBusy(action);
    setNotice(null);
    try {
      const res = await apiPost<{ gflow: GflowStatus; result?: { command?: string } }>(
        "api/providers/flow/action",
        { action, browser },
      );
      setDetail((prev) => (prev ? { ...prev, gflow: res.gflow } : prev));
      setNotice(
        action === "login"
          ? `Sign-in launched with ${browser}. Status refreshed.`
          : action === "check"
            ? `Latest release checked: ${res.gflow.latest_version ? `v${res.gflow.latest_version}` : "unavailable"}.`
            : `Google Flow CLI ${action} completed.`,
      );
    } catch (error) {
      setNotice(error instanceof Error ? error.message : "Google Flow action failed.");
    } finally {
      setBusy(null);
    }
  };

  if (selectedId && detail) {
    const p = detail.provider;
    const gflow = detail.gflow;
    return (
      <div className="space-y-5">
        <button
          type="button"
          className="btn !px-3 !py-1.5 !text-xs"
          onClick={() => onNavigate("providers")}
        >
          <ArrowLeft size={14} /> All providers
        </button>

        <section className="studio-card flex flex-wrap items-center justify-between gap-4 p-5">
          <div className="flex items-center gap-3.5">
            <ProviderIcon icon={p.icon} providerId={p.id} size={40} />
            <div>
              <h2 className="text-lg font-semibold">{p.name}</h2>
              <p className="text-xs text-[var(--fg-muted)]">
                {p.category} · {detail.models.length}{" "}
                {detail.models.length === 1 ? "model" : "models"}
              </p>
            </div>
          </div>
          {safeHttpsUrl(p.docs) && (
            <a
              href={safeHttpsUrl(p.docs) ?? undefined}
              target="_blank"
              rel="noreferrer noopener"
              className="btn !text-xs"
            >
              Docs <ExternalLink size={13} />
            </a>
          )}
        </section>

        {p.id === "flow" && gflow && (
          <section className="studio-card space-y-4 p-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h3 className="text-base font-semibold">Google Flow CLI (gflow-cli)</h3>
                <p className="text-xs text-[var(--fg-muted)]">
                  Primary connection engine for Google Flow via ffroliva/gflow-cli.
                </p>
              </div>
              <span
                className={`rounded-full px-2.5 py-0.5 text-xs font-medium ${
                  gflow.authenticated
                    ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                    : "bg-[var(--warn-soft)] text-[var(--warn)]"
                }`}
              >
                {gflow.authenticated ? "Signed in" : "Sign-in needed"}
              </span>
            </div>

            <dl className="grid gap-3 text-xs sm:grid-cols-3">
              <div className="rounded-lg border border-[var(--border)] bg-[var(--bg-input)] p-3">
                <dt className="text-[var(--fg-soft)]">Installed version</dt>
                <dd className="mono mt-1 font-medium">
                  {gflow.version ? `v${gflow.version}` : "Not installed"}
                </dd>
              </div>
              <div className="rounded-lg border border-[var(--border)] bg-[var(--bg-input)] p-3">
                <dt className="text-[var(--fg-soft)]">Latest release</dt>
                <dd className="mono mt-1 font-medium">
                  {gflow.latest_version ? `v${gflow.latest_version}` : "Not checked yet"}
                </dd>
              </div>
              <div className="rounded-lg border border-[var(--border)] bg-[var(--bg-input)] p-3">
                <dt className="text-[var(--fg-soft)]">Auth status</dt>
                <dd className="mt-1 truncate font-medium">{gflow.auth_detail}</dd>
              </div>
            </dl>

            <div className="flex flex-wrap items-center gap-2.5">
              <button
                type="button"
                className="btn !text-xs"
                disabled={busy !== null}
                onClick={() => void runFlow("check")}
              >
                <RefreshCw size={13} className={busy === "check" ? "animate-spin" : ""} />
                {busy === "check" ? "Checking…" : "Check status & update"}
              </button>
              <button
                type="button"
                className="btn !text-xs"
                disabled={busy !== null}
                onClick={() => void runFlow(gflow.installed ? "update" : "install")}
              >
                {busy === "install" || busy === "update"
                  ? "Working…"
                  : gflow.installed
                    ? "Update gflow-cli"
                    : "Install gflow-cli"}
              </button>

              <div className="flex items-center gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-2 py-1">
                <select
                  aria-label="Browser for Google Flow sign-in"
                  value={browser}
                  onChange={(ev) => setBrowser(ev.target.value)}
                  className="bg-transparent text-xs outline-none"
                >
                  <option value="chrome">Chrome</option>
                  <option value="edge">Edge</option>
                  <option value="firefox">Firefox</option>
                  <option value="chromium">Chromium</option>
                </select>
                <button
                  type="button"
                  className="btn btn-primary !px-3 !py-1 !text-xs"
                  disabled={busy !== null || !gflow.installed}
                  onClick={() => void runFlow("login")}
                >
                  <LogIn size={13} />
                  {busy === "login" ? "Signing in…" : "Sign in with gflow-cli"}
                </button>
              </div>
            </div>

            {notice && (
              <p
                className="rounded-lg bg-[var(--accent-soft)] px-3 py-2 text-xs text-[var(--accent)]"
                role="status"
              >
                {notice}
              </p>
            )}
          </section>
        )}

        <section className="studio-card overflow-hidden">
          <div className="overflow-x-auto">
            <table className="w-full text-left text-xs">
              <thead className="border-b border-[var(--border)] bg-[var(--bg-input)] text-[var(--fg-muted)]">
                <tr>
                  <th className="px-4 py-2.5">Model</th>
                  <th className="px-4 py-2.5">Modes</th>
                  <th className="px-4 py-2.5">Availability</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border)]">
                {detail.models.map((m) => (
                  <tr key={m.id} className="hover:bg-[var(--bg-hover)]">
                    <td className="px-4 py-2.5">
                      <div className="font-medium">{m.name}</div>
                      <div className="mono text-[11px] text-[var(--fg-soft)]">{m.id}</div>
                    </td>
                    <td className="px-4 py-2.5 text-[var(--fg-muted)]">{m.modes.join(", ")}</td>
                    <td className="px-4 py-2.5">
                      <span className="rounded-full bg-[var(--bg-hover)] px-2 py-0.5 text-[11px]">
                        {m.availability}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      </div>
    );
  }

  return (
    <div className="space-y-4">
      <div className="studio-card flex flex-wrap items-center justify-between gap-3 p-4">
        <input
          type="search"
          value={search}
          onChange={(ev) => setSearch(ev.target.value)}
          placeholder="Search providers (type 2+ characters)…"
          className="studio-input !max-w-sm !py-1.5 !text-sm"
        />
        <span className="text-xs text-[var(--fg-soft)]">{providers.length} providers</span>
      </div>

      <div className="grid gap-3.5 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
        {providers.map((p) => (
          <button
            key={p.id}
            type="button"
            onClick={() => onNavigate(`providers/${p.id}`)}
            className="studio-card flex flex-col gap-3 p-4 text-left transition hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]"
          >
            <div className="flex items-center gap-3">
              <ProviderIcon icon={p.icon} providerId={p.id} size={28} />
              <div className="min-w-0 flex-1">
                <div className="truncate text-sm font-semibold">{p.name}</div>
                <div className="truncate text-[11px] text-[var(--fg-soft)]">{p.category}</div>
              </div>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-[var(--fg-muted)]">
              <span>
                {p.total_models} {p.total_models === 1 ? "model" : "models"}
              </span>
              {p.max_tier && (
                <span className="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 text-[11px] text-[var(--accent)]">
                  Up to {p.max_tier}
                </span>
              )}
            </div>
          </button>
        ))}
      </div>
    </div>
  );
}
