"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { Maximize2, Minus, Plus, RotateCcw, X } from "lucide-react";

interface LightboxProps {
  src: string;
  alt: string;
  onClose: () => void;
}

const MIN_ZOOM = 0.25;
const MAX_ZOOM = 4;

export function Lightbox({ src, alt, onClose }: LightboxProps) {
  const [zoom, setZoom] = useState<number | "fit">("fit");
  const [pan, setPan] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const [dragging, setDragging] = useState(false);
  const dragRef = useRef<{ x: number; y: number; px: number; py: number } | null>(null);
  const viewportRef = useRef<HTMLDivElement>(null);

  const resetFit = useCallback(() => {
    setZoom("fit");
    setPan({ x: 0, y: 0 });
  }, []);

  const stepZoom = useCallback((delta: number) => {
    setZoom((z) => {
      const cur = z === "fit" ? 1 : z;
      return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Number((cur + delta).toFixed(2))));
    });
  }, []);

  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") {
        ev.stopPropagation();
        onClose();
      } else if (ev.key === "+" || ev.key === "=") {
        stepZoom(0.25);
      } else if (ev.key === "-") {
        stepZoom(-0.25);
      } else if (ev.key === "0") {
        resetFit();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose, resetFit, stepZoom]);

  useEffect(() => {
    const el = viewportRef.current;
    if (!el) {
      return;
    }
    const handleWheel = (ev: WheelEvent) => {
      ev.preventDefault();
      stepZoom(ev.deltaY < 0 ? 0.15 : -0.15);
    };
    el.addEventListener("wheel", handleWheel, { passive: false });
    return () => el.removeEventListener("wheel", handleWheel);
  }, [stepZoom]);

  const numericZoom = zoom === "fit" ? 1 : zoom;
  const pctLabel = zoom === "fit" ? "Fit" : `${Math.round(zoom * 100)}%`;

  const onPointerDown = (ev: React.PointerEvent<HTMLDivElement>) => {
    if (zoom === "fit") {
      return;
    }
    dragRef.current = { x: ev.clientX, y: ev.clientY, px: pan.x, py: pan.y };
    setDragging(true);
    ev.currentTarget.setPointerCapture(ev.pointerId);
  };

  const onPointerMove = (ev: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current) {
      return;
    }
    setPan({
      x: dragRef.current.px + (ev.clientX - dragRef.current.x),
      y: dragRef.current.py + (ev.clientY - dragRef.current.y),
    });
  };

  const onPointerUp = () => {
    dragRef.current = null;
    setDragging(false);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex flex-col bg-black/92 text-white"
      role="dialog"
      aria-modal="true"
      aria-label="Image viewer"
    >
      <div className="flex shrink-0 items-center justify-between gap-2 border-b border-white/10 px-4 py-2.5">
        <span className="truncate text-sm text-white/90">{alt}</span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            className="rounded-lg bg-white/10 px-2.5 py-1.5 text-xs hover:bg-white/20"
            onClick={() => stepZoom(-0.25)}
            aria-label="Zoom out"
          >
            <Minus size={14} />
          </button>
          <span className="min-w-[3.4rem] text-center text-xs font-medium tabular-nums">
            {pctLabel}
          </span>
          <button
            type="button"
            className="rounded-lg bg-white/10 px-2.5 py-1.5 text-xs hover:bg-white/20"
            onClick={() => stepZoom(0.25)}
            aria-label="Zoom in"
          >
            <Plus size={14} />
          </button>
          <button
            type="button"
            className="rounded-lg bg-white/10 px-2.5 py-1.5 text-xs hover:bg-white/20"
            onClick={resetFit}
          >
            <Maximize2 size={12} className="mr-1 inline" />
            Fit
          </button>
          <button
            type="button"
            className="rounded-lg bg-white/10 px-2.5 py-1.5 text-xs hover:bg-white/20"
            onClick={() => {
              setZoom(1);
              setPan({ x: 0, y: 0 });
            }}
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
        ref={viewportRef}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        className={`relative flex flex-1 items-center justify-center overflow-hidden p-6 select-none ${zoom === "fit" ? "cursor-zoom-in" : "cursor-grab active:cursor-grabbing"}`}
        onDoubleClick={() => {
          if (zoom === "fit") {
            setZoom(2);
          } else {
            resetFit();
          }
        }}
      >
        <img
          src={src}
          alt={alt}
          draggable={false}
          className="max-h-full max-w-full object-contain will-change-transform"
          style={{
            transform: `translate3d(${Math.round(pan.x)}px, ${Math.round(pan.y)}px, 0) scale(${numericZoom})`,
            transformOrigin: "center center",
            transition: dragging ? "none" : "transform 110ms cubic-bezier(0.22, 1, 0.36, 1)",
          }}
        />
      </div>
    </div>
  );
}
