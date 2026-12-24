// Numera Gen Studio client: strict TypeScript, zero eval, zero innerHTML, CSP script-src 'self'.

                              
                          
 

                                          
                                                                     
  

const PIN_STORAGE_KEY = "numera.studio.pinned.v1";
const PING_INTERVAL_MS = 4000;
const MIN_ZOOM = 0.25;
const MAX_ZOOM = 8;

function getBasePrefix()         {
  return document.documentElement.dataset.studioBase ?? "";
}

function readPinnedKeys()                {
  try {
    const raw = window.localStorage.getItem(PIN_STORAGE_KEY);
    if (!raw) {
      return [];
    }
    const parsed          = JSON.parse(raw);
    if (!Array.isArray(parsed)) {
      return [];
    }
    return parsed.filter((item)                 => typeof item === "string" && item.length > 0);
  } catch {
    return [];
  }
}

function writePinnedKeys(keys               )       {
  try {
    window.localStorage.setItem(PIN_STORAGE_KEY, JSON.stringify(keys));
  } catch {
    // Ignore storage quota or private-mode restrictions.
  }
}

async function syncThemeCookie(url        )                {
  try {
    await window.fetch(url, { method: "GET", credentials: "same-origin", cache: "no-store" });
  } catch {
    // Ignore transient network interruption during theme sync.
  }
}

function applyTheme(next                  )       {
  const root = document.documentElement;
  root.dataset.theme = next;
  const scheme = document.querySelector                 ('meta[name="color-scheme"]');
  if (scheme) {
    scheme.content = next;
  }

  const toggle = document.querySelector                   ("#theme-toggle");
  if (toggle) {
    const upcoming = next === "light" ? "dark" : "light";
    toggle.dataset.nextTheme = upcoming;
    const baseHref = toggle.getAttribute("href")?.split("?")[0] ?? "home";
    toggle.href = `${baseHref}?theme=${upcoming}`;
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

function initThemeSweep()       {
  const toggle = document.querySelector                   ("#theme-toggle");
  if (!toggle) {
    return;
  }

  toggle.addEventListener("click", (event) => {
    event.preventDefault();
    const current = document.documentElement.dataset.theme === "light" ? "light" : "dark";
    const next                   = current === "light" ? "dark" : "light";
    // godverify.com direction: Dark->Light sweeps right-to-left; Light->Dark sweeps left-to-right.
    const dir = current === "dark" && next === "light" ? "rtl" : "ltr";
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const doc = document                          ;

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

function renderPinnedSection(pinned               )       {
  const section = document.getElementById("pinned-section");
  const list = document.getElementById("pinned-list");
  if (!section || !list) {
    return;
  }

  const set = new Set(pinned);
  for (const btn of document.querySelectorAll                   ("[data-pin-key]")) {
    const key = btn.dataset.pinKey ?? "";
    const active = set.has(key);
    btn.classList.toggle("is-pinned", active);
    btn.setAttribute("aria-pressed", active ? "true" : "false");
    btn.title = active ? "Unpin from top" : "Pin to top";
  }

  list.replaceChildren();
  const orderedRows                     = [];
  for (const key of pinned) {
    const row = document.querySelector             (`.nav-row[data-nav-key="${CSS.escape(key)}"]`);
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
    const clone = holder.querySelector             (".nav-row");
    if (!clone) {
      continue;
    }
    clone.dataset.pinnedClone = "1";
    const clonePin = clone.querySelector                   ("[data-pin-key]");
    if (clonePin) {
      clonePin.addEventListener("click", () => {
        togglePin(clonePin.dataset.pinKey ?? "");
      });
    }
    list.append(clone);
  }
}

function togglePin(key        )       {
  if (!key) {
    return;
  }
  const current = readPinnedKeys();
  const next = current.includes(key) ? current.filter((k) => k !== key) : [...current, key];
  writePinnedKeys(next);
  renderPinnedSection(next);
}

function initSidebar()       {
  renderPinnedSection(readPinnedKeys());

  for (const btn of document.querySelectorAll                   ("[data-pin-key]")) {
    btn.addEventListener("click", () => {
      togglePin(btn.dataset.pinKey ?? "");
    });
  }

  const filter = document.querySelector                  ("#rail-filter");
  if (!filter) {
    return;
  }
  filter.addEventListener("input", () => {
    const q = filter.value.trim().toLowerCase();
    for (const row of document.querySelectorAll             ("#rail-nav .nav-row")) {
      if (row.dataset.pinnedClone === "1") {
        continue;
      }
      const lbl = (row.dataset.navLabel ?? "").toLowerCase();
      const key = (row.dataset.navKey ?? "").toLowerCase();
      row.hidden = q.length > 0 && !lbl.includes(q) && !key.includes(q);
    }
  });
}

function initConnectionMonitor()       {
  const pill = document.getElementById("conn-status");
  if (!pill) {
    return;
  }
  const label = pill.querySelector             (".conn-text");
  const pingUrl = `${getBasePrefix()}ping`;

  const setState = (connected         )       => {
    pill.dataset.state = connected ? "ok" : "connecting";
    if (label) {
      label.textContent = connected ? "Connected" : "Connecting...";
    }
  };

  let inFlight = false;
  const check = async ()                => {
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

async function copyText(btn                   , value        , original        )                {
  if (!navigator.clipboard || typeof navigator.clipboard.writeText !== "function") {
    return;
  }
  try {
    await navigator.clipboard.writeText(value);
    btn.textContent = "Copied!";
    btn.dataset.copied = "1";
    window.setTimeout(() => {
      btn.textContent = original;
      delete btn.dataset.copied;
    }, 1600);
  } catch {
    // Fallback ignored if clipboard denied.
  }
}

function initCopyButtons()       {
  for (const btn of document.querySelectorAll                   (".copy-btn[data-copy]")) {
    btn.addEventListener("click", () => {
      const value = btn.dataset.copy ?? "";
      if (!value) {
        return;
      }
      const original = btn.textContent ?? "Copy";
      void copyText(btn, value, original);
    });
  }
}

function initModals()       {
  for (const trigger of document.querySelectorAll                   ("[data-open-compatible]")) {
    trigger.addEventListener("click", () => {
      const dialog = document.querySelector                   ("#compatible-modal");
      const select = document.querySelector                   ("#compat-type-select");
      const kind = trigger.dataset.openCompatible;
      if (select && (kind === "openai-compatible" || kind === "anthropic-compatible")) {
        select.value = kind;
      }
      if (dialog) {
        dialog.showModal();
      }
    });
  }

  for (const closer of document.querySelectorAll                   ("[data-close-modal]")) {
    closer.addEventListener("click", () => {
      const targetId = closer.dataset.closeModal ?? "";
      const dialog = targetId
        ? document.querySelector                   (`#${CSS.escape(targetId)}`)
        : null;
      if (dialog) {
        dialog.close();
      }
    });
  }

  for (const dialog of document.querySelectorAll                   (
    "dialog.modal, dialog.lightbox",
  )) {
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) {
        dialog.close();
      }
    });
  }
}

function initImportFilter()       {
  const toggle = document.querySelector                  ("#import-media-only");
  if (!toggle) {
    return;
  }
  const sync = ()       => {
    const onlyMedia = toggle.checked;
    for (const row of document.querySelectorAll             (".import-row")) {
      row.hidden = onlyMedia && row.dataset.isMedia !== "1";
    }
  };
  toggle.addEventListener("change", sync);
  sync();
}

function initLightbox()       {
  const dialog = document.querySelector                   ("#zoom-lightbox");
  const stage = document.getElementById("zoom-stage");
  const img = document.querySelector                  ("#zoom-img");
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

  const render = ()       => {
    img.style.transform = `translate(${panX}px, ${panY}px) scale(${scale})`;
    if (pct) {
      pct.textContent = `${Math.round(scale * 100)}%`;
    }
    stage.dataset.zoomed = scale > 1.05 ? "1" : "0";
  };

  const resetFit = ()       => {
    scale = 1;
    panX = 0;
    panY = 0;
    render();
  };

  const setZoom = (next        )       => {
    scale = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(next * 100) / 100));
    if (scale <= 1) {
      panX = 0;
      panY = 0;
    }
    render();
  };

  for (const trigger of document.querySelectorAll             (".zoom-trigger[data-zoom-src]")) {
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

  for (const btn of document.querySelectorAll                   ("[data-zoom-op]")) {
    btn.addEventListener("click", () => {
      const op = btn.dataset.zoomOp;
      if (op === "in") {
        setZoom(scale * 1.35);
      } else if (op === "out") {
        setZoom(scale / 1.35);
      } else if (op === "actual") {
        setZoom(2);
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

  const endDrag = ()       => {
    dragging = false;
  };
  stage.addEventListener("pointerup", endDrag);
  stage.addEventListener("pointercancel", endDrag);
}

initThemeSweep();
initSidebar();
initConnectionMonitor();
initCopyButtons();
initModals();
initImportFilter();
initLightbox();
