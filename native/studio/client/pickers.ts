// Sleek in-dropdown searchable Comboboxes, submit busy feedback, and broken-icon fallback.

interface OptionLabel {
  title: string;
  subtitle: string;
}

function isEventNode(t: EventTarget | null): t is Node {
  return Boolean(t && "nodeType" in t && typeof t.nodeType === "number");
}

function isFormTarget(t: EventTarget | null): t is HTMLFormElement {
  return Boolean(t && "tagName" in t && t.tagName === "FORM");
}

function splitOptionLabel(text: string, value: string): OptionLabel {
  const parts = text.split(" · ");
  if (parts.length >= 2) {
    const title = parts.slice(0, -1).join(" · ").trim();
    const subtitle = (parts.at(-1) ?? value).trim();
    return { title: title || value, subtitle };
  }
  return { title: text.trim() || value, subtitle: value };
}

function enhanceCombobox(container: HTMLElement): void {
  const sel = container.querySelector<HTMLSelectElement>("select");
  const form = container.closest<HTMLFormElement>("form");
  if (!sel || !form) {
    return;
  }
  const selectEl: HTMLSelectElement = sel;
  const formEl: HTMLFormElement = form;
  const key = container.dataset.combo ?? selectEl.id;
  const searchPlaceholder = container.dataset.searchPlaceholder ?? "Search…";
  const emptyLabel = container.dataset.emptyLabel ?? "No matches";
  const statusEl = document.getElementById(`${key}-status`);
  const submitBtn = formEl.querySelector<HTMLButtonElement>('button[type="submit"]');
  const initialValue = selectEl.value;

  const trigger = document.createElement("button");
  trigger.type = "button";
  trigger.className = "combo-trigger";
  trigger.setAttribute("role", "combobox");
  trigger.setAttribute("aria-haspopup", "listbox");
  trigger.setAttribute("aria-expanded", "false");
  trigger.setAttribute("aria-controls", `${key}-listbox`);
  const triggerText = document.createElement("span");
  triggerText.className = "combo-trigger-text";
  const caret = document.createElement("span");
  caret.className = "combo-caret";
  caret.textContent = "▾";
  trigger.append(triggerText, caret);

  const pop = document.createElement("div");
  pop.className = "combo-pop";
  pop.hidden = true;

  const search = document.createElement("input");
  search.type = "search";
  search.id = `${key}-search`;
  search.className = "combo-search";
  search.placeholder = searchPlaceholder;
  search.setAttribute("aria-label", searchPlaceholder);
  search.autocomplete = "off";

  const list = document.createElement("div");
  list.id = `${key}-listbox`;
  list.className = "combo-list";
  list.setAttribute("role", "listbox");

  const emptyBox = document.createElement("div");
  emptyBox.className = "combo-empty";
  emptyBox.hidden = true;
  const emptyText = document.createElement("span");
  emptyText.textContent = emptyLabel;
  const clearBtn = document.createElement("button");
  clearBtn.type = "button";
  clearBtn.className = "btn small ghost";
  clearBtn.textContent = "Clear";
  emptyBox.append(emptyText, clearBtn);

  pop.append(search, list, emptyBox);
  container.classList.add("combo-enhanced");
  container.append(trigger, pop);

  let lastValidValue = initialValue;
  let activeIndex = -1;
  let hasMatches = true;

  function syncTrigger(): void {
    const chosen = Array.from(selectEl.options).find((o) => o.value === selectEl.value);
    triggerText.textContent = chosen ? (chosen.textContent ?? chosen.value) : emptyLabel;
  }

  function closePop(): void {
    pop.hidden = true;
    trigger.setAttribute("aria-expanded", "false");
    activeIndex = -1;
  }

  function setStatus(text: string): void {
    if (!statusEl) {
      return;
    }
    statusEl.textContent = text;
    statusEl.hidden = text.length === 0;
  }

  function renderOptions(): void {
    const q = search.value.trim().toLowerCase();
    list.replaceChildren();
    let count = 0;
    let firstVal: string | null = null;
    let currentVisible = false;
    for (const opt of Array.from(selectEl.options)) {
      const text = opt.textContent ?? opt.value;
      const show = !q || `${text} ${opt.value}`.toLowerCase().includes(q);
      opt.hidden = !show;
      if (!show) {
        continue;
      }
      if (firstVal === null) {
        firstVal = opt.value;
      }
      if (opt.value === lastValidValue) {
        currentVisible = true;
      }
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "combo-opt";
      btn.setAttribute("role", "option");
      btn.dataset.optValue = opt.value;
      const isSelected = opt.value === selectEl.value && hasMatches;
      btn.setAttribute("aria-selected", String(isSelected));
      const { title, subtitle } = splitOptionLabel(text, opt.value);
      const strong = document.createElement("span");
      strong.textContent = title;
      btn.append(strong);
      if (subtitle !== title) {
        const sub = document.createElement("small");
        sub.textContent = subtitle;
        btn.append(sub);
      }
      btn.addEventListener("click", () => {
        selectEl.value = opt.value;
        lastValidValue = opt.value;
        hasMatches = true;
        selectEl.disabled = false;
        if (submitBtn) {
          submitBtn.disabled = false;
        }
        syncTrigger();
        setStatus("");
        closePop();
        formEl.requestSubmit();
      });
      list.append(btn);
      count += 1;
    }
    hasMatches = count > 0;
    emptyBox.hidden = hasMatches;
    list.hidden = !hasMatches;
    if (!hasMatches) {
      selectEl.value = "";
      selectEl.disabled = true;
      if (submitBtn) {
        submitBtn.disabled = true;
      }
      triggerText.textContent = emptyLabel;
      setStatus(`${emptyLabel}. Clear the search to restore selection.`);
    } else {
      selectEl.disabled = false;
      if (submitBtn) {
        submitBtn.disabled = false;
      }
      if (currentVisible) {
        selectEl.value = lastValidValue;
      } else if (firstVal !== null) {
        selectEl.value = firstVal;
      }
      syncTrigger();
      setStatus(q ? `${count} match${count === 1 ? "" : "es"}` : "");
    }
    activeIndex = -1;
  }

  function highlight(index: number): void {
    const items = Array.from(list.querySelectorAll<HTMLButtonElement>(".combo-opt"));
    if (items.length === 0) {
      activeIndex = -1;
      return;
    }
    activeIndex = ((index % items.length) + items.length) % items.length;
    items.forEach((el, i) => {
      if (i === activeIndex) {
        el.dataset.active = "1";
        el.scrollIntoView({ block: "nearest" });
      } else {
        delete el.dataset.active;
      }
    });
  }

  trigger.addEventListener("click", () => {
    const opening = pop.hidden;
    for (const other of document.querySelectorAll<HTMLElement>(".combo-pop")) {
      other.hidden = true;
    }
    for (const trig of document.querySelectorAll<HTMLElement>(".combo-trigger")) {
      trig.setAttribute("aria-expanded", "false");
    }
    if (opening) {
      pop.hidden = false;
      trigger.setAttribute("aria-expanded", "true");
      renderOptions();
      search.focus();
      search.select();
    } else {
      closePop();
    }
  });

  search.addEventListener("input", renderOptions);
  search.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      closePop();
      trigger.focus();
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      highlight(activeIndex + 1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      highlight(activeIndex - 1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (!hasMatches) {
        return;
      }
      const items = Array.from(list.querySelectorAll<HTMLButtonElement>(".combo-opt"));
      const target = activeIndex >= 0 ? items[activeIndex] : items[0];
      target?.click();
    }
  });

  clearBtn.addEventListener("click", () => {
    search.value = "";
    renderOptions();
    search.focus();
  });

  formEl.addEventListener("submit", (event) => {
    if (!hasMatches || selectEl.disabled || !selectEl.value) {
      event.preventDefault();
      trigger.focus();
    }
  });

  document.addEventListener("click", (event) => {
    const target = event.target;
    if (!pop.hidden && isEventNode(target) && !container.contains(target)) {
      closePop();
    }
  });

  syncTrigger();
}

function initCreateComboboxes(): void {
  for (const el of document.querySelectorAll<HTMLElement>(".combo[data-combo]")) {
    enhanceCombobox(el);
  }
}

function initFormBusyAndIconFallback(): void {
  document.addEventListener("submit", (event) => {
    const target = event.target;
    if (!isFormTarget(target)) {
      return;
    }
    const busy = target.dataset.busyLabel;
    if (!busy || event.defaultPrevented) {
      return;
    }
    const btn = target.querySelector<HTMLButtonElement>('button[type="submit"]');
    if (btn) {
      btn.disabled = true;
      btn.textContent = busy;
    }
  });

  for (const img of document.querySelectorAll<HTMLImageElement>("img[data-fallback-src]")) {
    img.addEventListener("error", () => {
      const fb = img.dataset.fallbackSrc;
      if (fb && img.getAttribute("src") !== fb) {
        img.setAttribute("src", fb);
      }
    });
  }
}

initCreateComboboxes();
initFormBusyAndIconFallback();
