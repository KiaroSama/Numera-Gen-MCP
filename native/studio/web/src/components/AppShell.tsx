"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  BarChart3,
  Boxes,
  FolderOpen,
  HardDrive,
  HelpCircle,
  Home,
  Image as ImageIcon,
  Menu,
  PanelLeft,
  Pin,
  Moon,
  Network,
  Plug,
  Search,
  Sparkles,
  Sun,
  Terminal,
  Waypoints,
  X,
} from "lucide-react";
import { apiUrl } from "@/lib/api";

interface NavItem {
  key: string;
  label: string;
  section: "Studio" | "Providers & Models" | "Usage & Ops";
  icon: React.ComponentType<{ size?: number; className?: string }>;
}

const NAV_ITEMS: Array<NavItem> = [
  { key: "home", label: "Overview", section: "Studio", icon: Home },
  { key: "create", label: "Create", section: "Studio", icon: Sparkles },
  { key: "library", label: "Library", section: "Studio", icon: ImageIcon },
  { key: "providers", label: "Providers", section: "Providers & Models", icon: Boxes },
  { key: "models", label: "Models", section: "Providers & Models", icon: Waypoints },
  { key: "connections", label: "Connections", section: "Providers & Models", icon: Plug },
  { key: "relay", label: "Proxy & Relay", section: "Providers & Models", icon: Network },
  { key: "usage", label: "Usage & Costs", section: "Usage & Ops", icon: BarChart3 },
  { key: "jobs", label: "Jobs & Logs", section: "Usage & Ops", icon: Activity },
  { key: "handoff", label: "Handoffs", section: "Usage & Ops", icon: FolderOpen },
  { key: "storage", label: "Storage", section: "Usage & Ops", icon: HardDrive },
  { key: "tools", label: "Tools", section: "Usage & Ops", icon: Terminal },
  { key: "help", label: "Help & Support", section: "Usage & Ops", icon: HelpCircle },
];

const TITLES: Record<string, string> = {
  home: "Overview",
  create: "Create",
  library: "Library",
  providers: "Providers",
  models: "Models",
  connections: "Connections",
  relay: "Proxy & Relay",
  usage: "Usage & Costs",
  jobs: "Jobs & Logs",
  handoff: "Handoffs",
  storage: "Storage",
  tools: "Tools",
  help: "Help & Support",
};

interface AppShellProps {
  route: string;
  version: string;
  theme: "dark" | "light";
  connected: boolean;
  onNavigate: (route: string) => void;
  onToggleTheme: () => void;
  children: React.ReactNode;
}

export function AppShell({
  route,
  version,
  theme,
  connected,
  onNavigate,
  onToggleTheme,
  children,
}: AppShellProps) {
  const [desktopFilter, setDesktopFilter] = useState("");
  const [mobileFilter, setMobileFilter] = useState("");
  const [closedGroups, setClosedGroups] = useState<Array<string>>([]);
  const [compact, setCompact] = useState(() => {
    try {
      return localStorage.getItem("numera.studio.compact") === "true";
    } catch {
      return false;
    }
  });
  const [pins, setPins] = useState<Array<string>>(() => {
    try {
      const saved: unknown = JSON.parse(localStorage.getItem("numera.studio.pins") ?? "[]");
      if (Array.isArray(saved)) {
        return NAV_ITEMS.flatMap((item) => (saved.includes(item.key) ? [item.key] : []));
      }
    } catch {
      /* Storage is optional. */
    }
    return [];
  });
  const pinnedItems = NAV_ITEMS.filter((item) => pins.includes(item.key));
  const [mobile, setMobile] = useState(false);
  const menuButton = useRef<HTMLButtonElement>(null);
  const menuSearch = useRef<HTMLInputElement>(null);
  const collapsed = compact && !mobile;
  const filter = mobile ? mobileFilter : collapsed ? "" : desktopFilter;
  const setFilter = mobile ? setMobileFilter : setDesktopFilter;
  const [mobileOpen, setMobileOpen] = useState(false);

  useEffect(() => {
    const mq = window.matchMedia("(width < 64rem)");
    const update = () => {
      setMobile(mq.matches);
      if (!mq.matches) {
        setMobileOpen(false);
      }
    };
    update();
    mq.addEventListener("change", update);
    return () => mq.removeEventListener("change", update);
  }, []);
  useEffect(() => {
    if (mobileOpen) {
      menuSearch.current?.focus();
    }
  }, [mobileOpen]);
  const closeMenu = () => {
    setMobileOpen(false);
    if (mobileOpen) {
      requestAnimationFrame(() => menuButton.current?.focus());
    }
  };
  const toggleCompact = () => {
    setCompact(!compact);
    try {
      localStorage.setItem("numera.studio.compact", String(!compact));
    } catch {
      /* Keep in memory. */
    }
  };
  const togglePin = (key: string) => {
    const next = pins.includes(key) ? pins.filter((k) => k !== key) : [...pins, key];
    setPins(next);
    try {
      localStorage.setItem("numera.studio.pins", JSON.stringify(next));
    } catch {
      /* Keep in memory. */
    }
  };

  const rootRoute = route.split("/")[0] || "home";
  const pageTitle = TITLES[rootRoute] ?? "Studio";

  const filtered = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) {
      return NAV_ITEMS;
    }
    return NAV_ITEMS.filter((item) => item.label.toLowerCase().includes(q));
  }, [filter]);

  const sections: Array<NavItem["section"]> = ["Studio", "Providers & Models", "Usage & Ops"];

  const go = (key: string) => {
    onNavigate(key);
    closeMenu();
  };

  return (
    <div className="flex min-h-screen bg-[var(--bg)] text-[var(--fg)]">
      {mobileOpen && (
        <div
          className="fixed inset-0 z-40 bg-black/50 lg:hidden"
          onClick={closeMenu}
          aria-hidden="true"
        />
      )}

      <aside
        id="studio-nav"
        inert={mobile && !mobileOpen}
        onKeyDown={(ev) => {
          if (ev.key === "Escape" && mobileOpen) {
            ev.preventDefault();
            closeMenu();
          }
        }}
        aria-label="Primary navigation"
        className={`fixed inset-y-0 left-0 z-50 flex max-w-full shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg-elev)] transition-transform duration-150 lg:sticky lg:top-0 lg:h-screen lg:translate-x-0 ${
          collapsed ? "w-16" : "w-60"
        } ${mobileOpen ? "translate-x-0" : "-translate-x-full"}`}
      >
        <div
          className={
            collapsed
              ? "flex justify-center py-3.5"
              : "flex items-center justify-between gap-2 px-3 py-3.5"
          }
        >
          {!collapsed && (
            <>
              <button
                type="button"
                onClick={() => go("home")}
                className="flex min-w-0 items-center gap-2.5 text-left"
              >
                <img
                  src={apiUrl("logo.png")}
                  alt="Numera Gen MCP logo"
                  width={36}
                  height={36}
                  className="h-9 w-9 shrink-0 rounded-full object-cover"
                />
                <span className="min-w-0">
                  <strong className="block leading-tight text-xl font-bold tracking-tight">
                    Numera <span className="text-[var(--accent)]">Gen</span>
                  </strong>
                  <small className="block truncate text-[11px] text-[var(--fg-soft)]">
                    Media Router Studio
                  </small>
                </span>
              </button>
              <button
                type="button"
                className="rounded-lg p-1 text-[var(--fg-soft)] hover:text-[var(--fg)] lg:hidden"
                onClick={closeMenu}
                aria-label="Close menu"
              >
                <X size={18} />
              </button>
            </>
          )}
          <button
            type="button"
            onClick={toggleCompact}
            className="hidden shrink-0 rounded-lg p-2 lg:flex"
            aria-expanded={!collapsed}
            aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
          >
            <PanelLeft size={18} />
          </button>
        </div>

        <div hidden={collapsed} className="px-3 pb-2.5">
          <div className="flex items-center gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-1.5">
            <Search size={13} className="shrink-0 text-[var(--fg-soft)]" />
            <input
              type="search"
              ref={menuSearch}
              value={filter}
              onChange={(ev) => setFilter(ev.target.value)}
              placeholder="Search menu…"
              aria-label="Filter navigation"
              className="min-w-0 w-full bg-transparent text-xs outline-none placeholder:text-[var(--fg-soft)]"
            />
          </div>
        </div>

        <nav className="min-h-0 flex-1 overflow-y-auto px-2.5 py-1" aria-label="Workspace">
          {pins.length > 0 && (
            <div className="mb-3 border-b border-[var(--border)] pb-2" aria-label="Pinned">
              {pinnedItems.map((item) => {
                const Icon = item.icon;
                return (
                  <div key={item.key} className="flex items-center">
                    <button
                      type="button"
                      className="flex min-w-0 flex-1 items-center gap-2 rounded-lg px-2.5 py-2 text-left text-sm hover:bg-[var(--bg-hover)]"
                      title={item.label}
                      aria-label={item.label}
                      onClick={() => go(item.key)}
                    >
                      <Icon size={15} className="shrink-0" />
                      {!collapsed && <span className="truncate">{item.label}</span>}
                    </button>
                    {!collapsed && (
                      <button
                        type="button"
                        className="p-2"
                        aria-label={`Unpin ${item.label} from top`}
                        onClick={() => {
                          togglePin(item.key);
                          menuSearch.current?.focus();
                        }}
                      >
                        <X size={14} />
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          )}
          {sections.map((section) => {
            const items = filtered.filter((i) => i.section === section);
            if (items.length === 0) {
              return null;
            }
            const groupKey = `${mobile ? "mobile" : "desktop"}-${section}`;
            const expanded = collapsed || filter.trim() !== "" || !closedGroups.includes(groupKey);
            return (
              <div key={section} className="mb-3">
                {!collapsed && (
                  <button
                    type="button"
                    aria-expanded={expanded}
                    disabled={Boolean(filter.trim())}
                    onClick={() =>
                      setClosedGroups((prev) =>
                        prev.includes(groupKey)
                          ? prev.filter((k) => k !== groupKey)
                          : [...prev, groupKey],
                      )
                    }
                    className="mb-1 flex w-full items-center justify-between px-2 py-1 text-xs font-medium text-[var(--fg-soft)]"
                  >
                    {section}
                    <span aria-hidden="true">{expanded ? "−" : "+"}</span>
                  </button>
                )}
                <div hidden={!expanded} className="space-y-0.5">
                  {items.map((item) => {
                    const Icon = item.icon;
                    const active = rootRoute === item.key;
                    return (
                      <div key={item.key} className="flex items-center">
                        <button
                          title={item.label}
                          aria-label={item.label}
                          type="button"
                          onClick={() => go(item.key)}
                          aria-current={active ? "page" : undefined}
                          className={`flex min-w-0 flex-1 items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[13px] font-medium transition ${
                            active
                              ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                              : "text-[var(--fg-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg)]"
                          }`}
                        >
                          <Icon size={15} className="shrink-0" />
                          {!collapsed && <span className="truncate">{item.label}</span>}
                        </button>
                        {!collapsed && (
                          <button
                            type="button"
                            className="rounded-lg p-2 text-[var(--fg-muted)] hover:bg-[var(--bg-hover)]"
                            aria-label={`${pins.includes(item.key) ? "Unpin" : "Pin"} ${item.label}`}
                            aria-pressed={pins.includes(item.key)}
                            onClick={() => togglePin(item.key)}
                          >
                            <Pin
                              size={14}
                              className={pins.includes(item.key) ? "fill-current" : ""}
                            />
                          </button>
                        )}
                      </div>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </nav>

        {!collapsed && (
          <footer className="flex items-center justify-between border-t border-[var(--border)] px-3.5 py-2.5">
            <div className="flex items-center gap-2 text-xs font-medium text-[var(--fg-muted)]">
              <span
                className={`h-2 w-2 rounded-full ${connected ? "bg-[var(--ok)]" : "bg-[var(--warn)]"}`}
                aria-hidden="true"
              />
              <span>Numera Gen</span>
            </div>
            <span className="mono rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--accent)]">
              v{version}
            </span>
          </footer>
        )}
      </aside>

      <div inert={mobileOpen} className="flex min-w-0 flex-1 flex-col">
        <header className="sticky top-0 z-30 flex items-center justify-between gap-3 border-b border-[var(--border)] bg-[var(--bg-elev)]/95 px-4 py-2.5 backdrop-blur-sm sm:px-6">
          <div className="flex min-w-0 items-center gap-2.5">
            <button
              type="button"
              ref={menuButton}
              aria-expanded={mobileOpen}
              aria-controls="studio-nav"
              className="shrink-0 rounded-lg p-1.5 lg:hidden"
              onClick={() => setMobileOpen(true)}
              aria-label="Open menu"
            >
              <Menu size={18} />
            </button>
            <h1 className="min-w-0 break-words text-lg sm:text-2xl font-bold tracking-tight">
              {pageTitle}
            </h1>
            <span
              role="status"
              aria-label={connected ? "Connected" : "Reconnecting"}
              className={`inline-flex shrink-0 items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
                connected
                  ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                  : "bg-[var(--warn-soft)] text-[var(--warn)]"
              }`}
            >
              <span
                className={`h-1.5 w-1.5 rounded-full ${connected ? "bg-[var(--ok)]" : "bg-[var(--warn)]"}`}
                aria-hidden="true"
              />
              <span className="hidden sm:inline">{connected ? "Connected" : "Reconnecting"}</span>
            </span>
          </div>

          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              onClick={onToggleTheme}
              aria-label={`Switch to ${theme === "dark" ? "Light" : "Dark"} mode`}
              className="btn !px-3 !py-1.5 !text-xs"
            >
              {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
              <span className="hidden sm:inline">{theme === "dark" ? "Light" : "Dark"}</span>
            </button>
          </div>
        </header>

        <main id="main" className="mx-auto w-full max-w-[1440px] flex-1 p-4 sm:p-6">
          {children}
        </main>
      </div>
    </div>
  );
}
