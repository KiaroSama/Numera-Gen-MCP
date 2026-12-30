"use client";

import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, Search, X } from "lucide-react";
import { nextOption } from "@/lib/modelSelection";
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
  const [activeIdx, setActiveIdx] = useState(-1);
  const triggerRef = useRef<HTMLButtonElement>(null);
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

  const close = (restoreFocus = false) => {
    setOpen(false);
    setQuery("");
    setActiveIdx(-1);
    if (restoreFocus) {
      triggerRef.current?.focus();
    }
  };

  const show = (index = -1) => {
    setActiveIdx(index);
    setOpen(true);
  };

  const activeId = open && filtered[activeIdx] ? `${listboxId}-${activeIdx}` : undefined;
  useEffect(() => {
    if (!open) {
      return;
    }
    inputRef.current?.focus();
    const dismiss = (ev: PointerEvent) => {
      if (rootRef.current && !ev.composedPath().includes(rootRef.current)) {
        close();
      }
    };
    document.addEventListener("pointerdown", dismiss);
    return () => document.removeEventListener("pointerdown", dismiss);
  }, [open]);

  useEffect(() => {
    if (activeId) {
      document.getElementById(activeId)?.scrollIntoView({ block: "nearest" });
    }
  }, [activeId]);

  const commit = (val: string) => {
    onChange(val);
    close(true);
  };

  const handleKeyDown = (ev: React.KeyboardEvent) => {
    if (ev.nativeEvent.isComposing) {
      return;
    }
    if (ev.key === "Escape") {
      ev.preventDefault();
      ev.stopPropagation();
      close(true);
    } else if (ev.target === inputRef.current) {
      const n = filtered.length;
      if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
        ev.preventDefault();
        setActiveIdx(nextOption(activeIdx, n, ev.key === "ArrowDown"));
      } else if (ev.key === "Enter") {
        ev.preventDefault();
        const target =
          filtered[activeIdx] ?? filtered.find((item) => item.value === value) ?? filtered[0];
        if (target) {
          commit(target.value);
        }
      }
    }
  };

  return (
    <div
      ref={rootRef}
      className="relative min-w-0"
      onBlur={(ev) => {
        if (open && ev.relatedTarget && !ev.currentTarget.contains(ev.relatedTarget)) {
          close();
        }
      }}
    >
      <label
        htmlFor={`${listboxId}-trigger`}
        className="mb-1.5 block text-xs font-medium text-[var(--fg-muted)]"
      >
        {label}
      </label>
      <button
        type="button"
        ref={triggerRef}
        id={`${listboxId}-trigger`}
        aria-label={`${label}, ${selected?.label ?? placeholder}`}
        disabled={disabled}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? listboxId : undefined}
        onKeyDown={(ev) => {
          if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
            ev.preventDefault();
            show(ev.key === "ArrowUp" ? options.length - 1 : 0);
          }
        }}
        onClick={() => (open ? close() : show())}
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
          className="absolute left-0 right-0 z-50 mt-1.5 min-w-0 overflow-hidden rounded-xl border border-[var(--border-strong)] bg-[var(--bg-elev)] shadow-[var(--shadow)]"
          onKeyDown={handleKeyDown}
        >
          <div className="flex items-center gap-2 border-b border-[var(--border)] px-3 py-2">
            <Search size={14} className="shrink-0 text-[var(--fg-soft)]" />
            <input
              ref={inputRef}
              role="combobox"
              aria-expanded="true"
              aria-controls={listboxId}
              aria-autocomplete="list"
              aria-activedescendant={activeId}
              type="text"
              value={query}
              onChange={(ev) => {
                setQuery(ev.target.value);
                setActiveIdx(0);
              }}
              placeholder={searchPlaceholder}
              aria-label={`Search ${label}`}
              className="min-w-0 w-full bg-transparent text-sm text-[var(--fg)] outline-none placeholder:text-[var(--fg-soft)]"
            />
            {query && (
              <button
                type="button"
                aria-label="Clear search"
                onClick={() => {
                  setQuery("");
                  setActiveIdx(-1);
                  inputRef.current?.focus();
                }}
                className="rounded p-0.5 text-[var(--fg-soft)] hover:text-[var(--fg)]"
              >
                <X size={13} />
              </button>
            )}
          </div>

          <ul
            id={listboxId}
            role="listbox"
            aria-label={label}
            className="max-h-72 overflow-y-auto p-1.5"
          >
            {filtered.length === 0 ? (
              <li
                role="presentation"
                className="break-all px-3 py-6 text-center text-xs text-[var(--fg-soft)]"
              >
                No matches for “{query}”.
              </li>
            ) : (
              filtered.map((opt, idx) => {
                const isSelected = opt.value === value;
                const isActive = idx === activeIdx;
                return (
                  <li key={opt.value} role="presentation">
                    <button
                      type="button"
                      role="option"
                      aria-selected={isSelected}
                      id={`${listboxId}-${idx}`}
                      tabIndex={-1}
                      onPointerMove={() => {
                        if (!isActive) {
                          setActiveIdx(idx);
                        }
                      }}
                      onClick={() => commit(opt.value)}
                      className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition ${
                        isActive
                          ? "bg-[var(--bg-hover)] text-[var(--fg)]"
                          : "text-[var(--fg)] hover:bg-[var(--bg-hover)]"
                      }`}
                    >
                      <ProviderIcon icon={opt.icon} providerId={opt.providerId} size={22} alt="" />
                      <span className="min-w-0 flex-1">
                        <span className="block [overflow-wrap:anywhere] text-sm font-medium">
                          {opt.label}
                        </span>
                        {opt.subtitle && (
                          <span className="block [overflow-wrap:anywhere] text-xs text-[var(--fg-soft)]">
                            {opt.subtitle}
                          </span>
                        )}
                      </span>
                      {opt.badge && (
                        <span className="max-w-[40%] [overflow-wrap:anywhere] rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--accent)]">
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
