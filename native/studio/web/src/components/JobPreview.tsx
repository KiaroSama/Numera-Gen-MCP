"use client";

import { useEffect, useRef, useState } from "react";
import { apiGet, apiPost, apiUrl, subscribeJobEvents } from "@/lib/api";
import {
  isRecord,
  normalizeJobPhase,
  parseOutputs,
  statusEvent,
  TERMINAL_PHASES,
} from "@/lib/preview-contract";
import type { MediaOutput } from "@/lib/preview-contract";
import type { PreviewEvent } from "@/lib/types";
import { GenerationStage } from "./GenerationStage";

export function JobPreview(props: { requestId: string; modality: string }) {
  return <JobPreviewState key={props.requestId} {...props} />;
}

function JobPreviewState({ requestId, modality }: { requestId: string; modality: string }) {
  const [event, setEvent] = useState<PreviewEvent | null>(null);
  const [outputs, setOutputs] = useState<Array<MediaOutput>>([]);
  const [stale, setStale] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [revision, setRevision] = useState(0);
  const actionLock = useRef(false);
  const mounted = useRef(false);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useEffect(() => {
    let active = true;
    let receiptVersion = 0;
    const controller = new AbortController();
    const loadReceipt = async () => {
      const version = ++receiptVersion;
      try {
        const data = await apiGet<unknown>(
          `api/jobs/${encodeURIComponent(requestId)}`,
          controller.signal,
        );
        if (!active || version !== receiptVersion) {
          return;
        }
        if (
          !isRecord(data) ||
          !isRecord(data.job) ||
          data.job.request_id !== requestId ||
          typeof data.job.status !== "string" ||
          !normalizeJobPhase(data.job.status)
        ) {
          throw new Error("Invalid job receipt.");
        }
        const snapshot = statusEvent(requestId, data.job.status, modality);
        setOutputs(parseOutputs(data.job.outputs, modality));
        setEvent((previous) =>
          !previous || TERMINAL_PHASES.has(snapshot.phase) ? snapshot : previous,
        );
        setStale(false);
      } catch {
        if (active && version === receiptVersion) {
          setStale(true);
        }
      }
    };
    void loadReceipt();
    const unsubscribe = subscribeJobEvents(
      requestId,
      (next) => {
        if (!active) {
          return;
        }
        setEvent(next);
        if (TERMINAL_PHASES.has(next.phase)) {
          void loadReceipt();
        }
      },
      (value) => {
        if (active) {
          setStale(value);
        }
      },
    );
    return () => {
      active = false;
      controller.abort();
      unsubscribe();
    };
  }, [requestId, modality, revision]);

  const act = async (action: "cancel" | "refresh") => {
    if (actionLock.current) {
      return;
    }
    actionLock.current = true;
    setBusy(true);
    setNotice(null);
    try {
      await apiPost(`api/jobs/${encodeURIComponent(requestId)}/${action}`, {});
      if (!mounted.current) {
        return;
      }
      setNotice(
        action === "cancel"
          ? "Cancellation requested. Provider completion and billing are independent; the receipt determines the outcome."
          : "Provider status checked. Existing outputs will appear below.",
      );
      setRevision((value) => value + 1);
    } catch (error) {
      if (mounted.current) {
        setNotice(error instanceof Error ? error.message : "Could not update this job.");
      }
    } finally {
      actionLock.current = false;
      if (mounted.current) {
        setBusy(false);
      }
    }
  };

  return (
    <section
      className="space-y-2"
      aria-label={`Generation ${requestId}`}
      data-request-id={requestId}
    >
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-[var(--fg-muted)]">
        <span className="mono break-all">{requestId}</span>
        <div className="flex gap-2">
          <button
            type="button"
            className="btn !px-2 !py-1 !text-xs"
            disabled={busy}
            onClick={() => setRevision((value) => value + 1)}
          >
            Reload receipt
          </button>
          <button
            type="button"
            className="btn !px-2 !py-1 !text-xs"
            disabled={busy}
            onClick={() => void act("refresh")}
          >
            Check provider
          </button>
        </div>
      </div>
      {notice && (
        <p role="status" className="rounded-lg bg-[var(--bg-input)] p-3 text-xs">
          {notice}
        </p>
      )}
      {outputs.length > 0 ? (
        outputs.map((output) => (
          <GenerationStage
            key={output.output_id}
            modality={output.kind}
            event={event}
            stale={stale}
            finalMediaUrl={apiUrl(`original?id=${encodeURIComponent(output.output_id)}`)}
            finalMime={output.mime}
            downloadUrl={apiUrl(`download?id=${encodeURIComponent(output.output_id)}`)}
          />
        ))
      ) : (
        <GenerationStage
          modality={modality}
          event={event}
          stale={stale}
          cancelPending={busy}
          onCancel={() => void act("cancel")}
        />
      )}
    </section>
  );
}
