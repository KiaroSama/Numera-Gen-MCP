"use client";

import { useEffect } from "react";
import { Send, X } from "lucide-react";
import type { IconMeta, PlanTicket } from "@/lib/types";
import { ProviderIcon } from "./ProviderIcon";

interface CreatePlanModalProps {
  plans: Array<PlanTicket>;
  estimatedTotalUsd: number | null;
  icon?: IconMeta;
  sending: boolean;
  error: string | null;
  onSend: () => void;
  onCancel: () => void;
}

export function CreatePlanModal({
  plans,
  estimatedTotalUsd,
  icon,
  sending,
  error,
  onSend,
  onCancel,
}: CreatePlanModalProps) {
  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key === "Escape" && !sending) {
        onCancel();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel, sending]);

  const first = plans[0];
  if (!first) {
    return null;
  }
  const isBatch = plans.length > 1;
  const costText =
    estimatedTotalUsd !== null
      ? `$${estimatedTotalUsd.toFixed(4)}`
      : first.cost_estimate.estimated_usd !== null && !isBatch
        ? `$${first.cost_estimate.estimated_usd.toFixed(4)}`
        : "Provider-billed (estimate unavailable)";

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-labelledby="plan-modal-title"
    >
      <div className="w-full max-w-lg rounded-2xl border border-[var(--border-strong)] bg-[var(--bg-elev)] p-5 shadow-[var(--shadow)]">
        <div className="mb-4 flex items-start justify-between gap-3">
          <div className="flex items-center gap-3">
            <ProviderIcon icon={icon} providerId={first.provider} size={32} />
            <div>
              <h2 id="plan-modal-title" className="text-base font-semibold text-[var(--fg)]">
                {isBatch ? `Send ${plans.length} batch requests` : "Confirm generation request"}
              </h2>
              <p className="text-xs text-[var(--fg-muted)]">
                Review the destination, inputs, and cost before sending.
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={sending}
            onClick={onCancel}
            aria-label="Close confirmation dialog"
            className="rounded-lg p-1.5 text-[var(--fg-soft)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg)]"
          >
            <X size={16} />
          </button>
        </div>

        <dl className="grid grid-cols-[120px_1fr] gap-y-2.5 rounded-xl border border-[var(--border)] bg-[var(--bg-input)] p-3.5 text-sm">
          <dt className="text-[var(--fg-muted)]">Connection</dt>
          <dd className="font-medium text-[var(--fg)]">{first.connection}</dd>
          <dt className="text-[var(--fg-muted)]">Model</dt>
          <dd className="mono break-all text-xs text-[var(--fg)]">{first.model}</dd>
          <dt className="text-[var(--fg-muted)]">Mode</dt>
          <dd className="text-[var(--fg)]">
            {first.mode} ({first.modality})
          </dd>
          <dt className="text-[var(--fg-muted)]">Inputs</dt>
          <dd className="text-[var(--fg)]">
            {isBatch
              ? `${plans.length} prompts`
              : `${first.input_count} reference file${first.input_count === 1 ? "" : "s"}`}
          </dd>
          <dt className="text-[var(--fg-muted)]">Estimated cost</dt>
          <dd className="font-semibold text-[var(--accent)]">{costText}</dd>
        </dl>

        {first.prompt_preview && (
          <div className="mt-3 rounded-xl border border-[var(--border)] bg-[var(--bg-input)] p-3">
            <div className="mb-1 text-xs font-medium text-[var(--fg-muted)]">
              {isBatch ? "First prompt preview" : "Prompt"}
            </div>
            <p className="line-clamp-3 text-xs text-[var(--fg)]">{first.prompt_preview}</p>
          </div>
        )}

        {error && (
          <p
            className="mt-3 rounded-lg bg-[var(--bad-soft)] px-3 py-2 text-xs text-[var(--bad)]"
            role="alert"
          >
            {error}
          </p>
        )}

        <p className="mt-3 text-xs text-[var(--fg-soft)]">
          Each item submits once with its own idempotent request ID. Cancelling locally does not
          stop provider billing.
        </p>

        <div className="mt-5 flex items-center justify-end gap-2.5">
          <button type="button" className="btn" disabled={sending} onClick={onCancel}>
            Cancel
          </button>
          <button type="button" className="btn btn-primary" disabled={sending} onClick={onSend}>
            <Send size={14} />
            {sending ? "Sending…" : isBatch ? `Send ${plans.length} requests` : "Send request"}
          </button>
        </div>
      </div>
    </div>
  );
}
