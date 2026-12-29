"use client";

import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, Search, X } from "lucide-react";
import type { IconMeta } from "@/lib/types";
import { ProviderIcon } from "./ProviderIcon";

export interface ComboOption {
  value: string;
  label: string;
  subtitle?: string;
  badge?: string;
  icon?: IconMeta;
  providerId?: string;
}

interface SearchableComboboxProps {
  label: string;
  value: string;
  options: Array<ComboOption>;
  placeholder?: string;
  searchPlaceholder?: string;
  onChange: (value: string) => void;
  disabled?: boolean;
}

export function SearchableCombobox({
  label,
  value,
  options,
  placeholder = "Select an option",
  searchPlaceholder = "Search…",
  onChange,
  disabled = false,
}: SearchableComboboxProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIdx, setActiveIdx] = useState(0);
  const rootRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const listboxId = useId();

  const selected = useMemo(
    () => options.find((opt) => opt.value === value) ?? null,
    [options, value],
  );

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) {
      return options;
    }
    return options.filter(
      (opt) =>
        opt.label.toLowerCase().includes(needle) ||
        opt.value.toLowerCase().includes(needle) ||
        (opt.subtitle?.toLowerCase().includes(needle) ?? false) ||
        (opt.providerId?.toLowerCase().includes(needle) ?? false),
    );
  }, [options, query]);

  useEffect(() => {
    if (!open) {
      return;
    }
    const focusTimer = window.setTimeout(() => {
      setActiveIdx(0);
      inputRef.current?.focus();
    }, 0);
    const onDocClick = (ev: MouseEvent) => {
      if (rootRef.current && !ev.composedPath().includes(rootRef.current)) {
        setOpen(false);
        setQuery("");
      }
    };
    document.addEventListener("mousedown", onDocClick);
    return () => {
      window.clearTimeout(focusTimer);
      document.removeEventListener("mousedown", onDocClick);
    };
  }, [open]);

  const commit = (val: string) => {
    onChange(val);
    setOpen(false);
    setQuery("");
  };

  const handleKeyDown = (ev: React.KeyboardEvent) => {
    if (ev.key === "Escape") {
      ev.preventDefault();
      setOpen(false);
      setQuery("");
      return;
    }
    if (ev.key === "ArrowDown") {
      ev.preventDefault();
      setActiveIdx((i) => Math.min(filtered.length - 1, i + 1));
    } else if (ev.key === "ArrowUp") {
      ev.preventDefault();
      setActiveIdx((i) => Math.max(0, i - 1));
    } else if (ev.key === "Enter" && filtered[activeIdx]) {
      ev.preventDefault();
      commit(filtered[activeIdx].value);
    }
  };

  return (
    <div ref={rootRef} className="relative min-w-0">
      <label className="mb-1.5 block text-xs font-medium text-[var(--fg-muted)]">{label}</label>
      <button
        type="button"
        disabled={disabled}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listboxId}
        onClick={() => setOpen((prev) => !prev)}
        className="flex w-full items-center justify-between gap-2.5 rounded-[0.625rem] border border-[var(--border)] bg-[var(--bg-input)] px-3 py-2 text-left text-sm text-[var(--fg)] transition hover:border-[var(--border-strong)] disabled:opacity-50"
      >
        <span className="flex min-w-0 items-center gap-2.5">
          {selected && (
            <ProviderIcon icon={selected.icon} providerId={selected.providerId} size={20} alt="" />
          )}
          <span className="min-w-0">
            <span className="block truncate font-medium">
              {selected ? selected.label : placeholder}
            </span>
            {selected?.subtitle && (
              <span className="block truncate text-xs text-[var(--fg-soft)]">
                {selected.subtitle}
              </span>
            )}
          </span>
        </span>
        <ChevronDown
          size={16}
          className={`shrink-0 text-[var(--fg-soft)] transition-transform ${open ? "rotate-180" : ""}`}
        />
      </button>

      {open && (
        <div
          className="absolute left-0 right-0 z-50 mt-1.5 min-w-[260px] overflow-hidden rounded-xl border border-[var(--border-strong)] bg-[var(--bg-elev)] shadow-[var(--shadow)]"
          onKeyDown={handleKeyDown}
        >
          <div className="flex items-center gap-2 border-b border-[var(--border)] px-3 py-2">
            <Search size={14} className="shrink-0 text-[var(--fg-soft)]" />
            <input
              ref={inputRef}
              type="text"
              value={query}
              onChange={(ev) => {
                setQuery(ev.target.value);
                setActiveIdx(0);
              }}
              placeholder={searchPlaceholder}
              aria-label={`Search ${label}`}
              className="w-full bg-transparent text-sm text-[var(--fg)] outline-none placeholder:text-[var(--fg-soft)]"
            />
            {query && (
              <button
                type="button"
                aria-label="Clear search"
                onClick={() => setQuery("")}
                className="rounded p-0.5 text-[var(--fg-soft)] hover:text-[var(--fg)]"
              >
                <X size={13} />
              </button>
            )}
          </div>

          <ul id={listboxId} role="listbox" className="max-h-72 overflow-y-auto p-1.5">
            {filtered.length === 0 ? (
              <li className="px-3 py-6 text-center text-xs text-[var(--fg-soft)]">
                No matches for “{query}”.
              </li>
            ) : (
              filtered.map((opt, idx) => {
                const isSelected = opt.value === value;
                const isActive = idx === activeIdx;
                return (
                  <li key={opt.value} role="option" aria-selected={isSelected}>
                    <button
                      type="button"
                      onMouseEnter={() => setActiveIdx(idx)}
                      onClick={() => commit(opt.value)}
                      className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition ${
                        isActive
                          ? "bg-[var(--bg-hover)] text-[var(--fg)]"
                          : "text-[var(--fg)] hover:bg-[var(--bg-hover)]"
                      }`}
                    >
                      <ProviderIcon icon={opt.icon} providerId={opt.providerId} size={22} alt="" />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-sm font-medium">{opt.label}</span>
                        {opt.subtitle && (
                          <span className="block truncate text-xs text-[var(--fg-soft)]">
                            {opt.subtitle}
                          </span>
                        )}
                      </span>
                      {opt.badge && (
                        <span className="shrink-0 rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--accent)]">
                          {opt.badge}
                        </span>
                      )}
                      {isSelected && <Check size={15} className="shrink-0 text-[var(--accent)]" />}
                    </button>
                  </li>
                );
              })
            )}
          </ul>
        </div>
      )}
    </div>
  );
}
