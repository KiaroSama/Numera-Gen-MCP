"use client";

import { useEffect, useState } from "react";
import { Check, Copy, ExternalLink } from "lucide-react";
import { apiGet, safeHttpsUrl } from "@/lib/api";
import type { HelpData } from "@/lib/types";

export function HelpView() {
  const [data, setData] = useState<HelpData | null>(null);
  const [copyError, setCopyError] = useState(false);
  const [copied, setCopied] = useState<string | null>(null);

  useEffect(() => {
    apiGet<HelpData>("api/help")
      .then(setData)
      .catch(() => {});
  }, []);

  const copyText = async (value: string) => {
    setCopyError(false);
    try {
      await navigator.clipboard.writeText(value);
    } catch {
      setCopied(null);
      setCopyError(true);
      return;
    }
    setCopied(value);
    window.setTimeout(() => setCopied(null), 1800);
  };

  if (!data) {
    return (
      <div className="studio-card p-6 text-xs text-[var(--fg-soft)]">Loading support info…</div>
    );
  }

  return (
    <div className="space-y-5">
      {copyError && (
        <p role="alert" className="sticky top-16 z-10 studio-card p-3 text-sm text-[var(--warn)]">
          Clipboard unavailable. Select and copy the text manually.
        </p>
      )}
      <section className="studio-card flex flex-wrap items-center justify-between gap-4 p-5">
        <div>
          <h2 className="text-lg font-semibold">{data.product}</h2>
          <p className="text-xs text-[var(--fg-muted)]">
            Version {data.version} · Native Rust media router and Studio
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          {safeHttpsUrl(data.repo_url) && (
            <a
              href={safeHttpsUrl(data.repo_url) ?? undefined}
              target="_blank"
              rel="noreferrer noopener"
              className="btn btn-primary !text-xs"
            >
              Open GitHub repository <ExternalLink size={13} />
            </a>
          )}
          {safeHttpsUrl(data.releases_url) && (
            <a
              href={safeHttpsUrl(data.releases_url) ?? undefined}
              target="_blank"
              rel="noreferrer noopener"
              className="btn !text-xs"
            >
              Releases <ExternalLink size={13} />
            </a>
          )}
          {safeHttpsUrl(data.issues_url) && (
            <a
              href={safeHttpsUrl(data.issues_url) ?? undefined}
              target="_blank"
              rel="noreferrer noopener"
              className="btn !text-xs"
            >
              Issues <ExternalLink size={13} />
            </a>
          )}
        </div>
      </section>

      <section className="studio-card p-5" id="donate">
        <h3 className="text-base font-semibold">Donate & support development</h3>
        <p className="mt-1 text-xs text-[var(--fg-muted)]">
          Double-check the network before sending any transfer.
        </p>
        <div className="mt-4 divide-y divide-[var(--border)] rounded-xl border border-[var(--border)]">
          {data.wallets.map((w) => (
            <div
              key={w.network}
              className="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
            >
              <div className="w-32 shrink-0">
                <div className="text-sm font-medium">{w.network}</div>
                <div className="text-[11px] text-[var(--fg-soft)]">{w.asset}</div>
              </div>
              <code className="mono min-w-0 flex-1 break-all text-xs text-[var(--fg-muted)]">
                {w.address}
              </code>
              <button
                type="button"
                className="btn !px-2.5 !py-1 !text-xs"
                onClick={() => void copyText(w.address)}
              >
                {copied === w.address ? (
                  <Check size={12} className="text-[var(--ok)]" />
                ) : (
                  <Copy size={12} />
                )}
                {copied === w.address ? "Copied" : "Copy"}
              </button>
            </div>
          ))}
        </div>
      </section>

      <section className="studio-card p-5">
        <h3 className="mb-3 text-base font-semibold">Quick diagnostics</h3>
        <div className="space-y-2.5">
          {data.diagnostics.map((d) => (
            <div
              key={d.command}
              className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-3 py-2"
            >
              <span className="text-xs text-[var(--fg-muted)]">{d.label}</span>
              <code className="mono min-w-0 [overflow-wrap:anywhere] text-xs">{d.command}</code>
              <button
                type="button"
                className="btn !px-2 !py-1 !text-[11px]"
                onClick={() => void copyText(d.command)}
              >
                {copied === d.command ? "Copied" : "Copy"}
              </button>
            </div>
          ))}
          {data.log_dir && (
            <div className="flex items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-3 py-2">
              <span className="text-xs text-[var(--fg-muted)]">Log folder</span>
              <code className="mono min-w-0 flex-1 break-all text-xs">{data.log_dir}</code>
              <button
                type="button"
                className="btn !px-2 !py-1 !text-[11px]"
                onClick={() => void copyText(data.log_dir)}
              >
                {copied === data.log_dir ? "Copied" : "Copy"}
              </button>
            </div>
          )}
        </div>
      </section>
    </div>
  );
}
