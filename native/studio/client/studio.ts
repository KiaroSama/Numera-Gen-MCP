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
const MIN_ZOOM = 0.25;
const MAX_ZOOM = 8;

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

function togglePin(key: string): void {
  if (!key) {
    return;
  }
  const current = readPinnedKeys();
  const next = current.includes(key) ? current.filter((k) => k !== key) : [...current, key];
  writePinnedKeys(next);
  renderPinnedSection(next);
}

function initSidebar(): void {
  renderPinnedSection(readPinnedKeys());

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
      (btn.isConnected ? btn : orig)?.focus();
    });
  }
  const filter = document.querySelector<HTMLInputElement>("#rail-filter");
  filter?.addEventListener("input", () => {
    if (document.documentElement.dataset.rail === "collapsed") {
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
  const setState = (ok: boolean): void => {
    pill.dataset.state = ok ? "ok" : "connecting";
    if (label) {
      label.textContent = ok ? "Connected" : "Connecting...";
    }
  };
  let inFlight = false;
  const check = async (): Promise<void> => {
    if (inFlight || document.hidden) {
      return;
    }
    inFlight = true;
    const ctrl = new AbortController();
    const timer = window.setTimeout(() => ctrl.abort(), 2500);
    try {
      const res = await window.fetch(pingUrl, {
        method: "GET",
        cache: "no-store",
        credentials: "same-origin",
        signal: ctrl.signal,
      });
      setState(res.ok);
    } catch {
      setState(false);
    } finally {
      window.clearTimeout(timer);
      inFlight = false;
    }
  };
  window.setInterval(() => void check(), PING_INTERVAL_MS);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) {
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

function initLightbox(): void {
  const dialog = document.querySelector<HTMLDialogElement>("#zoom-lightbox");
  const stage = qId("zoom-stage");
  const img = document.querySelector<HTMLImageElement>("#zoom-img");
  const title = qId("zoom-title");
  const pct = qId("zoom-pct");
  if (!dialog || !stage || !img) {
    return;
  }
  let scale = 1,
    panX = 0,
    panY = 0,
    dragging = false,
    dragStartX = 0,
    dragStartY = 0;
  const render = (): void => {
    img.style.transform = `translate(${panX}px, ${panY}px) scale(${scale})`;
    if (pct) {
      pct.textContent = `${Math.round(scale * 100)}%`;
    }
    stage.dataset.zoomed = scale > 1.05 ? "1" : "0";
  };
  const setZoom = (next: number): void => {
    scale = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(next * 100) / 100));
    if (scale <= 1) {
      panX = 0;
      panY = 0;
    }
    render();
  };
  const resetFit = (): void => {
    scale = 1;
    panX = 0;
    panY = 0;
    render();
  };
  for (const trigger of document.querySelectorAll<HTMLElement>(".zoom-trigger[data-zoom-src]")) {
    trigger.addEventListener("click", () => {
      const src = trigger.dataset.zoomSrc ?? "";
      if (!src) {
        return;
      }
      img.src = src;
      img.alt = trigger.dataset.zoomAlt ?? "Preview";
      if (title) {
        title.textContent = img.alt;
      }
      resetFit();
      dialog.showModal();
    });
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>("[data-zoom-op]")) {
    btn.addEventListener("click", () => {
      const op = btn.dataset.zoomOp;
      if (op === "in") {
        setZoom(scale * 1.35);
      } else if (op === "out") {
        setZoom(scale / 1.35);
      } else if (op === "actual") {
        setZoom(Math.max(1, img.naturalWidth / Math.max(1, img.clientWidth) || 2));
      } else {
        resetFit();
      }
    });
  }
  stage.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      setZoom(scale * (event.deltaY < 0 ? 1.18 : 1 / 1.18));
    },
    { passive: false },
  );
  img.addEventListener("dblclick", () => (scale > 1.1 ? resetFit() : setZoom(2.25)));
  stage.addEventListener("pointerdown", (event) => {
    if (scale > 1) {
      dragging = true;
      dragStartX = event.clientX - panX;
      dragStartY = event.clientY - panY;
      stage.setPointerCapture(event.pointerId);
    }
  });
  stage.addEventListener("pointermove", (event) => {
    if (dragging) {
      panX = event.clientX - dragStartX;
      panY = event.clientY - dragStartY;
      render();
    }
  });
  const endDrag = (): void => {
    dragging = false;
  };
  stage.addEventListener("pointerup", endDrag);
  stage.addEventListener("pointercancel", endDrag);
}

function initDetailModelFilter(): void {
  const input = document.querySelector<HTMLInputElement>("#detail-model-filter");
  if (!input) {
    return;
  }
  input.addEventListener("input", () => {
    const q = input.value.trim().toLowerCase();
    for (const row of document.querySelectorAll<HTMLElement>("[data-model-search]")) {
      const hay = row.dataset.modelSearch ?? "";
      row.hidden = q.length > 0 && !hay.includes(q);
    }
  });
}

function initConfirmForms(): void {
  for (const form of document.querySelectorAll<HTMLFormElement>("form[data-confirm]")) {
    form.addEventListener("submit", (event) => {
      const msg = form.dataset.confirm ?? "Confirm this action?";
      if (!window.confirm(msg)) {
        event.preventDefault();
      }
    });
  }
}

function initRailCollapse(): void {
  const toggle = document.querySelector<HTMLButtonElement>("#rail-toggle");
  const mobileToggle = document.querySelector<HTMLButtonElement>("#mobile-nav-toggle");
  const nav = qId("rail-nav");
  let savedGroupState: Array<boolean> = [];
  let savedFilter = "";
  const tip = document.createElement("div");
  tip.className = "rail-floating-tip";
  tip.hidden = true;
  document.body.append(tip);

  const hideTip = (): void => {
    tip.hidden = true;
  };
  const showTip = (el: HTMLElement): void => {
    const text = el.getAttribute("title") ?? el.getAttribute("aria-label") ?? "";
    if (
      !text ||
      document.documentElement.dataset.rail !== "collapsed" ||
      window.innerWidth <= 820
    ) {
      hideTip();
      return;
    }
    const rect = el.getBoundingClientRect();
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
    nav.addEventListener("scroll", hideTip, { passive: true });
  }
  const applyDesktop = (collapsed: boolean): void => {
    const filter = document.querySelector<HTMLInputElement>("#rail-filter");
    const groups = Array.from(
      document.querySelectorAll<HTMLDetailsElement>("#rail-nav details.nav-group"),
    );
    if (collapsed) {
      savedGroupState = groups.map((g) => g.open);
      savedFilter = filter?.value ?? "";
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
      if (savedGroupState.length === groups.length) {
        groups.forEach((g, i) => {
          g.open = savedGroupState[i] ?? true;
        });
      }
      if (filter && savedFilter) {
        filter.value = savedFilter;
        filter.dispatchEvent(new Event("input"));
      }
    }
    if (toggle) {
      const label = collapsed ? "Expand sidebar" : "Collapse sidebar";
      toggle.setAttribute("aria-expanded", String(!collapsed));
      toggle.setAttribute("aria-label", label);
      toggle.title = label;
    }
  };
  if (toggle) {
    applyDesktop(storageGet(RAIL_STORAGE_KEY) === "collapsed");
    toggle.addEventListener("click", () => {
      if (window.innerWidth > 820) {
        const next = document.documentElement.dataset.rail !== "collapsed";
        applyDesktop(next);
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
    window.addEventListener("resize", () => {
      hideTip();
      if (window.innerWidth > 820 && document.documentElement.dataset.mobileNav === "open") {
        setMobileOpen(false);
      }
    });
  }
}

function wireSelectPicker(searchId: string, selectId: string): void {
  const input = document.querySelector<HTMLInputElement>(`#${CSS.escape(searchId)}`);
  const sel = document.querySelector<HTMLSelectElement>(`#${CSS.escape(selectId)}`);
  if (!input || !sel) {
    return;
  }
  input.addEventListener("input", () => {
    const q = input.value.trim().toLowerCase();
    let firstVisible: HTMLOptionElement | null = null;
    let selectedVisible = false;
    for (const opt of Array.from(sel.options)) {
      const show = !q || `${opt.textContent ?? ""} ${opt.value}`.toLowerCase().includes(q);
      opt.hidden = !show;
      if (show && !firstVisible) {
        firstVisible = opt;
      }
      if (show && opt.selected) {
        selectedVisible = true;
      }
    }
    if (!selectedVisible && firstVisible) {
      sel.value = firstVisible.value;
    }
  });
}

function initCreatePickers(): void {
  wireSelectPicker("create-conn-search", "create-conn-select");
  wireSelectPicker("create-model-search", "create-model-select");
}

function initCreatePromptValidation(): void {
  const form = document.querySelector<HTMLFormElement>("#create-compose-form");
  const prompt = document.querySelector<HTMLTextAreaElement>("#create-prompt");
  const err = qId("create-prompt-error");
  if (!form || !prompt || !err) {
    return;
  }
  prompt.addEventListener("input", () => {
    if (prompt.value.trim()) {
      err.hidden = true;
    }
  });
  form.addEventListener("submit", (event) => {
    if (prompt.required && !prompt.value.trim()) {
      event.preventDefault();
      err.hidden = false;
      prompt.focus();
    }
  });
}

function updateCheckGroupCount(group: string): void {
  const boxes = document.querySelectorAll<HTMLInputElement>(
    `input[type="checkbox"][data-check-item="${CSS.escape(group)}"]`,
  );
  const selected = Array.from(boxes).filter((b) => b.checked).length;
  const counter = document.querySelector<HTMLElement>(`[data-check-count="${CSS.escape(group)}"]`);
  if (counter) {
    counter.textContent = `${selected} of ${boxes.length} selected`;
  }
}

function initCheckGroupControls(): void {
  const seen = new Set<string>();
  for (const box of document.querySelectorAll<HTMLInputElement>("input[data-check-item]")) {
    const group = box.dataset.checkItem ?? "";
    if (group) {
      seen.add(group);
      box.addEventListener("change", () => updateCheckGroupCount(group));
    }
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>(
    "[data-check-group][data-check-op]",
  )) {
    const group = btn.dataset.checkGroup ?? "";
    if (!group) {
      continue;
    }
    btn.addEventListener("click", () => {
      const checked = btn.dataset.checkOp === "all";
      for (const box of document.querySelectorAll<HTMLInputElement>(
        `input[type="checkbox"][data-check-item="${CSS.escape(group)}"]`,
      )) {
        if (!box.closest("[hidden]")) {
          box.checked = checked;
        }
      }
      updateCheckGroupCount(group);
    });
  }
  seen.forEach(updateCheckGroupCount);
}

function initHistoryBack(): void {
  for (const btn of document.querySelectorAll<HTMLButtonElement>("[data-history-back]")) {
    btn.addEventListener("click", () => {
      if (window.history.length > 1) {
        window.history.back();
      } else {
        window.location.assign(btn.dataset.fallbackHref ?? "connections");
      }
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
initCheckGroupControls();
initHistoryBack();
initDetailModelFilter();
initCreatePickers();
initCreatePromptValidation();
initConfirmForms();
initLightbox();
