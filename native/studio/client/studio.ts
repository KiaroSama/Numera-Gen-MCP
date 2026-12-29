// Numera Gen Studio client: strict TypeScript, zero eval, zero innerHTML, CSP script-src 'self'.

interface ViewTransitionLike {
  finished: Promise<void>;
}

type DocumentWithTransition = Document & {
  startViewTransition?: (callback: () => void) => ViewTransitionLike;
};

const PIN_STORAGE_KEY = "numera.studio.pinned.v1";
const RAIL_STORAGE_KEY = "numera.studio.rail.v1";
const PING_INTERVAL_MS = 4000;

function qId(id: string): HTMLElement | null {
  return document.getElementById(id);
}
function isNode(t: EventTarget | null): t is Node {
  return Boolean(t && "nodeType" in t && typeof t.nodeType === "number");
}
function closestIn(root: ParentNode, t: EventTarget | null, sel: string): HTMLElement | null {
  return isNode(t)
    ? (Array.from(root.querySelectorAll<HTMLElement>(sel)).find((el) => el.contains(t)) ?? null)
    : null;
}
function getBasePrefix(): string {
  return document.documentElement.dataset.studioBase ?? "";
}
function storageGet(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}
function storageSet(key: string, value: string): void {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // Ignore storage quota or private-mode restrictions.
  }
}

function readPinnedKeys(): Array<string> {
  const raw = storageGet(PIN_STORAGE_KEY);
  if (!raw) {
    return [];
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    return Array.isArray(parsed)
      ? parsed.filter((item): item is string => typeof item === "string" && item.length > 0)
      : [];
  } catch {
    return [];
  }
}

function writePinnedKeys(keys: Array<string>): void {
  storageSet(PIN_STORAGE_KEY, JSON.stringify(keys));
}

async function syncThemeCookie(url: string): Promise<void> {
  try {
    await window.fetch(url, { method: "GET", credentials: "same-origin", cache: "no-store" });
  } catch {
    // Ignore transient network interruption during theme sync.
  }
}

function applyTheme(next: "light" | "dark"): void {
  document.documentElement.dataset.theme = next;
  const scheme = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  if (scheme) {
    scheme.content = next;
  }
  const toggle = document.querySelector<HTMLButtonElement>("#theme-toggle");
  if (toggle) {
    const upcoming = next === "light" ? "dark" : "light";
    const word = upcoming === "dark" ? "Dark" : "Light";
    toggle.dataset.nextTheme = upcoming;
    toggle.setAttribute("aria-label", `Switch to ${word} mode`);
    const span = toggle.querySelector("span");
    if (span) {
      span.textContent = word;
    }
  }
  const route = window.location.pathname.split("/").pop() || "home";
  void syncThemeCookie(`${getBasePrefix()}${route === "action" ? "home" : route}?theme=${next}`);
}

function initThemeSweep(): void {
  const toggle = document.querySelector<HTMLButtonElement>("#theme-toggle");
  toggle?.addEventListener("click", (event) => {
    event.preventDefault();
    const current = document.documentElement.dataset.theme === "light" ? "light" : "dark";
    const next: "light" | "dark" = current === "light" ? "dark" : "light";
    const dir = current === "dark" && next === "light" ? "rtl" : "ltr";
    const doc = document as DocumentWithTransition;
    if (
      window.matchMedia("(prefers-reduced-motion: reduce)").matches ||
      typeof doc.startViewTransition !== "function"
    ) {
      applyTheme(next);
      return;
    }
    document.documentElement.dataset.themeSweep = dir;
    const crest = document.createElement("div");
    crest.className = "theme-sweep-crest";
    crest.dataset.dir = dir;
    document.body.append(crest);
    void doc
      .startViewTransition(() => applyTheme(next))
      .finished.finally(() => {
        delete document.documentElement.dataset.themeSweep;
        crest.remove();
      });
  });
}

function renderPinnedSection(pinned: Array<string>): void {
  const section = qId("pinned-section");
  const list = qId("pinned-list");
  if (!section || !list) {
    return;
  }
  const set = new Set(pinned);
  for (const btn of document.querySelectorAll<HTMLButtonElement>("[data-pin-key]")) {
    const key = btn.dataset.pinKey ?? "";
    const active = set.has(key);
    const lbl = btn.closest<HTMLElement>(".nav-row")?.dataset.navLabel ?? key;
    btn.classList.toggle("is-pinned", active);
    btn.setAttribute("aria-pressed", String(active));
    btn.setAttribute("aria-label", active ? `Unpin ${lbl}` : `Pin ${lbl}`);
    btn.title = active ? "Unpin from top" : "Pin to top";
  }
  list.replaceChildren();
  const ordered = pinned.flatMap((k) => {
    const r = document.querySelector<HTMLElement>(`.nav-row[data-nav-key="${CSS.escape(k)}"]`);
    return r ? [r] : [];
  });
  section.hidden = ordered.length === 0;
  for (const row of ordered) {
    const holder = document.createElement("div");
    holder.append(row.cloneNode(true));
    const clone = holder.querySelector<HTMLElement>(".nav-row");
    if (clone) {
      clone.hidden = false;
      clone.dataset.pinnedClone = "1";
      list.append(clone);
    }
  }
}

let pinnedMemory: Array<string> = [];
let pinnedLoaded = false;

function getPinnedKeys(): Array<string> {
  if (!pinnedLoaded) {
    pinnedMemory = readPinnedKeys();
    pinnedLoaded = true;
  }
  return pinnedMemory;
}

function togglePin(key: string): void {
  if (!key) {
    return;
  }
  const current = getPinnedKeys();
  const next = current.includes(key) ? current.filter((k) => k !== key) : [...current, key];
  pinnedMemory = next;
  pinnedLoaded = true;
  writePinnedKeys(next);
  renderPinnedSection(next);
}

function isFocusableVisible(el: HTMLElement | null): el is HTMLElement {
  if (!el || !el.isConnected) {
    return false;
  }
  if (el.closest("[hidden]")) {
    return false;
  }
  return el.getClientRects().length > 0;
}

function initSidebar(): void {
  renderPinnedSection(getPinnedKeys());
  const mobileMq = window.matchMedia("(max-width: 820px)");
  const filter = document.querySelector<HTMLInputElement>("#rail-filter");

  const nav = qId("rail-nav");
  if (nav) {
    nav.addEventListener("click", (event) => {
      const btn = closestIn(nav, event.target, "[data-pin-key]");
      if (!btn) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      const key = btn.dataset.pinKey ?? "";
      togglePin(key);
      const orig = nav.querySelector<HTMLButtonElement>(
        `.nav-row:not([data-pinned-clone="1"]) [data-pin-key="${CSS.escape(key)}"]`,
      );
      const nextPin = nav.querySelector<HTMLButtonElement>("#pinned-list .nav-row [data-pin-key]");
      if (isFocusableVisible(btn)) {
        btn.focus();
      } else if (isFocusableVisible(orig)) {
        orig.focus();
      } else if (isFocusableVisible(nextPin)) {
        nextPin.focus();
      } else if (isFocusableVisible(filter)) {
        filter.focus();
      }
    });
  }
  filter?.addEventListener("input", () => {
    const compactDesktop =
      !mobileMq.matches && document.documentElement.dataset.rail === "collapsed";
    if (compactDesktop) {
      return;
    }
    const q = filter.value.trim().toLowerCase();
    for (const row of document.querySelectorAll<HTMLElement>("#rail-nav .nav-row")) {
      if (row.dataset.pinnedClone !== "1") {
        const hay = `${row.dataset.navLabel ?? ""} ${row.dataset.navKey ?? ""}`.toLowerCase();
        row.hidden = q.length > 0 && !hay.includes(q);
      }
    }
  });
}

function initConnectionMonitor(): void {
  const pill = qId("conn-status");
  if (!pill) {
    return;
  }
  const label = pill.querySelector<HTMLElement>(".conn-text");
  const pingUrl = `${getBasePrefix()}ping`;
  let navigating = false;
  let consecutiveFails = 0;
  window.addEventListener("beforeunload", () => {
    navigating = true;
  });
  window.addEventListener("pagehide", () => {
    navigating = true;
  });
  const setState = (ok: boolean): void => {
    pill.dataset.state = ok ? "ok" : "connecting";
    if (label) {
      label.textContent = ok ? "Connected" : "Connecting...";
    }
  };
  let inFlight = false;
  const check = async (): Promise<void> => {
    if (inFlight || document.hidden || navigating) {
      return;
    }
    inFlight = true;
    const ctrl = new AbortController();
    const timer = window.setTimeout(() => ctrl.abort(), 4000);
    try {
      const res = await window.fetch(pingUrl, {
        method: "GET",
        cache: "no-store",
        credentials: "same-origin",
        signal: ctrl.signal,
      });
      if (res.ok) {
        consecutiveFails = 0;
        setState(true);
      } else if (!navigating) {
        consecutiveFails += 1;
        if (consecutiveFails >= 2) {
          setState(false);
        }
      }
    } catch {
      if (!navigating) {
        consecutiveFails += 1;
        if (consecutiveFails >= 2) {
          setState(false);
        }
      }
    } finally {
      window.clearTimeout(timer);
      inFlight = false;
    }
  };
  window.setInterval(() => void check(), PING_INTERVAL_MS);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) {
      navigating = false;
      void check();
    }
  });
}

async function copyText(btn: HTMLButtonElement, value: string, original: string): Promise<void> {
  if (!navigator.clipboard?.writeText) {
    return;
  }
  const labelTarget = btn.querySelector("span") ?? btn;
  try {
    await navigator.clipboard.writeText(value);
    labelTarget.textContent = "Copied!";
    btn.dataset.copied = "1";
    window.setTimeout(() => {
      labelTarget.textContent = original;
      delete btn.dataset.copied;
    }, 1600);
  } catch {
    // Fallback ignored if clipboard denied.
  }
}

function initCopyButtons(): void {
  for (const btn of document.querySelectorAll<HTMLButtonElement>(".copy-btn[data-copy]")) {
    btn.addEventListener("click", () => {
      const value = btn.dataset.copy ?? "";
      if (value) {
        const el = btn.querySelector("span") ?? btn;
        void copyText(btn, value, el.textContent?.trim() || "Copy");
      }
    });
  }
}

function initProviderSearch(): void {
  const input = document.querySelector<HTMLInputElement>("#provider-search-input");
  const grid = qId("provider-directory-grid");
  const empty = qId("provider-search-empty");
  const count = qId("provider-search-count");
  if (!input || !grid) {
    return;
  }
  const cards = Array.from(
    grid.querySelectorAll<HTMLElement>(".provider-card[data-provider-search]"),
  );
  const apply = (): void => {
    const q = input.value.trim().toLowerCase();
    if (q.length < 2) {
      cards.forEach((c) => {
        c.hidden = false;
      });
      grid.hidden = false;
      if (empty) {
        empty.hidden = true;
      }
      if (count) {
        count.hidden = true;
      }
      return;
    }
    let shown = 0;
    for (const card of cards) {
      const match = (card.dataset.providerSearch ?? "").includes(q);
      card.hidden = !match;
      if (match) {
        shown += 1;
      }
    }
    grid.hidden = shown === 0;
    if (empty) {
      empty.hidden = shown > 0;
    }
    if (count) {
      count.hidden = false;
      count.textContent = shown === 1 ? "1 matching provider" : `${shown} matching providers`;
    }
  };
  input.addEventListener("input", apply);
  qId("provider-search-clear")?.addEventListener("click", () => {
    input.value = "";
    apply();
    input.focus();
  });
  if (input.value.trim().length >= 2) {
    apply();
  }
}

function initModals(): void {
  const compatDefaults = {
    "anthropic-compatible": [
      "my-anthropic-relay",
      "https://gateway.example.com",
      "claude-image-model",
      "openai-responses",
    ],
    "openai-compatible": [
      "my-openai-relay",
      "https://gateway.example.com/v1",
      "gpt-image-2",
      "openai-images",
    ],
  } as const;
  for (const trigger of document.querySelectorAll<HTMLButtonElement>("[data-open-compatible]")) {
    trigger.addEventListener("click", () => {
      const dialog = document.querySelector<HTMLDialogElement>("#compatible-modal");
      const select = document.querySelector<HTMLSelectElement>("#compat-type-select");
      const kind =
        trigger.dataset.openCompatible === "anthropic-compatible"
          ? "anthropic-compatible"
          : "openai-compatible";
      const [connPh, basePh, modelPh, adapterVal] = compatDefaults[kind];
      if (select) {
        select.value = kind;
      }
      const pairs: ReadonlyArray<[string, string]> = [
        ["connection", connPh],
        ["base_url", basePh],
        ["models", modelPh],
      ];
      for (const [name, ph] of pairs) {
        const el = dialog?.querySelector<HTMLInputElement>(`input[name="${name}"]`);
        if (el) {
          el.placeholder = ph;
        }
      }
      const adapterSelect = dialog?.querySelector<HTMLSelectElement>('select[name="adapter"]');
      if (adapterSelect) {
        adapterSelect.value = adapterVal;
      }
      dialog?.showModal();
    });
  }
  for (const closer of document.querySelectorAll<HTMLButtonElement>("[data-close-modal]")) {
    closer.addEventListener("click", () => {
      const targetId = closer.dataset.closeModal ?? "";
      if (targetId) {
        document.querySelector<HTMLDialogElement>(`#${CSS.escape(targetId)}`)?.close();
      }
    });
  }
  for (const dialog of document.querySelectorAll<HTMLDialogElement>(
    "dialog.modal, dialog.lightbox",
  )) {
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) {
        dialog.close();
      }
    });
  }
}

function initImportFilter(): void {
  const toggle = document.querySelector<HTMLInputElement>("#import-media-only");
  const search = document.querySelector<HTMLInputElement>("#import-model-search");
  const status = qId("import-filter-status");
  if (!toggle && !search) {
    return;
  }
  const sync = (): void => {
    const onlyMedia = toggle?.checked ?? false;
    const q = (search?.value ?? "").trim().toLowerCase();
    let shown = 0,
      total = 0;
    for (const row of document.querySelectorAll<HTMLElement>(".import-row")) {
      total += 1;
      const hay = row.dataset.importSearch ?? row.textContent?.toLowerCase() ?? "";
      row.hidden = (onlyMedia && row.dataset.isMedia !== "1") || (q.length > 0 && !hay.includes(q));
      if (!row.hidden) {
        shown += 1;
      }
    }
    if (status) {
      const hiddenCount = total - shown;
      status.textContent =
        onlyMedia && hiddenCount > 0 && !q
          ? `Showing ${shown} media of ${total} discovered (${hiddenCount} hidden). Uncheck "Media generation only" to see all.`
          : `Showing ${shown} of ${total} discovered.`;
    }
    if (qId("import-models-panel")) {
      updateCheckGroupCount("import-models");
    }
  };
  toggle?.addEventListener("change", sync);
  search?.addEventListener("input", sync);
  sync();
}

function initRailCollapse(): void {
  const toggle = document.querySelector<HTMLButtonElement>("#rail-toggle");
  const mobileToggle = document.querySelector<HTMLButtonElement>("#mobile-nav-toggle");
  const nav = qId("rail-nav");
  const mobileMq = window.matchMedia("(max-width: 820px)");
  let desktopCollapsed = storageGet(RAIL_STORAGE_KEY) === "collapsed";
  let savedDesktopGroups: Array<boolean> = [];
  let savedDesktopFilter = "";
  let focusedTipEl: HTMLElement | null = null;
  const tip = document.createElement("div");
  tip.className = "rail-floating-tip";
  tip.hidden = true;
  document.body.append(tip);

  const hideTip = (): void => {
    tip.hidden = true;
    focusedTipEl = null;
  };
  const showTip = (el: HTMLElement): void => {
    const text = el.getAttribute("title") ?? el.getAttribute("aria-label") ?? "";
    if (
      !text ||
      document.documentElement.dataset.rail !== "collapsed" ||
      mobileMq.matches ||
      !el.isConnected
    ) {
      hideTip();
      return;
    }
    const rect = el.getBoundingClientRect();
    if (rect.height === 0 || rect.bottom < 0 || rect.top > window.innerHeight) {
      hideTip();
      return;
    }
    focusedTipEl = el;
    tip.textContent = text;
    tip.style.left = `${Math.round(rect.right + 10)}px`;
    tip.style.top = `${Math.round(rect.top + rect.height / 2 - 14)}px`;
    tip.hidden = false;
  };
  if (nav) {
    const onShow = (event: Event): void => {
      const link = closestIn(nav, event.target, ".nav-link");
      if (link) {
        showTip(link);
      }
    };
    nav.addEventListener("pointerover", onShow);
    nav.addEventListener("focusin", onShow);
    nav.addEventListener("pointerout", hideTip);
    nav.addEventListener("focusout", hideTip);
    nav.addEventListener(
      "scroll",
      () => {
        if (focusedTipEl && document.activeElement === focusedTipEl) {
          showTip(focusedTipEl);
        } else {
          hideTip();
        }
      },
      { passive: true },
    );
  }
  const applyViewport = (): void => {
    const filter = document.querySelector<HTMLInputElement>("#rail-filter");
    const groups = Array.from(
      document.querySelectorAll<HTMLDetailsElement>("#rail-nav details.nav-group"),
    );
    if (mobileMq.matches) {
      delete document.documentElement.dataset.rail;
      hideTip();
      if (filter) {
        filter.dispatchEvent(new Event("input"));
      }
    } else if (desktopCollapsed) {
      groups.forEach((g) => {
        g.open = true;
      });
      document.querySelectorAll<HTMLElement>("#rail-nav .nav-row").forEach((r) => {
        r.hidden = false;
      });
      document.documentElement.dataset.rail = "collapsed";
    } else {
      delete document.documentElement.dataset.rail;
      hideTip();
      if (savedDesktopGroups.length === groups.length) {
        groups.forEach((g, i) => {
          g.open = savedDesktopGroups[i] ?? true;
        });
      }
      if (filter) {
        filter.value = savedDesktopFilter;
        filter.dispatchEvent(new Event("input"));
      }
    }
    if (toggle) {
      const label = desktopCollapsed ? "Expand sidebar" : "Collapse sidebar";
      toggle.setAttribute("aria-expanded", String(!desktopCollapsed));
      toggle.setAttribute("aria-label", label);
      toggle.title = label;
    }
  };
  const setDesktopCollapsed = (collapsed: boolean): void => {
    const filter = document.querySelector<HTMLInputElement>("#rail-filter");
    const groups = Array.from(
      document.querySelectorAll<HTMLDetailsElement>("#rail-nav details.nav-group"),
    );
    if (collapsed && !mobileMq.matches) {
      savedDesktopGroups = groups.map((g) => g.open);
      savedDesktopFilter = filter?.value ?? "";
    }
    desktopCollapsed = collapsed;
    applyViewport();
  };
  if (toggle) {
    if (desktopCollapsed) {
      const groups = Array.from(
        document.querySelectorAll<HTMLDetailsElement>("#rail-nav details.nav-group"),
      );
      savedDesktopGroups = groups.map(() => true);
    }
    applyViewport();
    toggle.addEventListener("click", () => {
      if (!mobileMq.matches) {
        const next = !desktopCollapsed;
        setDesktopCollapsed(next);
        storageSet(RAIL_STORAGE_KEY, next ? "collapsed" : "expanded");
      }
    });
  }
  if (mobileToggle) {
    const setMobileOpen = (open: boolean): void => {
      if (open) {
        document.documentElement.dataset.mobileNav = "open";
      } else {
        delete document.documentElement.dataset.mobileNav;
      }
      mobileToggle.setAttribute("aria-expanded", String(open));
      mobileToggle.setAttribute(
        "aria-label",
        open ? "Close navigation menu" : "Open navigation menu",
      );
    };
    mobileToggle.addEventListener("click", () => {
      setMobileOpen(document.documentElement.dataset.mobileNav !== "open");
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && document.documentElement.dataset.mobileNav === "open") {
        setMobileOpen(false);
        mobileToggle.focus();
      }
    });
    mobileMq.addEventListener("change", () => {
      hideTip();
      if (!mobileMq.matches && document.documentElement.dataset.mobileNav === "open") {
        setMobileOpen(false);
      }
      applyViewport();
    });
  }
}

initThemeSweep();
initRailCollapse();
initSidebar();
initConnectionMonitor();
initCopyButtons();
initProviderSearch();
initModals();
initImportFilter();
