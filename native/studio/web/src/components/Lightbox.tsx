"use client";

import { useEffect, useRef, useState } from "react";
import { Maximize2, Minus, Plus, RotateCcw, X } from "lucide-react";

interface LightboxProps {
  src: string;
  alt: string;
  onClose: () => void;
}

export function Lightbox({ src, alt, onClose }: LightboxProps) {
  const [zoom, setZoom] = useState<number | "fit">("fit");
  const [natural, setNatural] = useState<{ w: number; h: number } | null>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<{ x: number; y: number; sl: number; st: number } | null>(null);

  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") {
        onClose();
      }
      if (ev.key === "+" || ev.key === "=") {
        setZoom((z) => Math.min(4, (z === "fit" ? 1 : z) + 0.25));
      }
      if (ev.key === "-") {
        setZoom((z) => Math.max(0.25, (z === "fit" ? 1 : z) - 0.25));
      }
      if (ev.key === "0") {
        setZoom("fit");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const numericZoom = zoom === "fit" ? 1 : zoom;
  const pctLabel = zoom === "fit" ? "Fit" : `${Math.round(zoom * 100)}%`;

  const onWheel = (ev: React.WheelEvent) => {
    if (!ev.ctrlKey && !ev.metaKey && zoom === "fit") {
      return;
    }
    ev.preventDefault();
    const delta = ev.deltaY < 0 ? 0.2 : -0.2;
    setZoom((prev) => {
      const cur = prev === "fit" ? 1 : prev;
      return Math.min(4, Math.max(0.25, Number((cur + delta).toFixed(2))));
    });
  };

  const onPointerDown = (ev: React.PointerEvent<HTMLDivElement>) => {
    if (zoom === "fit" || !stageRef.current) {
      return;
    }
    dragRef.current = {
      x: ev.clientX,
      y: ev.clientY,
      sl: stageRef.current.scrollLeft,
      st: stageRef.current.scrollTop,
    };
    ev.currentTarget.setPointerCapture(ev.pointerId);
  };

  const onPointerMove = (ev: React.PointerEvent) => {
    if (!dragRef.current || !stageRef.current) {
      return;
    }
    stageRef.current.scrollLeft = dragRef.current.sl - (ev.clientX - dragRef.current.x);
    stageRef.current.scrollTop = dragRef.current.st - (ev.clientY - dragRef.current.y);
  };

  const onPointerUp = () => {
    dragRef.current = null;
  };

  return (
    <div
      className="fixed inset-0 z-50 flex flex-col bg-black/90 text-white"
      role="dialog"
      aria-modal="true"
      aria-label="Image viewer"
    >
      <div className="flex shrink-0 items-center justify-between gap-2 border-b border-white/10 px-4 py-2.5">
        <span className="truncate text-sm text-white/85">{alt}</span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            className="rounded-lg bg-white/10 px-2 py-1 text-xs hover:bg-white/20"
            onClick={() =>
              setZoom((z) => Math.max(0.25, Number(((z === "fit" ? 1 : z) - 0.25).toFixed(2))))
            }
            aria-label="Zoom out"
          >
            <Minus size={14} />
          </button>
          <span className="min-w-[3.2rem] text-center text-xs font-medium">{pctLabel}</span>
          <button
            type="button"
            className="rounded-lg bg-white/10 px-2 py-1 text-xs hover:bg-white/20"
            onClick={() =>
              setZoom((z) => Math.min(4, Number(((z === "fit" ? 1 : z) + 0.25).toFixed(2))))
            }
            aria-label="Zoom in"
          >
            <Plus size={14} />
          </button>
          <button
            type="button"
            className="rounded-lg bg-white/10 px-2.5 py-1 text-xs hover:bg-white/20"
            onClick={() => setZoom("fit")}
          >
            <Maximize2 size={12} className="mr-1 inline" />
            Fit
          </button>
          <button
            type="button"
            className="rounded-lg bg-white/10 px-2.5 py-1 text-xs hover:bg-white/20"
            onClick={() => setZoom(1)}
          >
            <RotateCcw size={12} className="mr-1 inline" />
            100%
          </button>
          <button
            type="button"
            className="ml-2 rounded-lg bg-white/10 p-1.5 hover:bg-white/20"
            onClick={onClose}
            aria-label="Close viewer"
          >
            <X size={16} />
          </button>
        </div>
      </div>

      <div
        ref={stageRef}
        onWheel={onWheel}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        className={`relative flex-1 overflow-auto p-6 ${zoom === "fit" ? "flex items-center justify-center" : "cursor-grab active:cursor-grabbing"}`}
      >
        <img
          src={src}
          alt={alt}
          draggable={false}
          onLoad={(ev) => {
            const img = ev.currentTarget;
            setNatural({ w: img.naturalWidth, h: img.naturalHeight });
          }}
          style={
            zoom === "fit"
              ? { maxWidth: "100%", maxHeight: "100%", objectFit: "contain" }
              : {
                  width: natural
                    ? `${Math.round(natural.w * numericZoom)}px`
                    : `${Math.round(numericZoom * 100)}%`,
                  height: "auto",
                  maxWidth: "none",
                  margin: "0 auto",
                  display: "block",
                }
          }
          className="select-none rounded-md shadow-2xl"
        />
      </div>
    </div>
  );
}
