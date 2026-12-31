"use client";

import { useCallback, useEffect, useState } from "react";
import { apiGet, apiPost, getStudioBase, setCsrfToken } from "@/lib/api";
import type { BootstrapData, ConnectionItem } from "@/lib/types";
import { ConnectionsView } from "@/views/ConnectionsView";
import { CreateView } from "@/views/CreateView";
import { HelpView } from "@/views/HelpView";
import { JobsView } from "@/views/JobsView";
import { LibraryView } from "@/views/LibraryView";
import { ModelsView } from "@/views/ModelsView";
import { HandoffView, RelayView, StorageView, ToolsView } from "@/views/OpsViews";
import { OverviewView } from "@/views/OverviewView";
import { ProvidersView } from "@/views/ProvidersView";
import { UsageView } from "@/views/UsageView";
import { AppShell } from "./AppShell";

function parseRouteFromLocation(): { route: string; query: URLSearchParams } {
  if (typeof window === "undefined") {
    return { route: "home", query: new URLSearchParams() };
  }
  const base = getStudioBase();
  const rel = window.location.pathname.startsWith(base)
    ? window.location.pathname.slice(base.length)
    : window.location.pathname.replace(/^\/+/, "");
  const clean = rel.replaceAll(/^\/+|\/+$/g, "") || "home";
  return { route: clean, query: new URLSearchParams(window.location.search) };
}

export function StudioApp() {
  const [loc, setLoc] = useState<{ route: string; query: URLSearchParams }>({
    route: "home",
    query: new URLSearchParams(),
  });
  const [bootstrap, setBootstrap] = useState<BootstrapData | null>(null);
  const [theme, setTheme] = useState<"dark" | "light">("dark");
  const [connected, setConnected] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);

  const updateConnections = useCallback((connections: Array<ConnectionItem>) => {
    setBootstrap((prev) => (prev ? { ...prev, connections } : prev));
  }, []);
  const navigate = useCallback((target: string) => {
    const base = getStudioBase();
    const [rawPath, rawSearch] = target.split("?");
    const clean = (rawPath || "home").replaceAll(/^\/+|\/+$/g, "");
    const nextUrl = `${base}${clean}${rawSearch ? `?${rawSearch}` : ""}`;
    window.history.pushState(null, "", nextUrl);
    setLoc({ route: clean, query: new URLSearchParams(rawSearch || "") });
  }, []);

  useEffect(() => {
    const syncTimer = window.setTimeout(() => setLoc(parseRouteFromLocation()), 0);
    const onPop = () => setLoc(parseRouteFromLocation());
    window.addEventListener("popstate", onPop);
    return () => {
      window.clearTimeout(syncTimer);
      window.removeEventListener("popstate", onPop);
    };
  }, []);

  useEffect(() => {
    apiGet<BootstrapData>("api/bootstrap")
      .then((data) => {
        setCsrfToken(data.csrf);
        setBootstrap(data);
        setTheme(data.theme);
        document.documentElement.setAttribute("data-theme", data.theme);
        setConnected(true);
      })
      .catch((error: unknown) => {
        setLoadError(error instanceof Error ? error.message : "Could not load Studio state.");
        setConnected(false);
      });
  }, []);

  useEffect(() => {
    let failures = 0;
    const timer = window.setInterval(() => {
      if (document.hidden) {
        return;
      }
      apiGet<{ ok: boolean }>("ping")
        .then(() => {
          failures = 0;
          setConnected(true);
        })
        .catch(() => {
          failures += 1;
          if (failures >= 2) {
            setConnected(false);
          }
        });
    }, 10_000);
    return () => window.clearInterval(timer);
  }, []);

  const toggleTheme = () => {
    const next: "dark" | "light" = theme === "dark" ? "light" : "dark";
    const dir = theme === "dark" && next === "light" ? "rtl" : "ltr";
    const apply = () => {
      setTheme(next);
      document.documentElement.setAttribute("data-theme", next);
      void apiPost("api/theme", { theme: next }).catch(() => {});
    };
    const doc = document as Document & {
      startViewTransition?: (callback: () => void) => { finished: Promise<void> };
    };
    if (
      window.matchMedia("(prefers-reduced-motion: reduce)").matches ||
      typeof doc.startViewTransition !== "function"
    ) {
      apply();
      return;
    }
    document.documentElement.dataset.themeSweep = dir;
    const crest = document.createElement("div");
    crest.className = "theme-sweep-crest";
    crest.dataset.dir = dir;
    document.body.append(crest);
    void doc.startViewTransition(apply).finished.finally(() => {
      delete document.documentElement.dataset.themeSweep;
      crest.remove();
    });
  };

  if (loadError) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-[var(--bg)] p-6 text-center">
        <div className="studio-card max-w-md space-y-3 p-6">
          <h1 className="text-lg font-semibold">Studio session unavailable</h1>
          <p className="text-xs text-[var(--fg-muted)]">{loadError}</p>
        </div>
      </div>
    );
  }

  if (!bootstrap) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-[var(--bg)] text-sm text-[var(--fg-muted)]">
        Loading Numera Gen Studio…
      </div>
    );
  }

  const root = loc.route.split("/")[0] || "home";
  const sub = loc.route.includes("/") ? loc.route.slice(loc.route.indexOf("/") + 1) : null;

  return (
    <AppShell
      route={loc.route}
      version={bootstrap.version}
      theme={theme}
      connected={connected}
      onNavigate={navigate}
      onToggleTheme={toggleTheme}
    >
      {root === "home" && <OverviewView data={bootstrap} onNavigate={navigate} />}
      {root === "create" && (
        <CreateView bootstrap={bootstrap} initialQuery={loc.query} onNavigate={navigate} />
      )}
      {root === "library" && <LibraryView />}
      {root === "providers" && <ProvidersView selectedId={sub} onNavigate={navigate} />}
      {root === "models" && (
        <ModelsView connections={bootstrap.connections} onNavigate={navigate} />
      )}
      {root === "connections" && (
        <ConnectionsView onConnections={updateConnections} onNavigate={navigate} />
      )}
      {root === "relay" && <RelayView />}
      {root === "usage" && <UsageView />}
      {root === "jobs" && <JobsView />}
      {root === "handoff" && <HandoffView />}
      {root === "storage" && <StorageView />}
      {root === "tools" && <ToolsView />}
      {root === "help" && <HelpView />}
    </AppShell>
  );
}
