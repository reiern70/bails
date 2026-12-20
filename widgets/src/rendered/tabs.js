/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/shared/modified.ts
var MODIFIED_ATTRIBUTE = "data-modified";
var FIELDS = "input, textarea, select";
function regionOf(node, part) {
  for (let at = node; at; at = at.parentElement) {
    const said = at.getAttribute(MODIFIED_ATTRIBUTE);
    if (said === "false" || said === "auto") {
      return said;
    }
    if (at === part) {
      return null;
    }
  }
  return null;
}
function changed(field) {
  const name = field.tagName;
  if (name === "INPUT") {
    const input = field;
    if (input.type === "checkbox" || input.type === "radio") {
      return input.checked !== input.defaultChecked;
    }
    const valued = !["button", "submit", "reset", "image", "hidden", "file"].includes(input.type);
    return valued && input.value !== input.defaultValue;
  }
  if (name === "TEXTAREA") {
    const area = field;
    return area.value !== area.defaultValue;
  }
  if (name === "SELECT") {
    const options = Array.from(field.options);
    if (!field.multiple && !options.some((option) => option.defaultSelected)) {
      return field.selectedIndex > 0;
    }
    return options.some((option) => option.selected !== option.defaultSelected);
  }
  return false;
}
function modifiedIn(part) {
  const marks = [part, ...Array.from(part.querySelectorAll(`[${MODIFIED_ATTRIBUTE}]`))];
  if (marks.some((mark2) => ["", "true"].includes(mark2.getAttribute(MODIFIED_ATTRIBUTE) ?? "false") && regionOf(mark2 === part ? null : mark2.parentElement, part) !== "false")) {
    return true;
  }
  const fields = Array.from(part.querySelectorAll(FIELDS));
  return fields.some((field) => regionOf(field, part) !== "false" && changed(field));
}

// src/tabs.ts
var HOST = "data-antilia-tabs";
var SELECT = "select";
var CLOSE = "close";
var CLOSING = "closing";
var LIST = "antilia-tabs-list";
var TAB = "antilia-tab";
var BUTTON = "antilia-tab-button";
var PANELS = "antilia-tabs-panels";
var PANEL = "antilia-tabs-panel";
var OVERFLOW = "antilia-tabs-overflow";
var OVERFLOW_BUTTON = "antilia-tabs-overflow-button";
var SUBMENU = "antilia-menu-submenu";
var ENTRY = "antilia-menu-submenu-link";
var ACTIONS = "antilia-tab-actions";
var CLOSER = "antilia-tab-close";
var MARK = "antilia-tab-mark";
var ENTRY_MARK = "antilia-tabs-overflow-mark";
var MODIFIED = "antilia-tab-modified";
var ON_REQUEST = "data-close-on-request";
var CONTROLS = `:scope > .${ACTIONS} :is(button, a, input, select, textarea, [tabindex]), :scope > .${CLOSER}`;
var CURRENT_CLASSES = "data-current-classes";
var LOAD = "data-load";
var MENU_X = "--antilia-menu-x";
var MENU_Y = "--antilia-menu-y";
var MENU_MAX_HEIGHT = "--antilia-menu-max-height";
var MARGIN = 4;
var choosing = /* @__PURE__ */ new WeakMap();
var taken = /* @__PURE__ */ new WeakSet();
var started = /* @__PURE__ */ new WeakMap();
function rootOf(node) {
  return node instanceof Element ? node.closest(`[${HOST}]`) : null;
}
function nowOf(root) {
  if (root.isConnected) {
    return root;
  }
  const now = root.id === "" ? null : root.ownerDocument.getElementById(root.id);
  return now?.hasAttribute(HOST) ? now : null;
}
function listOf(root) {
  return root.querySelector(`:scope > .${LIST}`);
}
function linksOf(root) {
  return Array.from(root.querySelectorAll(`:scope > .${LIST} > .${TAB} > a.${BUTTON}`));
}
function openLinksOf(root) {
  return linksOf(root).filter((link) => !link.parentElement?.hidden);
}
function keyOf(link) {
  return link.parentElement?.getAttribute("data-tab") ?? "";
}
function linkOf(root, key) {
  return linksOf(root).find((link) => keyOf(link) === key);
}
function shownOf(root) {
  const link = linksOf(root).find((each) => each.getAttribute("aria-selected") === "true");
  return link ? keyOf(link) : "";
}
function panelsOf(root) {
  return Array.from(root.querySelectorAll(`:scope > .${PANELS} > .${PANEL}`));
}
function panelOf(link) {
  return link.ownerDocument.getElementById(link.getAttribute("aria-controls") ?? "");
}
function menuOf(root) {
  const container = root.querySelector(`:scope > .${LIST} > .${OVERFLOW}`);
  const button = container?.querySelector(`.${OVERFLOW_BUTTON}`);
  const menu = container?.querySelector(`.${SUBMENU}`);
  return container && button && menu ? { container, button, menu } : null;
}
function entriesOf(menu) {
  const entries = Array.from(menu.querySelectorAll(`a.${ENTRY}`));
  return entries.filter((entry) => !entry.parentElement?.hidden);
}
function vertical(root) {
  return listOf(root)?.getAttribute("aria-orientation") === "vertical";
}
function settleStops(root) {
  const key = shownOf(root);
  for (const link of linksOf(root)) {
    const stop = keyOf(link) === key ? "0" : "-1";
    if (link.getAttribute("tabindex") !== stop) {
      link.setAttribute("tabindex", stop);
    }
  }
}
function show(root, key) {
  for (const link of linksOf(root)) {
    const chosen = keyOf(link) === key;
    link.setAttribute("aria-selected", String(chosen));
    link.tabIndex = chosen ? 0 : -1;
    link.parentElement?.toggleAttribute("data-selected", chosen);
    for (const control of link.parentElement?.querySelectorAll(CONTROLS) ?? []) {
      control.tabIndex = chosen ? 0 : -1;
    }
    const panel = panelOf(link);
    if (panel) {
      panel.hidden = !chosen;
    }
  }
  const parts = menuOf(root);
  if (parts) {
    const current = (parts.container.getAttribute(CURRENT_CLASSES) ?? "").split(/\s+/).filter(Boolean);
    for (const entry of entriesOf(parts.menu)) {
      const chosen = entry.getAttribute("data-tab") === key;
      for (const name of current) {
        entry.classList.toggle(name, chosen);
      }
      if (chosen) {
        entry.setAttribute("aria-current", "true");
      } else {
        entry.removeAttribute("aria-current");
      }
    }
  }
}
function reveal(page, root, link) {
  const list = listOf(root);
  const tab = link.parentElement;
  if (!list || !tab) {
    return;
  }
  const container = menuOf(root)?.container;
  const end = container && !container.hidden ? container.getBoundingClientRect() : null;
  const box = list.getBoundingClientRect();
  const at = tab.getBoundingClientRect();
  if (vertical(root)) {
    const bottom = end ? end.top : box.bottom;
    if (at.top < box.top) {
      list.scrollTop -= box.top - at.top;
    } else if (at.bottom > bottom) {
      list.scrollTop += at.bottom - bottom;
    }
  } else if (page.view.getComputedStyle(list).direction === "rtl") {
    const left = end ? end.right : box.left;
    if (at.right > box.right) {
      list.scrollLeft += at.right - box.right;
    } else if (at.left < left) {
      list.scrollLeft -= left - at.left;
    }
  } else {
    const right = end ? end.left : box.right;
    if (at.left < box.left) {
      list.scrollLeft -= box.left - at.left;
    } else if (at.right > right) {
      list.scrollLeft += at.right - right;
    }
  }
}
function choose(page, root, key, focus, from = shownOf(root)) {
  const link = linkOf(root, key);
  if (!link) {
    return;
  }
  if (focus) {
    link.focus({ preventScroll: true });
  }
  reveal(page, root, link);
  if (key === from) {
    return;
  }
  showLoading(root, link);
  const state = choosing.get(root) ?? { pending: 0, back: from, refused: false, last: key };
  if (state.pending === 0) {
    state.back = from;
    state.refused = false;
  }
  state.pending += 1;
  state.last = key;
  choosing.set(root, state);
  page.waiting.add(root);
  if (!page.adapter.fire(root, SELECT, { tab: key, from })) {
    state.pending -= 1;
    state.refused = true;
    settle(page, root, state);
  }
}
function showLoading(root, link) {
  show(root, keyOf(link));
  const panel = panelOf(link);
  if (panel?.hasAttribute(LOAD)) {
    panel.setAttribute("aria-busy", "true");
  }
}
function keepChosen(page) {
  for (const root of page.waiting) {
    const state = choosing.get(root);
    const now = nowOf(root);
    if (!state || state.pending === 0 || !now) {
      page.waiting.delete(root);
      continue;
    }
    const link = linkOf(now, state.last);
    if (link && !link.parentElement?.hidden && shownOf(now) !== state.last) {
      showLoading(now, link);
    }
  }
}
function settle(page, chooser, state) {
  if (state.pending > 0) {
    return;
  }
  page.waiting.delete(chooser);
  const root = nowOf(chooser);
  if (!state.refused || !root) {
    return;
  }
  state.refused = false;
  const active = root.ownerDocument.activeElement;
  const refused = linksOf(root).find((link) => link === active);
  const menu = menuOf(root);
  const inMenu = menu !== null && menu.container.contains(active);
  for (const panel of panelsOf(root)) {
    panel.removeAttribute("aria-busy");
  }
  const back = linkOf(root, state.back);
  if (back ? back.parentElement?.hidden : state.back !== "") {
    return;
  }
  show(root, state.back);
  if (back) {
    if (refused || inMenu) {
      back.focus({ preventScroll: true });
    }
    reveal(page, root, back);
  }
}
function callingOf(call, event) {
  return call.event === event && call.element instanceof HTMLElement && call.element.hasAttribute(HOST) ? call.element : null;
}
function onCall(page, call, phase) {
  onTabsCall(page, call, phase);
  if (phase !== "start") {
    keepChosen(page);
  }
}
function onTabsCall(page, call, phase) {
  const closed = callingOf(call, CLOSE);
  if (closed) {
    if (phase === "success") {
      taken.add(call);
    } else if (phase === "done" && !taken.has(call)) {
      reopen(page, closed, String(call.fields.tab ?? ""));
    }
    return;
  }
  const root = callingOf(call, SELECT);
  const state = root ? choosing.get(root) : void 0;
  if (!root || !state) {
    return;
  }
  if (phase === "success") {
    taken.add(call);
    const tab = call.fields.tab;
    state.back = tab === void 0 || tab === null ? "" : String(tab);
  } else if (phase === "done") {
    state.pending = Math.max(0, state.pending - 1);
    if (!taken.has(call)) {
      state.refused = true;
    }
    settle(page, root, state);
  }
}
function modifiedOf(link) {
  const said = link.parentElement?.getAttribute(MODIFIED_ATTRIBUTE);
  if (said === "true" || said === "false") {
    return said === "true";
  }
  const panel = panelOf(link);
  if (!panel) {
    return false;
  }
  return modifiedIn(panel);
}
function mark(link) {
  const tab = link.parentElement;
  const shown = link.querySelector(`:scope > .${MARK}`);
  if (!tab || !shown) {
    return;
  }
  const modified = modifiedOf(link);
  if (shown.hidden === modified) {
    shown.hidden = !modified;
  }
  if (tab.classList.contains(MODIFIED) !== modified) {
    tab.classList.toggle(MODIFIED, modified);
  }
  const root = rootOf(tab);
  const entryMark = root ? entryItemOf(root, keyOf(link))?.querySelector(`.${ENTRY_MARK}`) : null;
  if (entryMark && entryMark.hidden === modified) {
    entryMark.hidden = !modified;
  }
}
function onEdit(event) {
  let panel = event.target instanceof Element ? event.target.closest(`.${PANEL}`) : null;
  while (panel) {
    const root = panel.parentElement?.classList.contains(PANELS) ? panel.parentElement.parentElement : null;
    const link = root?.hasAttribute(HOST) ? linkOf(root, panel.getAttribute("data-tab") ?? "") : void 0;
    if (link) {
      mark(link);
    }
    panel = panel.parentElement?.closest(`.${PANEL}`) ?? null;
  }
}
function nextOf(root, key, keys = openLinksOf(root).map(keyOf)) {
  const at = keys.indexOf(key);
  const near = [...keys.slice(at + 1), ...keys.slice(0, Math.max(at, 0)).reverse()];
  return near.map((each) => linkOf(root, each)).find((link) => link && !link.parentElement?.hidden);
}
function entryItemOf(root, key) {
  const menu = menuOf(root)?.menu;
  const entries = menu ? Array.from(menu.querySelectorAll(`a.${ENTRY}`)) : [];
  return entries.find((each) => each.getAttribute("data-tab") === key)?.parentElement ?? null;
}
function hide(page, root, key, closed) {
  const link = linkOf(root, key);
  const tab = link?.parentElement;
  if (!link || !tab) {
    return;
  }
  tab.hidden = closed;
  const item = entryItemOf(root, key);
  if (item) {
    item.hidden = closed;
  }
  const panel = panelOf(link);
  if (panel && closed) {
    panel.hidden = true;
  }
  look(page, root);
}
function reopen(page, root, key) {
  if (linkOf(root, key)?.parentElement?.hidden) {
    hide(page, root, key, false);
  }
}
function close(page, root, link) {
  const tab = link.parentElement;
  if (!tab || tab.hidden || !tab.querySelector(`:scope > .${CLOSER}`)) {
    return;
  }
  const key = keyOf(link);
  const modified = modifiedOf(link);
  if (modified || tab.hasAttribute(ON_REQUEST)) {
    if (page.adapter.takes(root, CLOSING)) {
      page.adapter.fire(root, CLOSING, { tab: key, modified });
    }
    return;
  }
  if (!page.adapter.takes(root, CLOSE)) {
    return;
  }
  const active = root.ownerDocument.activeElement;
  const focused = tab.contains(active) || !!panelOf(link)?.contains(active);
  const shown = shownOf(root) === key;
  const next = shown ? nextOf(root, key) : void 0;
  hide(page, root, key, true);
  if (!page.adapter.fire(root, CLOSE, { tab: key })) {
    hide(page, root, key, false);
    return;
  }
  if (next) {
    choose(page, root, keyOf(next), focused);
  } else if (focused) {
    linkOf(root, shownOf(root))?.focus({ preventScroll: true });
  }
}
function closableOf(event) {
  const tab = event.target instanceof Element ? event.target.closest(`.${TAB}`) : null;
  const root = rootOf(tab);
  const link = tab?.querySelector(`:scope > a.${BUTTON}`);
  const closable = root && link && tab?.parentElement === listOf(root) && tab.querySelector(`:scope > .${CLOSER}`);
  return event.button === 1 && closable ? { root, link } : null;
}
function openMenu(page, root, at) {
  const parts = menuOf(root);
  if (!parts) {
    return;
  }
  if (page.open && page.open.menu !== parts.menu) {
    closeMenu(page, false);
  }
  const { button, menu } = parts;
  menu.hidden = false;
  button.setAttribute("aria-expanded", "true");
  page.open = { root, menu };
  place(page, button, menu);
  const entries = entriesOf(menu);
  const current = entries.find((entry) => entry.getAttribute("aria-current") === "true");
  const targets = { none: void 0, first: entries[0], last: entries.at(-1), current: current ?? entries[0] };
  targets[at]?.focus();
}
function place(page, button, menu) {
  const around = button.getBoundingClientRect();
  menu.style.setProperty(MENU_MAX_HEIGHT, "none");
  const width = menu.offsetWidth;
  const height = menu.offsetHeight;
  const below = page.view.innerHeight - around.bottom - MARGIN;
  const above = around.top - MARGIN;
  const x = Math.max(MARGIN, around.left + width > page.view.innerWidth - MARGIN ? around.right - width : around.left);
  let y = around.bottom;
  let room = below;
  if (height > below && above > below) {
    room = above;
    y = Math.max(MARGIN, around.top - height);
  }
  menu.style.setProperty(MENU_X, `${Math.round(x)}px`);
  menu.style.setProperty(MENU_Y, `${Math.round(y)}px`);
  menu.style.setProperty(MENU_MAX_HEIGHT, `${Math.max(0, Math.floor(room))}px`);
}
function closeMenu(page, focus) {
  if (!page.open) {
    return;
  }
  const { root, menu } = page.open;
  page.open = null;
  menu.hidden = true;
  const button = menuOf(root)?.button;
  button?.setAttribute("aria-expanded", "false");
  if (focus) {
    button?.focus();
  }
}
function measure(page, root) {
  const list = listOf(root);
  const container = menuOf(root)?.container;
  if (!list || !container || !root.isConnected) {
    return;
  }
  const { scrollLeft, scrollTop } = list;
  container.hidden = true;
  const overflows = vertical(root) ? list.scrollHeight > list.clientHeight + 1 : list.scrollWidth > list.clientWidth + 1;
  container.hidden = !overflows;
  list.scrollLeft = scrollLeft;
  list.scrollTop = scrollTop;
  if (!overflows && page.open?.root === root) {
    closeMenu(page, false);
  }
}
function look(page, root) {
  page.looked.add(root);
  if (!page.looking) {
    page.looking = true;
    page.view.requestAnimationFrame(() => {
      page.looking = false;
      const roots = Array.from(page.looked);
      page.looked.clear();
      roots.forEach((each) => measure(page, each));
    });
  }
}
function start(page, root) {
  const list = listOf(root);
  if (!list) {
    return;
  }
  if (page.sizes) {
    page.sizes.observe(list);
    for (const tab of list.querySelectorAll(`:scope > .${TAB}, :scope > .${OVERFLOW}`)) {
      page.sizes.observe(tab);
    }
  }
  page.stops.observe(list, { subtree: true, attributes: true, attributeFilter: ["tabindex"] });
  show(root, shownOf(root));
  linksOf(root).forEach(mark);
  measure(page, root);
  const shown = linkOf(root, shownOf(root));
  if (shown) {
    reveal(page, root, shown);
  }
}
function added(page, element) {
  const around = rootOf(element);
  const roots = new Set(around ? [around] : []);
  for (const root of element.querySelectorAll(`[${HOST}]`)) {
    roots.add(root);
  }
  roots.forEach((root) => start(page, root));
}
function removing(page, element) {
  if (page.open && element.contains(page.open.menu)) {
    page.open = null;
  }
  const root = element.classList.contains(TAB) ? rootOf(element) : null;
  const link = element.querySelector(`:scope > a.${BUTTON}`);
  if (root && link && element.parentElement === listOf(root) && link.getAttribute("aria-selected") === "true") {
    const key = keyOf(link);
    const keys = openLinksOf(root).map(keyOf);
    const focused = element.contains(root.ownerDocument.activeElement);
    queueMicrotask(() => {
      const next = !linkOf(root, key) && root.isConnected ? nextOf(root, key, keys) : void 0;
      if (next) {
        choose(page, root, keyOf(next), focused, key);
      }
    });
  }
  if (!page.sizes) {
    return;
  }
  const roots = element.hasAttribute(HOST) ? [element] : Array.from(element.querySelectorAll(`[${HOST}]`));
  for (const root2 of roots) {
    for (const watched of root2.querySelectorAll(`:scope > .${LIST}, :scope > .${LIST} > *`)) {
      page.sizes.unobserve(watched);
    }
  }
}
function plain(event) {
  return event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey;
}
function onClick(page, event) {
  const target = event.target instanceof Element ? event.target : null;
  if (page.open && !page.open.menu.contains(target) && !menuOf(page.open.root)?.button.contains(target)) {
    closeMenu(page, false);
  }
  const root = rootOf(target);
  if (!root || event.defaultPrevented) {
    return;
  }
  const parts = menuOf(root);
  if (parts && parts.button.contains(target)) {
    event.preventDefault();
    if (page.open?.menu === parts.menu) {
      closeMenu(page, true);
    } else {
      openMenu(page, root, event.detail === 0 ? "current" : "none");
    }
    return;
  }
  const closer = target?.closest(`.${CLOSER}`);
  const closing = closer?.parentElement?.querySelector(`:scope > a.${BUTTON}`);
  if (closer && closing && closer.parentElement?.parentElement === listOf(root)) {
    event.preventDefault();
    close(page, root, closing);
    return;
  }
  const link = target?.closest(`a.${BUTTON}, a.${ENTRY}`);
  if (!link || !page.adapter.takes(root, SELECT) || !plain(event) || rootOf(link) !== root) {
    return;
  }
  const key = link.classList.contains(ENTRY) ? link.getAttribute("data-tab") ?? "" : keyOf(link);
  if (!linkOf(root, key) || linkOf(root, key)?.parentElement?.hidden) {
    return;
  }
  event.preventDefault();
  if (link.classList.contains(ENTRY)) {
    closeMenu(page, false);
  }
  choose(page, root, key, true);
}
function onKey(page, event) {
  const target = event.target instanceof HTMLElement ? event.target : null;
  const root = rootOf(target);
  if (!root || !target || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) {
    return;
  }
  const parts = menuOf(root);
  if (parts && target === parts.button) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      openMenu(page, root, event.key === "ArrowDown" ? "first" : "last");
    } else if (event.key === "Escape" && page.open?.menu === parts.menu) {
      event.preventDefault();
      closeMenu(page, true);
    }
    return;
  }
  if (parts && target.classList.contains(ENTRY) && parts.menu.contains(target)) {
    const entries = entriesOf(parts.menu);
    const at2 = entries.indexOf(target);
    const to2 = {
      ArrowDown: (at2 + 1) % entries.length,
      ArrowUp: (at2 - 1 + entries.length) % entries.length,
      Home: 0,
      End: entries.length - 1
    };
    if (event.key in to2) {
      event.preventDefault();
      entries[to2[event.key]]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeMenu(page, true);
    } else if (event.key === "Tab") {
      closeMenu(page, false);
    } else if (event.key === " ") {
      event.preventDefault();
      target.click();
    }
    return;
  }
  if (!target.classList.contains(BUTTON) || target.getAttribute("role") !== "tab") {
    return;
  }
  if (event.key === "Delete" && target.parentElement?.querySelector(`:scope > .${CLOSER}`) && rootOf(target) === root) {
    event.preventDefault();
    close(page, root, target);
    return;
  }
  const links = openLinksOf(root);
  const at = links.indexOf(target);
  if (at < 0) {
    return;
  }
  const down = vertical(root);
  const rtl = !down && page.view.getComputedStyle(target).direction === "rtl";
  const next = down ? "ArrowDown" : rtl ? "ArrowLeft" : "ArrowRight";
  const previous = down ? "ArrowUp" : rtl ? "ArrowRight" : "ArrowLeft";
  let to = -1;
  if (event.key === next) {
    to = (at + 1) % links.length;
  } else if (event.key === previous) {
    to = (at - 1 + links.length) % links.length;
  } else if (event.key === "Home") {
    to = 0;
  } else if (event.key === "End") {
    to = links.length - 1;
  }
  const link = links[to];
  if (!link) {
    return;
  }
  event.preventDefault();
  if (page.adapter.takes(root, SELECT)) {
    choose(page, root, keyOf(link), true);
  } else {
    link.focus();
  }
}
function startTabs(adapter, document = window.document) {
  const running = started.get(document);
  if (running) {
    return running;
  }
  const view = document.defaultView ?? window;
  const page = {
    adapter,
    view,
    open: null,
    looked: /* @__PURE__ */ new Set(),
    looking: false,
    sizes: null,
    stops: new view.MutationObserver((records) => {
      const roots = new Set(records.map((record) => rootOf(record.target)));
      roots.forEach((root) => root && settleStops(root));
    }),
    waiting: /* @__PURE__ */ new Set()
  };
  if (typeof view.ResizeObserver === "function") {
    page.sizes = new view.ResizeObserver((entries) => {
      for (const entry of entries) {
        const root = rootOf(entry.target);
        if (root) {
          look(page, root);
        }
      }
    });
  }
  const listening = new AbortController();
  const options = { signal: listening.signal };
  document.addEventListener("click", (event) => onClick(page, event), options);
  document.addEventListener("keydown", (event) => onKey(page, event), options);
  document.addEventListener("auxclick", (event) => {
    const closable = closableOf(event);
    if (closable && !event.defaultPrevented) {
      event.preventDefault();
      close(page, closable.root, closable.link);
    }
  }, options);
  document.addEventListener("mousedown", (event) => {
    if (closableOf(event)) {
      event.preventDefault();
    }
  }, options);
  document.addEventListener("input", onEdit, options);
  document.addEventListener("change", onEdit, options);
  view.addEventListener("scroll", (event) => {
    if (page.open && !(event.target instanceof Node && page.open.menu.contains(event.target))) {
      closeMenu(page, false);
    }
  }, { capture: true, signal: listening.signal });
  view.addEventListener("resize", () => closeMenu(page, false), options);
  const unsubscribe = [
    adapter.onCall((call, phase) => onCall(page, call, phase)),
    adapter.onNodeAdded((element) => added(page, element)),
    adapter.onNodeRemoving((element) => removing(page, element))
  ];
  for (const root of document.querySelectorAll(`[${HOST}]`)) {
    start(page, root);
  }
  const stop = () => {
    if (started.get(document) === stop) {
      started.delete(document);
      listening.abort();
      page.sizes?.disconnect();
      page.stops.disconnect();
      unsubscribe.forEach((each) => each());
    }
  };
  started.set(document, stop);
  return stop;
}
export {
  CLOSE,
  CLOSING,
  MARGIN,
  SELECT,
  startTabs
};
