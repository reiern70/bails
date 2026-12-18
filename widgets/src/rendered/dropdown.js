/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/shared/listbox.ts
var ACTIVE_CLASS = "data-active-class";
var MARGIN = 8;
var GAP = 4;
var CHIP = "antilia-chip";
var CHIP_TEXT = "antilia-chip-text";
var CHIP_REMOVE = "antilia-chip-remove";
var CHIP_MORE = "antilia-chip-more";
var PAGE = 10;
function set(element, name, value) {
  if (value === null) {
    if (element.hasAttribute(name)) {
      element.removeAttribute(name);
    }
  } else if (element.getAttribute(name) !== value) {
    element.setAttribute(name, value);
  }
}
function style(element, name, value) {
  if (value === null) {
    if (element.style.getPropertyValue(name) !== "") {
      element.style.removeProperty(name);
    }
  } else if (element.style.getPropertyValue(name) !== value) {
    element.style.setProperty(name, value);
  }
  if (element.style.length === 0 && element.hasAttribute("style")) {
    element.removeAttribute("style");
  }
}
function toggleClasses(element, classes, on) {
  for (const name of classes) {
    if (element.classList.contains(name) !== on) {
      element.classList.toggle(name, on);
    }
  }
}
function fold(text) {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLocaleLowerCase();
}
function fill(text, value) {
  return text.replace("{0}", () => value);
}
function copied(template, at) {
  const part = template?.content.children[at];
  return part instanceof HTMLElement ? template.ownerDocument.importNode(part, true) : null;
}
function chipped(chip, label, remove) {
  const text = chip.querySelector(`.${CHIP_TEXT}`);
  if (text) {
    text.textContent = label;
  }
  const x = chip.querySelector(`.${CHIP_REMOVE}`);
  if (x) {
    x.setAttribute("aria-label", fill(remove, label));
    x.setAttribute("title", fill(remove, label));
  }
}
function named(labels, host, elements) {
  if (labels.length === 0) {
    return;
  }
  if (labels.every((label) => label.id !== "" && !label.contains(host))) {
    const ids = labels.map((label) => label.id).join(" ");
    for (const element of elements) {
      set(element, "aria-labelledby", ids);
      set(element, "aria-label", null);
    }
    return;
  }
  const text = labels.map((label) => ownText(label, host)).filter((text2) => text2 !== "").join(" ");
  for (const element of elements) {
    if (!element.hasAttribute("aria-labelledby") && text !== "") {
      set(element, "aria-label", text);
    }
  }
}
function ownText(label, host) {
  const walker = label.ownerDocument.createTreeWalker(label, NodeFilter.SHOW_TEXT);
  const texts = [];
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    if (!host.contains(node)) {
      texts.push(node.textContent ?? "");
    }
  }
  return texts.join("").replace(/\s+/g, " ").trim();
}
function viewOf(element) {
  return element.ownerDocument.defaultView ?? globalThis.window;
}
function place(field, menu, list) {
  const view = viewOf(field);
  const button = field.getBoundingClientRect();
  style(menu, "min-width", `${button.width}px`);
  style(list, "max-height", null);
  let box = menu.getBoundingClientRect();
  const below = view.innerHeight - button.bottom - GAP - MARGIN;
  const above = button.top - GAP - MARGIN;
  const up = box.height > below && above > below;
  const room = up ? above : below;
  if (box.height > room && list.clientHeight > 0) {
    style(list, "max-height", `${Math.max(list.clientHeight - (box.height - room), 0)}px`);
    box = menu.getBoundingClientRect();
  }
  const top = up ? button.top - GAP - box.height : button.bottom + GAP;
  const left = Math.max(MARGIN, Math.min(button.left, view.innerWidth - MARGIN - box.width));
  style(menu, "left", `${left}px`);
  style(menu, "top", `${top}px`);
}
function shown(field, menu, list, open2) {
  if (open2) {
    if (menu.hidden) {
      menu.hidden = false;
    }
    if (menu.hasAttribute("popover") && !menu.matches(":popover-open")) {
      menu.showPopover();
    }
    place(field, menu, list);
    return;
  }
  if (menu.hasAttribute("popover") && menu.matches(":popover-open")) {
    menu.hidePopover();
  }
  if (!menu.hidden) {
    menu.hidden = true;
  }
  for (const name of ["min-width", "left", "top"]) {
    style(menu, name, null);
  }
  style(list, "max-height", null);
}
function marked(host, items2, active) {
  const classes = (host.getAttribute(ACTIVE_CLASS) ?? "").split(/\s+/).filter((name) => name !== "");
  for (const each of items2) {
    toggleClasses(each, classes, each === active);
  }
}
function stepped(count, at, by) {
  if (count === 0) {
    return -1;
  }
  if (by === "first") {
    return 0;
  }
  if (by === "last") {
    return count - 1;
  }
  if (at < 0) {
    return by > 0 ? 0 : count - 1;
  }
  return Math.max(0, Math.min(count - 1, at + by));
}
function printable(event) {
  return event.key.length === 1 && event.key !== " " && !event.ctrlKey && !event.metaKey && !event.altKey;
}
function changed(field) {
  field.dispatchEvent(new Event("input", { bubbles: true }));
  field.dispatchEvent(new Event("change", { bubbles: true }));
}
var observers = /* @__PURE__ */ new WeakMap();
function settled(host) {
  observers.get(host)?.takeRecords();
}
function follow(kind, adapter, page) {
  const sent = /* @__PURE__ */ new WeakMap();
  const taken = /* @__PURE__ */ new WeakSet();
  const started2 = /* @__PURE__ */ new Set();
  const view = page.defaultView ?? window;
  const hostOf2 = (element) => element?.closest(`[${kind.host}]`) ?? null;
  const start = (host) => {
    if (!observers.has(host)) {
      const observer = new MutationObserver((records) => {
        kind.updated(host, records);
        kind.restore(host);
      });
      observer.observe(host, {
        subtree: true,
        childList: true,
        characterData: true,
        attributes: true,
        attributeFilter: kind.watched
      });
      observers.set(host, observer);
      started2.add(host);
    }
    kind.changes(host);
    kind.restore(host);
  };
  const stopWatching = (host) => {
    observers.get(host)?.disconnect();
    observers.delete(host);
    started2.delete(host);
  };
  const pressed = (event) => {
    const current = kind.current();
    if (current && !(event.target instanceof Node && current.contains(event.target))) {
      kind.close(current, false);
    }
  };
  page.addEventListener("pointerdown", pressed, true);
  const moved = () => {
    const current = kind.current();
    if (current && kind.isOpen(kind.keyOf(current))) {
      kind.place(current);
    }
  };
  for (const type of ["scroll", "resize"]) {
    view.addEventListener(type, moved, { capture: true, passive: true });
  }
  const changing = (call) => {
    if (call.event !== "change" || call.element.ownerDocument !== page) {
      return null;
    }
    return call.element.hasAttribute(kind.host) ? call.element : hostOf2(call.element);
  };
  const stopCalls = adapter.onCall((call, phase) => {
    const host = changing(call);
    if (!host) {
      return;
    }
    if (phase === "start") {
      const values2 = kind.values(host);
      if (values2) {
        sent.set(call, values2);
        kind.changes(host).pending += 1;
      }
      return;
    }
    const kept = sent.get(call);
    if (!kept) {
      return;
    }
    if (phase === "success") {
      taken.add(call);
      return;
    }
    const changes = kind.changes(host);
    changes.pending = Math.max(0, changes.pending - 1);
    if (taken.has(call)) {
      changes.accepted = kept;
    } else {
      changes.refused = true;
    }
    if (changes.pending > 0 || !changes.refused) {
      return;
    }
    changes.refused = false;
    kind.refused(host, changes.accepted);
  });
  const stopAdded = adapter.onNodeAdded((element) => {
    if (element.ownerDocument !== page) {
      return;
    }
    const around = hostOf2(element);
    if (around) {
      start(around);
    }
    for (const host of element.querySelectorAll(`[${kind.host}]`)) {
      start(host);
    }
  });
  const stopRemoving = adapter.onNodeRemoving((element) => {
    if (element.ownerDocument !== page) {
      return;
    }
    const hosts = element.hasAttribute(kind.host) ? [element] : Array.from(element.querySelectorAll(`[${kind.host}]`));
    for (const host of hosts) {
      stopWatching(host);
      if (kind.current() === host) {
        kind.setCurrent(null);
      }
      queueMicrotask(() => {
        const key = kind.keyOf(host);
        const again = typeof key === "string" ? page.getElementById(key) : null;
        if (again?.hasAttribute(kind.host)) {
          if (kind.isOpen(key)) {
            kind.setCurrent(again);
          }
        } else {
          kind.forget(key);
        }
      });
    }
  });
  for (const host of page.querySelectorAll(`[${kind.host}]`)) {
    start(host);
  }
  return () => {
    page.removeEventListener("pointerdown", pressed, true);
    for (const type of ["scroll", "resize"]) {
      view.removeEventListener(type, moved, { capture: true });
    }
    stopCalls();
    stopAdded();
    stopRemoving();
    for (const host of Array.from(started2)) {
      stopWatching(host);
    }
  };
}

// src/dropdown.ts
var HOST = "data-antilia-dropdown";
var MORE = "data-more";
var REMOVE = "data-remove";
var OPEN = "antilia-dropdown-open";
var NATIVE = "antilia-dropdown-native";
var TOGGLE = "antilia-dropdown-toggle";
var VALUE = "antilia-dropdown-value";
var PLACEHOLDER = "antilia-dropdown-placeholder";
var MENU = "antilia-dropdown-menu";
var FILTER = "antilia-dropdown-filter";
var LIST = "antilia-dropdown-list";
var GROUP = "antilia-dropdown-group";
var TEXT = "antilia-dropdown-text";
var EMPTY = "antilia-dropdown-empty";
var NONE = "antilia-dropdown-option-none";
var OPTIONS = '[role="option"][data-index]';
var CHIPS = 3;
var PART_VALUE = 0;
var PART_PLACEHOLDER = 1;
var PART_CHIP = 2;
var PART_MORE = 3;
var TYPEAHEAD = 600;
var WATCHED = [
  "hidden",
  "class",
  "style",
  "title",
  "tabindex",
  "disabled",
  "selected",
  "aria-hidden",
  "aria-label",
  "aria-labelledby",
  "aria-expanded",
  "aria-selected",
  "aria-activedescendant",
  "data-index",
  "id",
  HOST
];
var pages = /* @__PURE__ */ new WeakMap();
var started = /* @__PURE__ */ new WeakMap();
function stateOf(element) {
  const page = element.ownerDocument;
  let state = pages.get(page);
  if (!state) {
    state = { memories: /* @__PURE__ */ new Map(), current: null };
    pages.set(page, state);
  }
  return state;
}
function keyOf(host) {
  return host.id || host;
}
function hostOf(element) {
  return element?.closest(`[${HOST}]`) ?? null;
}
function partsOf(host) {
  const select = host.querySelector(`:scope > select.${NATIVE}`);
  const toggle = host.querySelector(`:scope > button.${TOGGLE}`);
  const menu = host.querySelector(`:scope > .${MENU}`);
  const list = menu?.querySelector(`.${LIST}`) ?? null;
  if (!select || !toggle || !menu || !list) {
    return null;
  }
  return {
    select,
    toggle,
    menu,
    list,
    filter: menu.querySelector(`:scope > input.${FILTER}`),
    empty: menu.querySelector(`:scope > .${EMPTY}`),
    template: host.querySelector(":scope > template")
  };
}
function memoryOf(host) {
  const key = keyOf(host);
  const { memories } = stateOf(host);
  let memory = memories.get(key);
  if (!memory) {
    const parts = partsOf(host);
    memory = {
      open: false,
      active: -1,
      query: "",
      typed: "",
      typedAt: 0,
      accepted: parts ? values(parts.select) : [],
      pending: 0,
      refused: false
    };
    memories.set(key, memory);
  }
  return memory;
}
function values(select) {
  return Array.from(select.selectedOptions, (option) => option.value);
}
function chosen(select) {
  const indexes = [];
  Array.from(select.options).forEach((option, index) => {
    if (option.selected) {
      indexes.push(index);
    }
  });
  return indexes;
}
function items(parts) {
  return Array.from(parts.list.querySelectorAll(OPTIONS));
}
function indexOf(item) {
  return Number(item.getAttribute("data-index"));
}
function itemAt(parts, index) {
  return items(parts).find((item) => indexOf(item) === index) ?? null;
}
function textOf(item) {
  return item?.querySelector(`.${TEXT}`)?.textContent ?? "";
}
function locked(parts, index, item) {
  return item?.getAttribute("aria-disabled") === "true" || parts.select.options[index]?.disabled === true;
}
function usable(parts, item) {
  const index = indexOf(item);
  return !item.hidden && parts.select.options[index] !== void 0 && !locked(parts, index, item);
}
function shows(host, value, labels, multiple) {
  const placeholder = value.classList.contains(PLACEHOLDER);
  if (labels.length === 0) {
    return placeholder;
  }
  if (placeholder) {
    return false;
  }
  if (!multiple) {
    return value.childElementCount === 0 && value.textContent === labels[0][1];
  }
  const chips = Array.from(value.children);
  const wanted = labels.slice(0, CHIPS);
  const more = labels.length - wanted.length;
  if (chips.length !== wanted.length + (more > 0 ? 1 : 0)) {
    return false;
  }
  const same = wanted.every(([index, label, fixed], at) => {
    const chip = chips[at];
    return !chip.classList.contains(CHIP_MORE) && chip.getAttribute("data-index") === String(index) && chip.querySelector(`.${CHIP_TEXT}`)?.textContent === label && !(fixed && chip.querySelector(`.${CHIP_REMOVE}`));
  });
  if (!same || more === 0) {
    return same;
  }
  const last = chips[chips.length - 1];
  return last.classList.contains(CHIP_MORE) && last.querySelector(`.${CHIP_TEXT}`)?.textContent === fill(host.getAttribute(MORE) ?? "", String(more));
}
function drawn(host, parts, labels, multiple) {
  if (labels.length === 0) {
    return copied(parts.template, PART_PLACEHOLDER);
  }
  const value = copied(parts.template, PART_VALUE);
  if (!value) {
    return null;
  }
  if (!multiple) {
    value.textContent = labels[0][1];
    return value;
  }
  const remove = host.getAttribute(REMOVE) ?? "";
  for (const [index, label, fixed] of labels.slice(0, CHIPS)) {
    const chip = copied(parts.template, PART_CHIP);
    if (!chip) {
      return null;
    }
    chip.setAttribute("data-index", String(index));
    chipped(chip, label, remove);
    if (fixed) {
      chip.querySelector(`.${CHIP_REMOVE}`)?.remove();
    }
    value.append(chip);
  }
  if (labels.length > CHIPS) {
    const more = copied(parts.template, PART_MORE);
    const text = more?.querySelector(`.${CHIP_TEXT}`);
    if (more && text) {
      text.textContent = fill(host.getAttribute(MORE) ?? "", String(labels.length - CHIPS));
      value.append(more);
    }
  }
  return value;
}
function draw(host, parts) {
  const { select, toggle } = parts;
  const indexes = chosen(select);
  const byIndex = /* @__PURE__ */ new Map();
  for (const item of items(parts)) {
    byIndex.set(indexOf(item), item);
    set(item, "aria-selected", indexes.includes(indexOf(item)) ? "true" : "false");
  }
  const labels = [];
  for (const index of indexes) {
    const item = byIndex.get(index) ?? null;
    const label = textOf(item);
    if (label !== "" && !item?.classList.contains(NONE)) {
      labels.push([index, label, locked(parts, index, item)]);
    }
  }
  set(toggle, "title", labels.length > 0 ? labels.map(([, label]) => label).join(", ") : null);
  const value = toggle.querySelector(`:scope > .${VALUE}`);
  if (value && shows(host, value, labels, select.multiple)) {
    return;
  }
  const next = drawn(host, parts, labels, select.multiple);
  if (!next) {
    return;
  }
  if (value) {
    value.replaceWith(next);
  } else {
    toggle.prepend(next);
  }
}
function filter(parts, query) {
  const needle = fold(query.trim());
  let any = false;
  for (const item of items(parts)) {
    const match = needle === "" || fold(textOf(item)).includes(needle);
    if (item.hidden === match) {
      item.hidden = !match;
    }
    any || (any = match);
  }
  for (const group of parts.list.querySelectorAll(`.${GROUP}`)) {
    const shown2 = Array.from(group.querySelectorAll(OPTIONS)).some((item) => !item.hidden);
    if (group.hidden === shown2) {
      group.hidden = !shown2;
    }
  }
  if (parts.empty && parts.empty.hidden === !any) {
    parts.empty.hidden = any;
  }
}
function restore(host) {
  const parts = partsOf(host);
  if (!parts) {
    return;
  }
  const memory = memoryOf(host);
  const { select, toggle, menu, filter: field, list } = parts;
  set(select, "tabindex", "-1");
  set(select, "aria-hidden", "true");
  named(Array.from(select.labels ?? []), host, [toggle, list]);
  draw(host, parts);
  const open2 = memory.open && !toggle.disabled && host.isConnected;
  if (!open2 && memory.open) {
    memory.open = false;
    const state = stateOf(host);
    if (state.current === host) {
      state.current = null;
    }
  }
  if (host.classList.contains(OPEN) !== open2) {
    host.classList.toggle(OPEN, open2);
  }
  set(toggle, "aria-expanded", open2 ? "true" : "false");
  if (field && field.value !== (open2 ? memory.query : "")) {
    field.value = open2 ? memory.query : "";
  }
  filter(parts, open2 ? memory.query : "");
  shown(toggle, menu, list, open2);
  const item = open2 && memory.active >= 0 ? itemAt(parts, memory.active) : null;
  const active = item && usable(parts, item) ? item : null;
  marked(host, items(parts), active);
  const holder = field ?? list;
  set(holder, "aria-activedescendant", active?.id || null);
  if (field) {
    set(list, "aria-activedescendant", null);
  }
  settled(host);
}
function activate(host, parts, index) {
  memoryOf(host).active = index;
  restore(host);
  itemAt(parts, index)?.scrollIntoView({ block: "nearest" });
}
function openingAt(parts, last) {
  const options = items(parts).filter((item2) => usable(parts, item2));
  const chosenItem = options.find((item2) => parts.select.options[indexOf(item2)]?.selected);
  const item = chosenItem ?? (last ? options[options.length - 1] : options[0]);
  return item ? indexOf(item) : -1;
}
function open(host, parts, index) {
  if (parts.toggle.disabled) {
    return;
  }
  const state = stateOf(host);
  if (state.current && state.current !== host) {
    close(state.current, false);
  }
  const memory = memoryOf(host);
  memory.open = true;
  memory.query = "";
  state.current = host;
  activate(host, parts, index);
  (parts.filter ?? parts.list).focus({ preventScroll: true });
}
function close(host, focus) {
  const memory = memoryOf(host);
  memory.open = false;
  memory.query = "";
  memory.active = -1;
  const state = stateOf(host);
  if (state.current === host) {
    state.current = null;
  }
  restore(host);
  if (focus) {
    partsOf(host)?.toggle.focus({ preventScroll: true });
  }
}
function pick(host, parts, index) {
  const { select } = parts;
  const option = select.options[index];
  const item = itemAt(parts, index);
  if (!option || !item || !usable(parts, item)) {
    return;
  }
  const before = values(select).join("\0");
  if (select.multiple) {
    option.selected = !option.selected;
  } else {
    option.selected = true;
  }
  const after = values(select).join("\0");
  draw(host, parts);
  if (before !== after) {
    changed(select);
  }
  if (select.multiple) {
    activate(host, parts, index);
  } else {
    close(host, true);
  }
}
function leaveOut(host, parts, index) {
  const option = parts.select.options[index];
  if (!option?.selected || parts.toggle.disabled || locked(parts, index, itemAt(parts, index))) {
    return;
  }
  option.selected = false;
  draw(host, parts);
  changed(parts.select);
  restore(host);
}
function move(host, parts, by) {
  const options = items(parts).filter((item) => usable(parts, item));
  if (options.length === 0) {
    return;
  }
  const memory = memoryOf(host);
  const at = options.findIndex((item) => indexOf(item) === memory.active);
  activate(host, parts, indexOf(options[stepped(options.length, at, by)]));
}
function typeahead(host, parts, key) {
  const memory = memoryOf(host);
  const now = Date.now();
  memory.typed = now - memory.typedAt > TYPEAHEAD ? key : memory.typed + key;
  memory.typedAt = now;
  const typed2 = fold(memory.typed);
  const repeated = typed2.length > 1 && [...typed2].every((char) => char === typed2[0]);
  const needle = repeated ? typed2[0] : typed2;
  const options = items(parts).filter((item) => usable(parts, item));
  const at = options.findIndex((item) => indexOf(item) === memory.active);
  const from = repeated || typed2.length === 1 ? at + 1 : Math.max(at, 0);
  const ordered = [...options.slice(from), ...options.slice(0, from)];
  const found = ordered.find((item) => fold(textOf(item)).startsWith(needle));
  if (!memory.open) {
    open(host, parts, found ? indexOf(found) : openingAt(parts, false));
  } else if (found) {
    activate(host, parts, indexOf(found));
  }
}
function buttonKey(event, host, parts) {
  const { select } = parts;
  switch (event.key) {
    case "ArrowDown":
      open(host, parts, openingAt(parts, false));
      break;
    case "ArrowUp":
      open(host, parts, openingAt(parts, true));
      break;
    case "Backspace":
    case "Delete": {
      const indexes = chosen(select).filter((index) => !locked(parts, index, itemAt(parts, index)));
      if (!select.multiple || indexes.length === 0) {
        return;
      }
      leaveOut(host, parts, indexes[indexes.length - 1]);
      break;
    }
    default:
      if (!printable(event)) {
        return;
      }
      if (parts.filter) {
        open(host, parts, openingAt(parts, false));
        typed(host, parts, event.key);
      } else {
        typeahead(host, parts, event.key);
      }
  }
  event.preventDefault();
}
function typed(host, parts, text) {
  if (!parts.filter) {
    return;
  }
  parts.filter.value = text;
  searched(host, parts);
}
function searched(host, parts) {
  const memory = memoryOf(host);
  memory.query = parts.filter?.value ?? "";
  filter(parts, memory.query);
  const first = items(parts).find((item) => usable(parts, item));
  activate(host, parts, first ? indexOf(first) : -1);
}
function listKey(event, host, parts, inFilter) {
  const memory = memoryOf(host);
  switch (event.key) {
    case "ArrowDown":
      move(host, parts, 1);
      break;
    case "ArrowUp":
      if (event.altKey) {
        close(host, true);
      } else {
        move(host, parts, -1);
      }
      break;
    case "PageDown":
      move(host, parts, PAGE);
      break;
    case "PageUp":
      move(host, parts, -PAGE);
      break;
    case "Home":
    case "End":
      if (inFilter) {
        return;
      }
      move(host, parts, event.key === "Home" ? "first" : "last");
      break;
    case "Enter":
      if (memory.active >= 0) {
        pick(host, parts, memory.active);
      }
      break;
    case " ":
      if (inFilter) {
        return;
      }
      if (memory.active >= 0) {
        pick(host, parts, memory.active);
      }
      break;
    case "Escape":
      close(host, true);
      break;
    case "Tab":
      parts.toggle.focus({ preventScroll: true });
      close(host, false);
      return;
    default:
      if (inFilter || !printable(event)) {
        return;
      }
      typeahead(host, parts, event.key);
  }
  event.preventDefault();
}
function onKeydown(event) {
  if (event.defaultPrevented || event.isComposing) {
    return;
  }
  const target = event.target;
  const host = target instanceof Element ? hostOf(target) : null;
  const parts = host && partsOf(host);
  if (!host || !parts || parts.toggle.disabled) {
    return;
  }
  const memory = memoryOf(host);
  if (memory.open && (target === parts.filter || target === parts.list)) {
    listKey(event, host, parts, target === parts.filter);
  } else if (target === parts.toggle && !memory.open) {
    buttonKey(event, host, parts);
  }
}
function onFilterEvent(event) {
  const target = event.target;
  const host = target instanceof HTMLInputElement && target.classList.contains(FILTER) ? hostOf(target) : null;
  const parts = host && partsOf(host);
  if (!host || !parts || target !== parts.filter) {
    return;
  }
  event.stopPropagation();
  if (event.type === "input" && memoryOf(host).open) {
    searched(host, parts);
  }
}
function onClick(event) {
  const target = event.target instanceof Element ? event.target : null;
  const host = hostOf(target);
  const parts = host && partsOf(host);
  if (!host || !parts || !target) {
    return;
  }
  if (parts.toggle.contains(target)) {
    event.preventDefault();
    const x = target.closest(`.${CHIP_REMOVE}`);
    const chip = x?.closest(`.${CHIP}`);
    if (x && chip && parts.select.multiple) {
      leaveOut(host, parts, Number(chip.getAttribute("data-index")));
      return;
    }
    if (memoryOf(host).open) {
      close(host, true);
    } else {
      open(host, parts, openingAt(parts, false));
    }
    return;
  }
  const item = target.closest(OPTIONS);
  if (item && parts.list.contains(item) && memoryOf(host).open) {
    event.preventDefault();
    pick(host, parts, indexOf(item));
  }
}
function onMouseDown(event) {
  const target = event.target instanceof Element ? event.target : null;
  const host = hostOf(target);
  const parts = host && partsOf(host);
  if (parts && target && parts.menu.contains(target) && target !== parts.filter) {
    event.preventDefault();
  }
}
function onPointerMove(event) {
  const target = event.target instanceof Element ? event.target : null;
  const item = target?.closest(OPTIONS);
  const host = item ? hostOf(item) : null;
  const parts = host && partsOf(host);
  if (!host || !parts || !item || !memoryOf(host).open || !usable(parts, item)) {
    return;
  }
  if (memoryOf(host).active !== indexOf(item)) {
    memoryOf(host).active = indexOf(item);
    restore(host);
  }
}
function onSelectClick(event) {
  const target = event.target;
  if (target instanceof HTMLSelectElement && target.classList.contains(NATIVE) && hostOf(target)) {
    event.preventDefault();
  }
}
function onFocusIn(event) {
  const target = event.target;
  if (target instanceof HTMLSelectElement && target.classList.contains(NATIVE)) {
    const parts = hostOf(target) && partsOf(hostOf(target));
    if (parts && !parts.toggle.disabled) {
      parts.toggle.focus({ preventScroll: true });
    }
    return;
  }
  const current = pages.get(event.currentTarget)?.current;
  if (current && !(target instanceof Node && current.contains(target))) {
    close(current, false);
  }
}
function onReset(event) {
  const form = event.target;
  if (!(form instanceof HTMLFormElement)) {
    return;
  }
  viewOf(form).setTimeout(() => {
    for (const host of form.querySelectorAll(`[${HOST}]`)) {
      restore(host);
    }
  });
}
var LISTENERS = [
  ["keydown", onKeydown, false],
  ["input", onFilterEvent, true],
  ["change", onFilterEvent, true],
  ["click", onClick, false],
  ["click", onSelectClick, true],
  ["mousedown", onMouseDown, false],
  ["pointermove", onPointerMove, false],
  ["focusin", onFocusIn, false],
  ["reset", onReset, false]
];
function startDropdowns(adapter, page = document) {
  const running = started.get(page);
  if (running) {
    return running;
  }
  const state = { memories: /* @__PURE__ */ new Map(), current: null };
  pages.set(page, state);
  for (const [type, listener, capture] of LISTENERS) {
    page.addEventListener(type, listener, capture);
  }
  const unfollow = follow(
    {
      host: HOST,
      watched: WATCHED,
      restore,
      updated(host, records) {
        const memory = memoryOf(host);
        const parts = partsOf(host);
        if (parts && memory.pending === 0 && records.some((record) => parts.select.contains(record.target))) {
          memory.accepted = Array.from(parts.select.options).filter((option) => option.defaultSelected).map((option) => option.value);
        }
      },
      keyOf,
      isOpen: (key) => state.memories.get(key)?.open ?? false,
      forget: (key) => {
        state.memories.delete(key);
      },
      current: () => state.current,
      setCurrent: (host) => {
        state.current = host;
      },
      close,
      place: (host) => {
        const parts = partsOf(host);
        if (parts) {
          place(parts.toggle, parts.menu, parts.list);
        }
      },
      changes: memoryOf,
      values: (host) => {
        const parts = partsOf(host);
        return parts ? values(parts.select) : null;
      },
      refused(host, accepted) {
        const parts = partsOf(host);
        if (!parts) {
          return;
        }
        for (const option of parts.select.options) {
          option.selected = accepted.includes(option.value);
        }
        restore(host);
      }
    },
    adapter,
    page
  );
  const stop = () => {
    if (started.get(page) === stop) {
      started.delete(page);
      pages.delete(page);
      for (const [type, listener, capture] of LISTENERS) {
        page.removeEventListener(type, listener, capture);
      }
      unfollow();
    }
  };
  started.set(page, stop);
  return stop;
}
export {
  startDropdowns
};
