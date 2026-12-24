/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/palette.ts
var PALETTE = "[data-antilia-palette]";
var MAX_PAGE_SIZE = 9999;
var MORE_DISTANCE = 32;
var CLASS_TOKENS = /^[A-Za-z0-9_-]+( [A-Za-z0-9_-]+)*$/;
function words(label2, text) {
  const starts = Array.from(label2.matchAll(/[\p{L}\p{N}]+/gu), (word) => [word.index, word[0].toLowerCase()]);
  const parts = [];
  let next = 0;
  for (const typed of text.toLowerCase().split(/\s+/).filter(Boolean)) {
    while (next < starts.length && !starts[next][1].startsWith(typed)) {
      next++;
    }
    if (next === starts.length) {
      return null;
    }
    const start = starts[next++][0];
    parts.push([start, start + typed.length]);
  }
  return parts;
}
var paletteMatchers = {
  start: (label2, text) => label2.toLowerCase().startsWith(text.toLowerCase()) ? [[0, text.length]] : null,
  anywhere: (label2, text) => {
    const at = label2.toLowerCase().indexOf(text.toLowerCase());
    return at < 0 ? null : [[at, at + text.length]];
  },
  end: (label2, text) => label2.toLowerCase().endsWith(text.toLowerCase()) ? [[label2.length - text.length, label2.length]] : null,
  words
};
var SHOWN = ["title", "lang", "dir"];
var states = /* @__PURE__ */ new WeakMap();
var started = /* @__PURE__ */ new WeakMap();
function stateOf(root) {
  let state = states.get(root);
  if (!state) {
    const list = () => ({ highlighted: /* @__PURE__ */ new Set(), active: null, anchor: null });
    state = { available: list(), selected: list(), matches: /* @__PURE__ */ new Map() };
    states.set(root, state);
  }
  return state;
}
function child(parent, selector) {
  return parent.querySelector(`:scope > ${selector}`);
}
function partsOf(root) {
  const select = child(root, "select.antilia-palette-native");
  const template = child(root, "template");
  const side = (name) => child(root, `.antilia-palette-side.antilia-palette-${name}`);
  const available = side("available");
  const selected = side("selected");
  const list = (box) => box?.querySelector(":scope > .antilia-scrollbar > ul.antilia-palette-list") ?? null;
  const lists = { available: list(available), selected: list(selected) };
  if (!select || !template || !lists.available || !lists.selected) {
    return null;
  }
  const button = (name) => root.querySelector(`:scope > .antilia-palette-buttons > button.antilia-palette-${name}`);
  const empty = (of) => of.parentElement.querySelector(":scope > .antilia-palette-empty");
  return {
    root,
    select,
    lists,
    empties: { available: empty(lists.available), selected: empty(lists.selected) },
    filter: available ? child(available, "input.antilia-palette-filter") : null,
    template,
    buttons: {
      add: button("add"),
      "add-all": button("add-all"),
      remove: button("remove"),
      "remove-all": button("remove-all"),
      up: button("up"),
      down: button("down")
    }
  };
}
function ordered(parts) {
  return parts.root.classList.contains("antilia-palette-ordered");
}
function disabled(parts) {
  return parts.select.disabled;
}
function pageSize(parts) {
  const size = Number.parseInt(parts.root.getAttribute("data-page-size") ?? "", 10);
  return Number.isFinite(size) && size > 0 ? Math.min(size, MAX_PAGE_SIZE) : MAX_PAGE_SIZE;
}
function matcherOf(parts) {
  const name = parts.root.getAttribute("data-match") ?? "";
  return Object.hasOwn(paletteMatchers, name) ? paletteMatchers[name] : paletteMatchers.anywhere;
}
function activeClasses(parts) {
  const classes = parts.root.getAttribute("data-active-class") ?? "";
  return CLASS_TOKENS.test(classes) ? classes.split(" ") : ["antilia-palette-active"];
}
function options(parts) {
  return Array.from(parts.select.options);
}
function chosen(parts) {
  return options(parts).filter((option) => option.selected).map((option) => option.value);
}
function shown(parts, state) {
  const text = (parts.filter?.value ?? "").trim();
  const matcher = matcherOf(parts);
  state.matches = /* @__PURE__ */ new Map();
  const available = options(parts).filter((option) => {
    if (option.selected) {
      return false;
    }
    if (!text) {
      return true;
    }
    const matched = matcher(option.text, text);
    if (!matched?.length) {
      return false;
    }
    state.matches.set(option.value, matched);
    return true;
  });
  return { available, selected: options(parts).filter((option) => option.selected) };
}
function movable(parts, option) {
  return Boolean(option) && !option.disabled && !disabled(parts);
}
function label(parts, text, value, matched) {
  text.textContent = "";
  const match = parts.template.content.querySelector(".antilia-palette-match");
  let at = 0;
  for (const [from, to] of (matched ?? []).slice().sort((a, b) => a[0] - b[0])) {
    const start = Math.max(at, Math.min(from, value.length));
    const end = Math.min(Math.max(to, start), value.length);
    if (end <= start || !match) {
      continue;
    }
    text.append(value.slice(at, start));
    const part = match.cloneNode(false);
    part.textContent = value.slice(start, end);
    text.append(part);
    at = end;
  }
  text.append(value.slice(at));
}
function newItem(parts, list, option, index, state, side) {
  const item = parts.template.content.querySelector("li.antilia-palette-item").cloneNode(true);
  item.id = `${list.id}-${index}`;
  item.setAttribute("data-value", option.value);
  item.classList.add(...option.classList);
  for (const name of SHOWN) {
    const value = option.getAttribute(name);
    if (value !== null) {
      item.setAttribute(name, value);
    }
  }
  const number = item.querySelector(":scope > .antilia-palette-number");
  if (number) {
    number.textContent = `${index + 1}.`;
  }
  const text = item.querySelector(":scope > .antilia-palette-text");
  if (text) {
    label(parts, text, option.text, side === "available" ? state.matches.get(option.value) : void 0);
  }
  if (option.disabled) {
    item.setAttribute("aria-disabled", "true");
  }
  return item;
}
function drawTo(parts, state, side, shownOptions, count) {
  const list = parts.lists[side];
  const end = Math.min(count, shownOptions.length);
  for (let index = list.children.length; index < end; index++) {
    list.append(newItem(parts, list, shownOptions[index], index, state, side));
  }
  paint(parts, state, side);
}
function paint(parts, state, side) {
  const list = parts.lists[side];
  const { highlighted, active } = state[side];
  const classes = activeClasses(parts);
  let current = null;
  for (const item of Array.from(list.children)) {
    const value = item.getAttribute("data-value");
    item.setAttribute("aria-selected", String(value !== null && highlighted.has(value)));
    const isActive = value !== null && value === active;
    for (const name of classes) {
      item.classList.toggle(name, isActive);
    }
    if (isActive) {
      current = item;
    }
  }
  if (current) {
    list.setAttribute("aria-activedescendant", current.id);
  } else {
    list.removeAttribute("aria-activedescendant");
  }
}
function render(parts, fresh = []) {
  const state = stateOf(parts.root);
  const lists = shown(parts, state);
  const off = disabled(parts);
  for (const side of ["available", "selected"]) {
    const list = parts.lists[side];
    const values2 = new Set(lists[side].map((option) => option.value));
    const kept = state[side];
    kept.highlighted = new Set(Array.from(kept.highlighted).filter((value) => values2.has(value)));
    if (kept.active !== null && !values2.has(kept.active)) {
      kept.active = null;
    }
    const active = kept.active === null ? -1 : lists[side].findIndex((option) => option.value === kept.active);
    const count = Math.max(fresh.includes(side) ? 0 : list.children.length, pageSize(parts), active + 1);
    list.textContent = "";
    drawTo(parts, state, side, lists[side], count);
    parts.empties[side]?.toggleAttribute("hidden", lists[side].length > 0);
    list.tabIndex = off ? -1 : 0;
    if (off) {
      list.setAttribute("aria-disabled", "true");
    } else {
      list.removeAttribute("aria-disabled");
    }
  }
  parts.root.classList.toggle("antilia-palette-disabled", off);
  if (parts.filter) {
    parts.filter.disabled = off;
  }
  refresh(parts, lists);
}
function refresh(parts, lists = shown(parts, stateOf(parts.root))) {
  const state = stateOf(parts.root);
  const off = disabled(parts);
  for (const side of ["available", "selected"]) {
    const active = state[side].active;
    const at = active === null ? -1 : lists[side].findIndex((option) => option.value === active);
    if (at >= parts.lists[side].children.length) {
      drawTo(parts, state, side, lists[side], at + 1);
    } else {
      paint(parts, state, side);
    }
  }
  const byValue = new Map(options(parts).map((option) => [option.value, option]));
  const anyMovable = (side) => lists[side].some((option) => movable(parts, option));
  const highlightedMovable = (side) => Array.from(state[side].highlighted).some((value) => movable(parts, byValue.get(value)));
  const order = chosen(parts);
  const marked = new Set(Array.from(state.selected.highlighted).filter((value) => movable(parts, byValue.get(value))));
  const enable = (name, on) => {
    const button = parts.buttons[name];
    if (button) {
      button.disabled = off || !on;
    }
  };
  enable("add", highlightedMovable("available"));
  enable("add-all", anyMovable("available"));
  enable("remove", highlightedMovable("selected"));
  enable("remove-all", anyMovable("selected"));
  enable("up", marked.size > 0 && !same(moveBy(order, marked, false), order));
  enable("down", marked.size > 0 && !same(moveBy(order, marked, true), order));
}
function same(one, other) {
  return one.length === other.length && one.every((value, index) => value === other[index]);
}
function moveBy(list, moved, down) {
  const result = down ? list.slice().reverse() : list.slice();
  for (let index = 1; index < result.length; index++) {
    if (moved.has(result[index]) && !moved.has(result[index - 1])) {
      [result[index - 1], result[index]] = [result[index], result[index - 1]];
    }
  }
  return down ? result.reverse() : result;
}
function insertAt(list, moved, index) {
  const taken = new Set(moved);
  const rest = list.filter((value) => !taken.has(value));
  const at = Math.max(0, Math.min(index, rest.length));
  return [...rest.slice(0, at), ...moved, ...rest.slice(at)];
}
function change(parts, values2) {
  const before = chosen(parts);
  const byValue = new Map(options(parts).map((option) => [option.value, option]));
  const wanted = values2.filter((value, index) => byValue.has(value) && values2.indexOf(value) === index);
  const set = new Set(wanted);
  for (const option of options(parts)) {
    if (!option.disabled) {
      option.selected = set.has(option.value);
    }
  }
  if (ordered(parts)) {
    const kept = wanted.filter((value) => byValue.get(value).selected);
    for (const value of kept.reverse()) {
      const option = byValue.get(value);
      if (option.parentElement === parts.select) {
        parts.select.prepend(option);
      }
    }
  }
  render(parts);
  if (!same(before, chosen(parts))) {
    parts.select.dispatchEvent(new Event("input", { bubbles: true }));
    parts.select.dispatchEvent(new Event("change", { bubbles: true }));
  }
}
function move(parts, from, values2, index) {
  const byValue = new Map(options(parts).map((option) => [option.value, option]));
  const moving = values2.filter((value) => movable(parts, byValue.get(value)));
  if (!moving.length) {
    return;
  }
  const state = stateOf(parts.root);
  const order = chosen(parts);
  const to = from === "available" ? "selected" : "available";
  state[from].highlighted.clear();
  state[to].highlighted = new Set(moving);
  state[to].active = moving[0];
  state[to].anchor = moving[0];
  change(parts, from === "available" ? insertAt(order, moving, index ?? order.length) : order.filter((value) => !moving.includes(value)));
}
function reorder(parts, values2, to) {
  const byValue = new Map(options(parts).map((option) => [option.value, option]));
  const moving = values2.filter((value) => movable(parts, byValue.get(value)));
  if (!moving.length || !ordered(parts)) {
    return;
  }
  const order = chosen(parts);
  change(parts, typeof to === "number" ? insertAt(order, moving, to) : moveBy(order, new Set(moving), to));
  scrollToActive(parts, "selected");
}
function sideOf(list) {
  return list.closest(".antilia-palette-side")?.classList.contains("antilia-palette-selected") ? "selected" : "available";
}
function values(list) {
  return Array.from(list.children, (item) => item.getAttribute("data-value") ?? "");
}
function pick(parts, side, value, range, toggle) {
  const state = stateOf(parts.root)[side];
  const shownValues = shown(parts, stateOf(parts.root))[side].map((option) => option.value);
  if (range && state.anchor !== null && shownValues.includes(state.anchor)) {
    const from = shownValues.indexOf(state.anchor);
    const to = shownValues.indexOf(value);
    state.highlighted = new Set(shownValues.slice(Math.min(from, to), Math.max(from, to) + 1));
  } else if (toggle) {
    if (!state.highlighted.delete(value)) {
      state.highlighted.add(value);
    }
    state.anchor = value;
  } else {
    state.highlighted = /* @__PURE__ */ new Set([value]);
    state.anchor = value;
  }
  state.active = value;
  refresh(parts);
}
function scrollToActive(parts, side) {
  const list = parts.lists[side];
  const id = list.getAttribute("aria-activedescendant");
  const item = id ? list.ownerDocument.getElementById(id) : null;
  item?.scrollIntoView?.({ block: "nearest" });
}
function keyed(parts, side, event) {
  const state = stateOf(parts.root);
  const list = state[side];
  const shownValues = shown(parts, state)[side].map((option) => option.value);
  const at = list.active === null ? -1 : shownValues.indexOf(list.active);
  const go = (index) => {
    if (!shownValues.length) {
      return;
    }
    const value = shownValues[Math.max(0, Math.min(index, shownValues.length - 1))];
    pick(parts, side, value, event.shiftKey, false);
    scrollToActive(parts, side);
  };
  const highlightedOrActive = () => list.highlighted.size ? shownValues.filter((value) => list.highlighted.has(value)) : list.active === null ? [] : [list.active];
  switch (event.key) {
    case "ArrowDown":
    case "ArrowUp": {
      const down = event.key === "ArrowDown";
      if (event.altKey && side === "selected") {
        reorder(parts, highlightedOrActive(), down);
      } else {
        go(at < 0 ? 0 : at + (down ? 1 : -1));
      }
      break;
    }
    case "Home":
      go(0);
      break;
    case "End":
      go(shownValues.length - 1);
      break;
    case " ":
      if (list.active !== null) {
        pick(parts, side, list.active, false, true);
      }
      break;
    case "Enter":
      move(parts, side, highlightedOrActive());
      break;
    case "ArrowRight":
    case "ArrowLeft":
      if (event.key === "ArrowRight" !== (side === "available")) {
        return;
      }
      move(parts, side, highlightedOrActive());
      break;
    case "a":
    case "A":
      if (!(event.ctrlKey || event.metaKey)) {
        return;
      }
      list.highlighted = new Set(shownValues);
      refresh(parts);
      break;
    default:
      return;
  }
  event.preventDefault();
}
function more(parts, side) {
  const list = parts.lists[side];
  const state = stateOf(parts.root);
  const shownOptions = shown(parts, state)[side];
  if (list.children.length < shownOptions.length && list.scrollTop + list.clientHeight >= list.scrollHeight - MORE_DISTANCE) {
    drawTo(parts, state, side, shownOptions, list.children.length + pageSize(parts));
  }
}
function target(event) {
  const element = event.target instanceof Element ? event.target : null;
  const root = element?.closest(PALETTE);
  const parts = root ? partsOf(root) : null;
  return parts && !disabled(parts) ? { parts, element } : null;
}
function listOf(element, parts) {
  const list = element.closest("ul.antilia-palette-list");
  return list === parts.lists.available || list === parts.lists.selected ? list : null;
}
function itemOf(element, list) {
  const item = element.closest("li.antilia-palette-item");
  return item?.parentElement === list ? item : null;
}
function clicked(event) {
  const found = target(event);
  if (!found || dropping.has(found.element.ownerDocument)) {
    return;
  }
  const { parts, element } = found;
  const button = element.closest("button.antilia-palette-button");
  if (button && !button.disabled && button.parentElement?.parentElement === parts.root) {
    const state = stateOf(parts.root);
    const lists = shown(parts, state);
    const all = (side) => lists[side].map((option) => option.value);
    const highlighted = (side) => all(side).filter((value) => state[side].highlighted.has(value));
    const name = Array.from(button.classList).find((each) => /^antilia-palette-(add|add-all|remove|remove-all|up|down)$/.test(each))?.slice("antilia-palette-".length);
    if (name === "add") {
      move(parts, "available", highlighted("available"));
    } else if (name === "add-all") {
      move(parts, "available", all("available"));
    } else if (name === "remove") {
      move(parts, "selected", highlighted("selected"));
    } else if (name === "remove-all") {
      move(parts, "selected", all("selected"));
    } else if (name === "up" || name === "down") {
      reorder(parts, highlighted("selected"), name === "down");
    }
    return;
  }
  const list = listOf(element, parts);
  const item = list ? itemOf(element, list) : null;
  if (list && item) {
    pick(parts, sideOf(list), item.getAttribute("data-value") ?? "", event.shiftKey, event.ctrlKey || event.metaKey);
  }
}
function doubleClicked(event) {
  const found = target(event);
  const list = found ? listOf(found.element, found.parts) : null;
  const item = list ? itemOf(found.element, list) : null;
  if (found && list && item) {
    move(found.parts, sideOf(list), [item.getAttribute("data-value") ?? ""]);
  }
}
function keyDown(event) {
  const found = target(event);
  if (found && (found.element === found.parts.lists.available || found.element === found.parts.lists.selected)) {
    keyed(found.parts, sideOf(found.element), event);
  }
}
function input(event) {
  const found = target(event);
  if (found && found.element === found.parts.filter) {
    found.parts.lists.available.scrollTop = 0;
    render(found.parts, ["available"]);
  }
}
function scrolled(event) {
  const found = target(event);
  if (found && (found.element === found.parts.lists.available || found.element === found.parts.lists.selected)) {
    more(found.parts, sideOf(found.element));
  }
}
function reset(event) {
  const form = event.target;
  if (form instanceof HTMLFormElement) {
    setTimeout(() => {
      for (const root of Array.from(form.querySelectorAll(PALETTE))) {
        const parts = partsOf(root);
        if (parts) {
          render(parts);
        }
      }
    });
  }
}
var DRAG_DISTANCE = 4;
var drags = /* @__PURE__ */ new WeakMap();
var dropping = /* @__PURE__ */ new WeakSet();
function inside(element, x, y) {
  const box = element?.getBoundingClientRect();
  return Boolean(box) && x >= box.left && x <= box.right && y >= box.top && y <= box.bottom;
}
function findDrop(drag, x, y) {
  const { parts } = drag;
  drag.to = null;
  drag.marker?.remove();
  for (const side of ["available", "selected"]) {
    const box = parts.lists[side].closest(".antilia-palette-side");
    const takes = inside(box, x, y) && (side !== drag.from || side === "selected" && ordered(parts));
    box?.classList.toggle("antilia-palette-over", takes);
    if (!takes) {
      continue;
    }
    drag.to = side;
    if (side === "selected" && ordered(parts) && drag.marker) {
      const list = parts.lists.selected;
      const before = Array.from(list.children).find((item) => {
        const rect = item.getBoundingClientRect();
        return y < rect.top + rect.height / 2;
      });
      list.insertBefore(drag.marker, before ?? null);
    }
  }
}
function endDrag(page) {
  const drag = drags.get(page) ?? null;
  drags.delete(page);
  if (drag) {
    drag.ghost?.remove();
    drag.marker?.remove();
    drag.parts.root.classList.remove("antilia-palette-dragging");
    for (const side of ["available", "selected"]) {
      drag.parts.lists[side].closest(".antilia-palette-side")?.classList.remove("antilia-palette-over");
    }
  }
  return drag;
}
function pointerDown(event) {
  const found = event.button === 0 && event.isPrimary !== false ? target(event) : null;
  const list = found ? listOf(found.element, found.parts) : null;
  const item = list ? itemOf(found.element, list) : null;
  if (!found || !list || !item || item.getAttribute("aria-disabled") === "true") {
    return;
  }
  const { parts } = found;
  const side = sideOf(list);
  const value = item.getAttribute("data-value") ?? "";
  const byValue = new Map(options(parts).map((option) => [option.value, option]));
  const highlighted = stateOf(parts.root)[side].highlighted;
  const dragged = highlighted.has(value) ? values(list).filter((each) => highlighted.has(each) && movable(parts, byValue.get(each))) : [value];
  drags.set(item.ownerDocument, {
    parts,
    from: side,
    values: dragged,
    pointerId: event.pointerId,
    x: event.clientX,
    y: event.clientY,
    ghost: null,
    marker: null,
    to: null
  });
}
function pointerMove(event) {
  const page = event.currentTarget ?? document;
  const drag = drags.get(page);
  if (!drag || event.pointerId !== drag.pointerId) {
    return;
  }
  if (!drag.ghost) {
    if (Math.abs(event.clientX - drag.x) < DRAG_DISTANCE && Math.abs(event.clientY - drag.y) < DRAG_DISTANCE) {
      return;
    }
    const template = drag.parts.template.content;
    const ghost = template.querySelector(".antilia-palette-ghost")?.cloneNode(false);
    drag.ghost = ghost ?? page.createElement("div");
    const byValue = new Map(options(drag.parts).map((option) => [option.value, option.text]));
    drag.ghost.textContent = drag.values.map((value) => byValue.get(value) ?? value).join(", ");
    drag.marker = template.querySelector(".antilia-palette-marker")?.cloneNode(false) ?? null;
    drag.parts.root.classList.add("antilia-palette-dragging");
    drag.parts.root.append(drag.ghost);
  }
  event.preventDefault();
  drag.ghost.style.transform = `translate(${Math.round(event.clientX) + 12}px, ${Math.round(event.clientY) + 8}px)`;
  findDrop(drag, event.clientX, event.clientY);
}
function pointerUp(event) {
  const page = event.currentTarget ?? document;
  const drag = drags.get(page);
  if (!drag || event.pointerId !== drag.pointerId) {
    return;
  }
  const marker = drag.marker?.parentElement === drag.parts.lists.selected ? drag.marker : null;
  const started2 = Boolean(drag.ghost);
  const moving = new Set(drag.values);
  const at = marker ? values(drag.parts.lists.selected).slice(0, Array.from(drag.parts.lists.selected.children).indexOf(marker)).filter((value) => value !== "" && !moving.has(value)).length : void 0;
  endDrag(page);
  if (!started2) {
    return;
  }
  dropping.add(page);
  setTimeout(() => dropping.delete(page));
  if (drag.to === drag.from) {
    reorder(drag.parts, drag.values, at ?? chosen(drag.parts).length);
  } else if (drag.to) {
    move(drag.parts, drag.from, drag.values, at);
  }
}
function pointerCancel(event) {
  endDrag(event.currentTarget ?? document);
}
function ready(element) {
  const roots = Array.from(element.querySelectorAll(PALETTE));
  if (element instanceof HTMLElement && element.matches(PALETTE)) {
    roots.unshift(element);
  }
  for (const root of roots) {
    const parts = partsOf(root);
    if (parts) {
      parts.select.tabIndex = -1;
      states.delete(root);
    }
  }
}
var LISTENERS = [
  ["click", clicked, false],
  ["dblclick", doubleClicked, false],
  ["keydown", keyDown, false],
  ["input", input, false],
  ["scroll", scrolled, true],
  ["reset", reset, true],
  ["pointerdown", pointerDown, false],
  ["pointermove", pointerMove, false],
  ["pointerup", pointerUp, false],
  ["pointercancel", pointerCancel, false]
];
function startPalettes(adapter, page = document) {
  const before = started.get(page);
  if (before) {
    return before;
  }
  for (const [type, listener, capture] of LISTENERS) {
    page.addEventListener(type, listener, capture);
  }
  if (page.body) {
    ready(page.body);
  }
  const unfollow = adapter.onNodeAdded(ready);
  const stop = () => {
    if (started.get(page) === stop) {
      started.delete(page);
      endDrag(page);
      unfollow();
      for (const [type, listener, capture] of LISTENERS) {
        page.removeEventListener(type, listener, capture);
      }
    }
  };
  started.set(page, stop);
  return stop;
}
export {
  MAX_PAGE_SIZE,
  PALETTE,
  insertAt,
  moveBy,
  paletteMatchers,
  startPalettes
};
