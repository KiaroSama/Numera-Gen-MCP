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

function getBasePrefix(): string {
  return document.documentElement.dataset.studioBase ?? "";
}

function readPinnedKeys(): Array<string> {
  try {
    const raw = window.localStorage.getItem(PIN_STORAGE_KEY);
    if (!raw) {
      return [];
    }
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) {
      return [];
    }
    return parsed.filter((item): item is string => typeof item === "string" && item.length > 0);
  } catch {
    return [];
  }
}

function writePinnedKeys(keys: Array<string>): void {
  try {
    window.localStorage.setItem(PIN_STORAGE_KEY, JSON.stringify(keys));
  } catch {
    // Ignore storage quota or private-mode restrictions.
  }
}

async function syncThemeCookie(url: string): Promise<void> {
  try {
    await window.fetch(url, { method: "GET", credentials: "same-origin", cache: "no-store" });
  } catch {
    // Ignore transient network interruption during theme sync.
  }
}

function applyTheme(next: "light" | "dark"): void {
  const root = document.documentElement;
  root.dataset.theme = next;
  const scheme = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  if (scheme) {
    scheme.content = next;
  }

  const toggle = document.querySelector<HTMLButtonElement>("#theme-toggle");
  if (toggle) {
    const upcoming = next === "light" ? "dark" : "light";
    toggle.dataset.nextTheme = upcoming;
    toggle.setAttribute("aria-label", `Switch to ${upcoming === "dark" ? "Dark" : "Light"} mode`);
    const span = toggle.querySelector("span");
    if (span) {
      span.textContent = upcoming === "dark" ? "Dark" : "Light";
    }
  }

  // Persist server-side cookie silently without full navigation.
  const base = getBasePrefix();
  const route = window.location.pathname.split("/").pop() || "home";
  const target = route === "action" ? "home" : route;
  const url = `${base}${target}?theme=${next}`;
  void syncThemeCookie(url);
}

function initThemeSweep(): void {
  const toggle = document.querySelector<HTMLButtonElement>("#theme-toggle");
  if (!toggle) {
    return;
  }

  toggle.addEventListener("click", (event) => {
    event.preventDefault();
    const current = document.documentElement.dataset.theme === "light" ? "light" : "dark";
    const next: "light" | "dark" = current === "light" ? "dark" : "light";
    // godverify.com direction: Dark->Light sweeps right-to-left; Light->Dark sweeps left-to-right.
    const dir = current === "dark" && next === "light" ? "rtl" : "ltr";
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const doc = document as DocumentWithTransition;

    if (reduced || typeof doc.startViewTransition !== "function") {
      applyTheme(next);
      return;
    }

    document.documentElement.dataset.themeSweep = dir;
    const crest = document.createElement("div");
    crest.className = "theme-sweep-crest";
    crest.dataset.dir = dir;
    document.body.append(crest);

    const transition = doc.startViewTransition(() => {
      applyTheme(next);
    });
    void transition.finished.finally(() => {
      delete document.documentElement.dataset.themeSweep;
      crest.remove();
    });
  });
}

function renderPinnedSection(pinned: Array<string>): void {
  const section = document.getElementById("pinned-section");
  const list = document.getElementById("pinned-list");
  if (!section || !list) {
    return;
  }

  const set = new Set(pinned);
  for (const btn of document.querySelectorAll<HTMLButtonElement>("[data-pin-key]")) {
    const key = btn.dataset.pinKey ?? "";
    const active = set.has(key);
    const parentLabel = btn.closest<HTMLElement>(".nav-row")?.dataset.navLabel ?? key;
    btn.classList.toggle("is-pinned", active);
    btn.setAttribute("aria-pressed", active ? "true" : "false");
    btn.setAttribute("aria-label", active ? `Unpin ${parentLabel}` : `Pin ${parentLabel}`);
    btn.title = active ? "Unpin from top" : "Pin to top";
  }

  list.replaceChildren();
  const orderedRows: Array<HTMLElement> = [];
  for (const key of pinned) {
    const row = document.querySelector<HTMLElement>(`.nav-row[data-nav-key="${CSS.escape(key)}"]`);
    if (row) {
      orderedRows.push(row);
    }
  }

  if (orderedRows.length === 0) {
    section.hidden = true;
    return;
  }

  section.hidden = false;
  for (const row of orderedRows) {
    const holder = document.createElement("div");
    holder.append(row.cloneNode(true));
    const clone = holder.querySelector<HTMLElement>(".nav-row");
    if (!clone) {
      continue;
    }
    clone.dataset.pinnedClone = "1";
    const clonePin = clone.querySelector<HTMLButtonElement>("[data-pin-key]");
    if (clonePin) {
      clonePin.addEventListener("click", () => {
        togglePin(clonePin.dataset.pinKey ?? "");
      });
    }
    list.append(clone);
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

  for (const btn of document.querySelectorAll<HTMLButtonElement>("[data-pin-key]")) {
    btn.addEventListener("click", () => {
      togglePin(btn.dataset.pinKey ?? "");
    });
  }

  const filter = document.querySelector<HTMLInputElement>("#rail-filter");
  if (!filter) {
    return;
  }
  filter.addEventListener("input", () => {
    const q = filter.value.trim().toLowerCase();
    for (const row of document.querySelectorAll<HTMLElement>("#rail-nav .nav-row")) {
      if (row.dataset.pinnedClone === "1") {
        continue;
      }
      const lbl = (row.dataset.navLabel ?? "").toLowerCase();
      const key = (row.dataset.navKey ?? "").toLowerCase();
      row.hidden = q.length > 0 && !lbl.includes(q) && !key.includes(q);
    }
  });
}

function initConnectionMonitor(): void {
  const pill = document.getElementById("conn-status");
  if (!pill) {
    return;
  }
  const label = pill.querySelector<HTMLElement>(".conn-text");
  const pingUrl = `${getBasePrefix()}ping`;

  const setState = (connected: boolean): void => {
    pill.dataset.state = connected ? "ok" : "connecting";
    if (label) {
      label.textContent = connected ? "Connected" : "Connecting...";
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

  window.setInterval(() => {
    void check();
  }, PING_INTERVAL_MS);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) {
      void check();
    }
  });
}

async function copyText(btn: HTMLButtonElement, value: string, original: string): Promise<void> {
  if (!navigator.clipboard || typeof navigator.clipboard.writeText !== "function") {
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
      if (!value) {
        return;
      }
      const labelTarget = btn.querySelector("span") ?? btn;
      const original = (labelTarget.textContent ?? "Copy").trim() || "Copy";
      void copyText(btn, value, original);
    });
  }
}

function initProviderSearch(): void {
  const input = document.querySelector<HTMLInputElement>("#provider-search-input");
  const grid = document.getElementById("provider-directory-grid");
  const empty = document.getElementById("provider-search-empty");
  const count = document.getElementById("provider-search-count");
  const clearBtn = document.getElementById("provider-search-clear");
  if (!input || !grid) {
    return;
  }
  const cards = Array.from(
    grid.querySelectorAll<HTMLElement>(".provider-card[data-provider-search]"),
  );
  const apply = (): void => {
    const q = input.value.trim().toLowerCase();
    // Per user spec: live filtering activates once at least 2 characters are typed.
    if (q.length < 2) {
      for (const card of cards) {
        card.hidden = false;
      }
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
      const hay = card.dataset.providerSearch ?? "";
      const match = hay.includes(q);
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
  if (clearBtn) {
    clearBtn.addEventListener("click", () => {
      input.value = "";
      apply();
      input.focus();
    });
  }
  if (input.value.trim().length >= 2) {
    apply();
  }
}

function initModals(): void {
  for (const trigger of document.querySelectorAll<HTMLButtonElement>("[data-open-compatible]")) {
    trigger.addEventListener("click", () => {
      const dialog = document.querySelector<HTMLDialogElement>("#compatible-modal");
      const select = document.querySelector<HTMLSelectElement>("#compat-type-select");
      const connInput = dialog?.querySelector<HTMLInputElement>('input[name="connection"]');
      const baseInput = dialog?.querySelector<HTMLInputElement>('input[name="base_url"]');
      const modelInput = dialog?.querySelector<HTMLInputElement>('input[name="models"]');
      const adapterSelect = dialog?.querySelector<HTMLSelectElement>('select[name="adapter"]');
      const kind = trigger.dataset.openCompatible;
      if (select && (kind === "openai-compatible" || kind === "anthropic-compatible")) {
        select.value = kind;
      }
      if (kind === "anthropic-compatible") {
        if (connInput) {
          connInput.placeholder = "my-anthropic-relay";
        }
        if (baseInput) {
          baseInput.placeholder = "https://gateway.example.com";
        }
        if (modelInput) {
          modelInput.placeholder = "claude-image-model";
        }
        if (adapterSelect) {
          adapterSelect.value = "openai-responses";
        }
      } else {
        if (connInput) {
          connInput.placeholder = "my-openai-relay";
        }
        if (baseInput) {
          baseInput.placeholder = "https://gateway.example.com/v1";
        }
        if (modelInput) {
          modelInput.placeholder = "gpt-image-2";
        }
        if (adapterSelect) {
          adapterSelect.value = "openai-images";
        }
      }
      if (dialog) {
        dialog.showModal();
      }
    });
  }

  for (const closer of document.querySelectorAll<HTMLButtonElement>("[data-close-modal]")) {
    closer.addEventListener("click", () => {
      const targetId = closer.dataset.closeModal ?? "";
      const dialog = targetId
        ? document.querySelector<HTMLDialogElement>(`#${CSS.escape(targetId)}`)
        : null;
      if (dialog) {
        dialog.close();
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
  if (!toggle) {
    return;
  }
  const sync = (): void => {
    const onlyMedia = toggle.checked;
    for (const row of document.querySelectorAll<HTMLElement>(".import-row")) {
      row.hidden = onlyMedia && row.dataset.isMedia !== "1";
    }
  };
  toggle.addEventListener("change", sync);
  sync();
}

function initLightbox(): void {
  const dialog = document.querySelector<HTMLDialogElement>("#zoom-lightbox");
  const stage = document.getElementById("zoom-stage");
  const img = document.querySelector<HTMLImageElement>("#zoom-img");
  const title = document.getElementById("zoom-title");
  const pct = document.getElementById("zoom-pct");
  if (!dialog || !stage || !img) {
    return;
  }

  let scale = 1;
  let panX = 0;
  let panY = 0;
  let dragging = false;
  let dragStartX = 0;
  let dragStartY = 0;

  const render = (): void => {
    img.style.transform = `translate(${panX}px, ${panY}px) scale(${scale})`;
    if (pct) {
      pct.textContent = `${Math.round(scale * 100)}%`;
    }
    stage.dataset.zoomed = scale > 1.05 ? "1" : "0";
  };

  const resetFit = (): void => {
    scale = 1;
    panX = 0;
    panY = 0;
    render();
  };

  const setZoom = (next: number): void => {
    scale = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(next * 100) / 100));
    if (scale <= 1) {
      panX = 0;
      panY = 0;
    }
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
        title.textContent = trigger.dataset.zoomAlt ?? "Preview";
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
        const rendered = Math.max(1, img.clientWidth);
        const nativeScale = img.naturalWidth > 0 ? img.naturalWidth / rendered : 2;
        setZoom(Math.max(1, nativeScale));
      } else {
        resetFit();
      }
    });
  }

  stage.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      const factor = event.deltaY < 0 ? 1.18 : 1 / 1.18;
      setZoom(scale * factor);
    },
    { passive: false },
  );

  img.addEventListener("dblclick", () => {
    if (scale > 1.1) {
      resetFit();
    } else {
      setZoom(2.25);
    }
  });

  stage.addEventListener("pointerdown", (event) => {
    if (scale <= 1) {
      return;
    }
    dragging = true;
    dragStartX = event.clientX - panX;
    dragStartY = event.clientY - panY;
    stage.setPointerCapture(event.pointerId);
  });

  stage.addEventListener("pointermove", (event) => {
    if (!dragging) {
      return;
    }
    panX = event.clientX - dragStartX;
    panY = event.clientY - dragStartY;
    render();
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
  if (!toggle) {
    return;
  }
  const apply = (collapsed: boolean): void => {
    if (collapsed) {
      document.documentElement.dataset.rail = "collapsed";
    } else {
      delete document.documentElement.dataset.rail;
    }
    toggle.setAttribute("aria-expanded", collapsed ? "false" : "true");
    const label = collapsed ? "Expand sidebar" : "Collapse sidebar";
    toggle.setAttribute("aria-label", label);
    toggle.title = label;
  };
  try {
    apply(window.localStorage.getItem(RAIL_STORAGE_KEY) === "collapsed");
  } catch {
    apply(false);
  }
  toggle.addEventListener("click", () => {
    const next = document.documentElement.dataset.rail !== "collapsed";
    apply(next);
    try {
      window.localStorage.setItem(RAIL_STORAGE_KEY, next ? "collapsed" : "expanded");
    } catch {
      // Ignore storage quota or private-mode restrictions.
    }
  });
}

function updateCheckGroupCount(group: string): void {
  const boxes = document.querySelectorAll<HTMLInputElement>(
    `input[type="checkbox"][data-check-item="${CSS.escape(group)}"]`,
  );
  let selected = 0;
  for (const box of boxes) {
    if (box.checked) {
      selected += 1;
    }
  }
  const counter = document.querySelector<HTMLElement>(`[data-check-count="${CSS.escape(group)}"]`);
  if (counter) {
    counter.textContent = `${selected} of ${boxes.length} selected`;
  }
}

function initCheckGroupControls(): void {
  const seen = new Set<string>();
  for (const box of document.querySelectorAll<HTMLInputElement>("input[data-check-item]")) {
    const group = box.dataset.checkItem ?? "";
    if (!group) {
      continue;
    }
    seen.add(group);
    box.addEventListener("change", () => updateCheckGroupCount(group));
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>(
    "[data-check-group][data-check-op]",
  )) {
    const group = btn.dataset.checkGroup ?? "";
    const op = btn.dataset.checkOp ?? "";
    if (!group) {
      continue;
    }
    btn.addEventListener("click", () => {
      const checked = op === "all";
      for (const box of document.querySelectorAll<HTMLInputElement>(
        `input[type="checkbox"][data-check-item="${CSS.escape(group)}"]`,
      )) {
        const row = box.closest<HTMLElement>("[hidden]");
        if (!row) {
          box.checked = checked;
        }
      }
      updateCheckGroupCount(group);
    });
  }
  for (const group of seen) {
    updateCheckGroupCount(group);
  }
}

function initHistoryBack(): void {
  for (const btn of document.querySelectorAll<HTMLButtonElement>("[data-history-back]")) {
    btn.addEventListener("click", () => {
      if (window.history.length > 1) {
        window.history.back();
        return;
      }
      const fallback = btn.dataset.fallbackHref ?? "connections";
      window.location.assign(fallback);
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
initConfirmForms();
initLightbox();
