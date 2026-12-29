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
  const label = selectEl.labels?.item(0);
  const caption = label?.textContent?.trim() || searchPlaceholder;

  const trigger = document.createElement("button");
  trigger.type = "button";
  trigger.className = "combo-trigger";
  trigger.id = `${key}-trigger`;
  trigger.setAttribute("aria-haspopup", "listbox");
  trigger.setAttribute("aria-expanded", "false");
  trigger.setAttribute("aria-controls", `${key}-listbox`);
  const triggerText = document.createElement("span");
  triggerText.className = "combo-trigger-text";
  const caret = document.createElement("span");
  caret.className = "combo-caret";
  caret.textContent = "▾";
  caret.setAttribute("aria-hidden", "true");
  trigger.append(triggerText, caret);

  const pop = document.createElement("div");
  pop.className = "combo-pop";
  pop.hidden = true;

  const search = document.createElement("input");
  search.type = "search";
  search.id = `${key}-search`;
  search.className = "combo-search";
  search.placeholder = searchPlaceholder;
  search.setAttribute("role", "combobox");
  search.setAttribute("aria-label", searchPlaceholder);
  search.setAttribute("aria-autocomplete", "list");
  search.setAttribute("aria-expanded", "false");
  search.setAttribute("aria-controls", `${key}-listbox`);
  search.autocomplete = "off";

  const list = document.createElement("div");
  list.id = `${key}-listbox`;
  list.className = "combo-list";
  list.setAttribute("role", "listbox");
  list.setAttribute("aria-label", caption);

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
  container.append(trigger, pop);
  // Keep a successful form control and a native fallback without two keyboard stops.
  selectEl.hidden = true;
  if (label) {
    label.htmlFor = trigger.id;
  }

  let activeIndex = -1;

  function syncTrigger(): void {
    const chosen = selectEl.selectedOptions.item(0);
    triggerText.textContent = chosen?.textContent ?? emptyLabel;
    trigger.setAttribute("aria-label", `${caption}, ${triggerText.textContent}`);
    selectEl.disabled = !selectEl.value;
    if (submitBtn) {
      submitBtn.disabled = selectEl.disabled;
    }
  }

  function closePop(): void {
    pop.hidden = true;
    trigger.setAttribute("aria-expanded", "false");
    search.setAttribute("aria-expanded", "false");
    search.removeAttribute("aria-activedescendant");
    search.value = "";
    activeIndex = -1;
    setStatus("");
    syncTrigger();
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
    search.removeAttribute("aria-activedescendant");
    activeIndex = -1;
    // Filtering only changes the list. Commit a new ID on explicit activation.
    for (const opt of Array.from(selectEl.options)) {
      const text = opt.textContent ?? opt.value;
      const show = !q || `${text} ${opt.value}`.toLowerCase().includes(q);
      if (!show) {
        continue;
      }
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "combo-opt";
      btn.id = `${key}-option-${opt.index}`;
      btn.tabIndex = -1;
      btn.setAttribute("role", "option");
      btn.dataset.optValue = opt.value;
      const isSelected = opt.selected;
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
        closePop();
        formEl.requestSubmit();
      });
      list.append(btn);
      count += 1;
    }
    emptyBox.hidden = count > 0;
    list.hidden = count === 0;
    // A pending search must never submit a previous, invisible option.
    selectEl.disabled = count === 0 || !list.querySelector('[aria-selected="true"]');
    if (submitBtn) {
      submitBtn.disabled = selectEl.disabled;
    }
    if (count === 0) {
      setStatus(emptyLabel);
    } else {
      setStatus(q ? `${count} match${count === 1 ? "" : "es"}` : "");
    }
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
        search.setAttribute("aria-activedescendant", el.id);
        el.scrollIntoView({ block: "nearest" });
      } else {
        delete el.dataset.active;
      }
    });
  }

  function openPop(): void {
    pop.hidden = false;
    trigger.setAttribute("aria-expanded", "true");
    search.setAttribute("aria-expanded", "true");
    renderOptions();
    search.focus();
  }

  trigger.addEventListener("click", () => {
    if (pop.hidden) {
      openPop();
    } else {
      closePop();
    }
  });
  trigger.addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      openPop();
      highlight(event.key === "ArrowDown" ? 0 : -1);
    }
  });

  search.addEventListener("input", renderOptions);
  search.addEventListener("keydown", (event) => {
    if (event.isComposing) {
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      highlight(activeIndex + 1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      highlight(activeIndex < 0 ? -1 : activeIndex - 1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const target =
        list.querySelector<HTMLButtonElement>('[data-active="1"]') ??
        list.querySelector<HTMLButtonElement>('[aria-selected="true"]') ??
        list.querySelector<HTMLButtonElement>(".combo-opt");
      target?.click();
    }
  });

  container.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !event.isComposing && !pop.hidden) {
      event.preventDefault();
      closePop();
      trigger.focus();
    }
  });
  container.addEventListener("focusout", (event) => {
    const next = event.relatedTarget;
    if (!pop.hidden && isEventNode(next) && !container.contains(next)) {
      closePop();
    }
  });

  clearBtn.addEventListener("click", () => {
    search.value = "";
    renderOptions();
    search.focus();
  });

  formEl.addEventListener("submit", (event) => {
    if (selectEl.disabled || !selectEl.value) {
      event.preventDefault();
      if (pop.hidden) {
        trigger.focus();
      } else {
        search.focus();
      }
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
