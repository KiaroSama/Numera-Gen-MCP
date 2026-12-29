// Self-contained Studio DOM interactions: lightbox zoom, model filter, confirm, validation, bulk checkboxes, history back.

const ZOOM_MIN = 0.25;
const ZOOM_MAX = 8;

function initLightbox(): void {
  const dialog = document.querySelector<HTMLDialogElement>("#zoom-lightbox");
  const stage = document.getElementById("zoom-stage");
  const img = document.querySelector<HTMLImageElement>("#zoom-img");
  const title = document.getElementById("zoom-title");
  const pct = document.getElementById("zoom-pct");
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
    scale = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round(next * 100) / 100));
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

function initCreatePromptValidation(): void {
  const form = document.querySelector<HTMLFormElement>("#create-compose-form");
  const prompt = document.querySelector<HTMLTextAreaElement>("#create-prompt");
  const err = document.getElementById("create-prompt-error");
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

initCheckGroupControls();
initHistoryBack();
initDetailModelFilter();
initCreatePromptValidation();
initConfirmForms();
initLightbox();


// Keep the normal approved POST; never issue a second generation request.
function initGenerationSubmission(): void {
  for (const form of document.querySelectorAll<HTMLFormElement>('form[data-generation-submit="true"]')) {
    const stage = form.parentElement?.querySelector<HTMLElement>("[data-generation-stage]");
    if (!stage) {
      continue;
    }
    let submitting = false;
    form.addEventListener("submit", (event) => {
      if (event.defaultPrevented || !form.checkValidity()) {
        return;
      }
      if (submitting) {
        event.preventDefault();
        return;
      }
      if (event.submitter?.getAttribute("name") === "discard") {
        return;
      }
      submitting = true;
      stage.hidden = false;
      form.setAttribute("aria-busy", "true");
    });
    window.addEventListener("pageshow", () => {
      submitting = false;
      stage.hidden = true;
      form.removeAttribute("aria-busy");
    });
  }
}

initGenerationSubmission();
