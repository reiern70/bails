/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/shared/listbox.ts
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
function copied(template, at) {
  const part = template?.content.children[at];
  return part instanceof HTMLElement ? template.ownerDocument.importNode(part, true) : null;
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
      const values = kind.values(host);
      if (values) {
        sent.set(call, values);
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

// src/date-picker.ts
var HOST = "data-antilia-datepicker";
var PATTERN = "data-pattern";
var AM = "data-am";
var PM = "data-pm";
var STEP = "data-step";
var FIRST_DAY = "data-first-day";
var MIN = "data-min";
var MAX = "data-max";
var DAY_LABEL = "data-day-label";
var MONTH_TITLE = "data-month-title";
var YEARS_TITLE = "data-years-title";
var OUTSIDE_CLASS = "data-outside-class";
var NATIVE = "antilia-datepicker-native";
var FIELD = "antilia-datepicker-field";
var TEXT = "antilia-datepicker-text";
var TOGGLE = "antilia-datepicker-toggle";
var POPUP = "antilia-datepicker-popup";
var PREVIOUS = "antilia-datepicker-previous";
var TITLE = "antilia-datepicker-title";
var NEXT = "antilia-datepicker-next";
var BODY = "antilia-datepicker-body";
var DAY = "antilia-datepicker-day";
var MONTH = "antilia-datepicker-month";
var YEAR = "antilia-datepicker-year";
var HOUR = "antilia-datepicker-hour";
var MINUTE = "antilia-datepicker-minute";
var PERIOD = "antilia-datepicker-period";
var TODAY = "antilia-datepicker-today";
var CLEAR = "antilia-datepicker-clear";
var CLOSE = "antilia-datepicker-close";
var TIME = "antilia-datepicker-time";
var OPEN = "antilia-datepicker-open";
var UP = "antilia-datepicker-up";
var INVALID = "antilia-datepicker-invalid";
var RAISED = "antilia-datepicker-raised";
var PART_DAYS = 0;
var PART_MONTHS = 1;
var PART_MONTH = 2;
var PART_YEARS = 3;
var PART_YEAR = 4;
var MARGIN = 8;
var GAP = 4;
var YEARS = 12;
var COLUMNS = 3;
var WEEKS = 6;
var FIRST = { year: 1, month: 1, day: 1 };
var LAST = { year: 9999, month: 12, day: 31 };
var TOKENS = ["yyyy", "MM", "dd", "HH", "hh", "mm", "a"];
var WATCHED = [
  "hidden",
  "class",
  "style",
  "value",
  "tabindex",
  "disabled",
  "readonly",
  "aria-hidden",
  "aria-label",
  "aria-labelledby",
  "aria-expanded",
  "aria-invalid",
  "id",
  HOST,
  MIN,
  MAX
];
var pages = /* @__PURE__ */ new WeakMap();
var started = /* @__PURE__ */ new WeakMap();
var drawn = /* @__PURE__ */ new WeakMap();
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
  const input = host.querySelector(`:scope > input.${NATIVE}`);
  const field = host.querySelector(`:scope > .${FIELD}`);
  const text = field?.querySelector(`:scope > input.${TEXT}`) ?? null;
  const toggle = field?.querySelector(`:scope > button.${TOGGLE}`) ?? null;
  const popup = host.querySelector(`:scope > .${POPUP}`);
  const previous = popup?.querySelector(`button.${PREVIOUS}`) ?? null;
  const title = popup?.querySelector(`button.${TITLE}`) ?? null;
  const next = popup?.querySelector(`button.${NEXT}`) ?? null;
  const body = popup?.querySelector(`.${BODY}`) ?? null;
  if (!input || !field || !text || !toggle || !popup || !previous || !title || !next || !body) {
    return null;
  }
  return {
    input,
    field,
    text,
    toggle,
    popup,
    previous,
    title,
    next,
    body,
    hour: popup.querySelector(`input.${HOUR}`),
    minute: popup.querySelector(`input.${MINUTE}`),
    period: popup.querySelector(`button.${PERIOD}`),
    template: host.querySelector(":scope > template")
  };
}
function memoryOf(host) {
  const { memories } = stateOf(host);
  const key = keyOf(host);
  let memory = memories.get(key);
  if (!memory) {
    const parts = partsOf(host);
    memory = {
      open: false,
      view: "days",
      focus: today(),
      text: parts?.text.value ?? "",
      written: parts?.text.value ?? "",
      hour: "",
      minute: "",
      pm: false,
      outside: false,
      unreadable: false,
      renderedValue: null,
      renderedText: null,
      renderedInvalid: false,
      accepted: parts ? [parts.input.value] : [],
      pending: 0,
      refused: false
    };
    memories.set(key, memory);
  }
  return memory;
}
function daysIn(year, month) {
  if (month === 2) {
    return year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0) ? 29 : 28;
  }
  return [4, 6, 9, 11].includes(month) ? 30 : 31;
}
function ordinal(day) {
  const year = day.year - (day.month <= 2 ? 1 : 0);
  const era = Math.floor(year / 400);
  const ofEra = year - era * 400;
  const ofYear = Math.floor((153 * ((day.month + 9) % 12) + 2) / 5) + day.day - 1;
  const days = ofEra * 365 + Math.floor(ofEra / 4) - Math.floor(ofEra / 100) + ofYear;
  return era * 146097 + days - 719468;
}
function dayOf(number) {
  const shifted = number + 719468;
  const era = Math.floor(shifted / 146097);
  const days = shifted - era * 146097;
  const ofEra = Math.floor((days - Math.floor(days / 1460) + Math.floor(days / 36524) - Math.floor(days / 146096)) / 365);
  const ofYear = days - (365 * ofEra + Math.floor(ofEra / 4) - Math.floor(ofEra / 100));
  const shiftedMonth = Math.floor((5 * ofYear + 2) / 153);
  const month = shiftedMonth < 10 ? shiftedMonth + 3 : shiftedMonth - 9;
  return {
    year: ofEra + era * 400 + (month <= 2 ? 1 : 0),
    month,
    day: ofYear - Math.floor((153 * shiftedMonth + 2) / 5) + 1
  };
}
function weekday(day) {
  return ((ordinal(day) + 4) % 7 + 7) % 7;
}
function addDays(day, days) {
  return clamp(dayOf(ordinal(day) + days), FIRST, LAST);
}
function addMonths(day, months) {
  const index = day.year * 12 + (day.month - 1) + months;
  const year = Math.floor(index / 12);
  const month = index - year * 12 + 1;
  if (year < FIRST.year) {
    return FIRST;
  }
  if (year > LAST.year) {
    return LAST;
  }
  return { year, month, day: Math.min(day.day, daysIn(year, month)) };
}
function clamp(day, from, to) {
  if (ordinal(day) < ordinal(from)) {
    return from;
  }
  return ordinal(day) > ordinal(to) ? to : day;
}
function sameDay(one, other) {
  return one.year === other.year && one.month === other.month && one.day === other.day;
}
function seconds(moment) {
  return ordinal(moment) * 86400 + moment.hour * 3600 + moment.minute * 60 + moment.second;
}
function digits(number, count = 2) {
  return String(number).padStart(count, "0");
}
function iso(moment, time) {
  const date = `${digits(moment.year, 4)}-${digits(moment.month)}-${digits(moment.day)}`;
  if (!time) {
    return date;
  }
  const second = moment.second === 0 ? "" : `:${digits(moment.second)}`;
  return `${date}T${digits(moment.hour)}:${digits(moment.minute)}${second}`;
}
function parseIso(text, time) {
  const found = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2})(?::(\d{2}))?)?$/.exec(text);
  if (!found || found[4] === void 0 === time) {
    return null;
  }
  const [year, month, day, hour, minute, second] = found.slice(1).map((part) => Number(part ?? "0"));
  if (year < 1 || month < 1 || month > 12 || day < 1 || day > daysIn(year, month)) {
    return null;
  }
  if (hour > 23 || minute > 59 || second > 59) {
    return null;
  }
  return { year, month, day, hour, minute, second };
}
function now() {
  const clock = /* @__PURE__ */ new Date();
  return {
    year: clock.getFullYear(),
    month: clock.getMonth() + 1,
    day: clock.getDate(),
    hour: clock.getHours(),
    minute: clock.getMinutes(),
    second: 0
  };
}
function today() {
  const { year, month, day } = now();
  return { year, month, day };
}
function isTime(host) {
  return host.classList.contains(TIME);
}
function boundsOf(host) {
  const time = isTime(host);
  const read = (name) => {
    const text = host.getAttribute(name);
    return text === null ? null : parseIso(text, time);
  };
  return [read(MIN), read(MAX)];
}
function rangeOf(host) {
  const [min, max] = boundsOf(host);
  return [min ? clamp(min, FIRST, LAST) : FIRST, max ? clamp(max, FIRST, LAST) : LAST];
}
function offered(host, day) {
  const [from, to] = rangeOf(host);
  return ordinal(day) >= ordinal(from) && ordinal(day) <= ordinal(to);
}
function names(parts, name) {
  const list = parts.template?.content.querySelector(`ol[${name}]`);
  return list ? Array.from(list.children, (item) => item.textContent ?? "") : [];
}
function filled(text, values) {
  return text.replace(/\{(\w+)\}/g, (whole, name) => values[name] ?? whole);
}
function walk(pattern, each) {
  let rest = pattern;
  while (rest !== "") {
    const token = TOKENS.find((candidate) => rest.startsWith(candidate));
    if (token) {
      each(token, "");
      rest = rest.slice(token.length);
    } else {
      const literal = Array.from(rest)[0];
      each(null, literal);
      rest = rest.slice(literal.length);
    }
  }
}
function format(host, moment) {
  let out = "";
  walk(host.getAttribute(PATTERN) ?? "", (token, literal) => {
    switch (token) {
      case "yyyy":
        out += digits(moment.year, 4);
        break;
      case "MM":
        out += digits(moment.month);
        break;
      case "dd":
        out += digits(moment.day);
        break;
      case "HH":
        out += digits(moment.hour);
        break;
      case "hh":
        out += digits((moment.hour + 11) % 12 + 1);
        break;
      case "mm":
        out += digits(moment.minute);
        break;
      case "a":
        out += host.getAttribute(moment.hour < 12 ? AM : PM) ?? "";
        break;
      default:
        out += literal;
    }
  });
  return out;
}
function letters(text) {
  return text.normalize("NFD").replace(/[^\p{L}]/gu, "").toLocaleLowerCase();
}
function parseTyped(host, text) {
  const time = isTime(host);
  const order = [];
  walk(host.getAttribute(PATTERN) ?? "", (token) => {
    if (token && token !== "a") {
      order.push(token);
    }
  });
  const numbers = text.match(/\d+/g) ?? [];
  const words = letters(text);
  const am = letters(host.getAttribute(AM) ?? "");
  const pm = letters(host.getAttribute(PM) ?? "");
  const wanted = time ? [order.length - 1, order.length] : [order.length];
  if (!wanted.includes(numbers.length) || words !== "" && words !== am && words !== pm) {
    return null;
  }
  const moment = { year: 0, month: 0, day: 0, hour: 0, minute: 0, second: 0 };
  order.forEach((token, at) => {
    const number = numbers[at];
    if (number === void 0) {
      return;
    }
    const value = Number(number);
    switch (token) {
      case "yyyy":
        moment.year = number.length <= 2 ? 2e3 + value : value;
        break;
      case "MM":
        moment.month = value;
        break;
      case "dd":
        moment.day = value;
        break;
      case "mm":
        moment.minute = value;
        break;
      default:
        moment.hour = value;
    }
  });
  if (words !== "" && words === pm && moment.hour >= 1 && moment.hour <= 12) {
    moment.hour = moment.hour % 12 + 12;
  } else if (words !== "" && words === am && moment.hour >= 1 && moment.hour <= 12) {
    moment.hour %= 12;
  } else if (words !== "") {
    return null;
  }
  return parseIso(iso(moment, time), time);
}
function valueOf(host, parts) {
  return parseIso(parts.input.value, isTime(host));
}
function stepOf(host) {
  const step = Number(host.getAttribute(STEP) ?? "1");
  return Number.isInteger(step) && step >= 1 && step <= 59 ? step : 1;
}
function onClock(host, memory, day) {
  const twelve = memory.hour !== "" && host.querySelector(`button.${PERIOD}`) !== null;
  let hour = Number(memory.hour);
  let minute = Number(memory.minute);
  if (memory.hour === "" || !Number.isInteger(hour) || !Number.isInteger(minute)) {
    const time = now();
    const step = stepOf(host);
    const rounded = Math.round(time.minute / step) * step;
    hour = time.hour + Math.floor(rounded / 60);
    minute = rounded % 60;
    if (hour > 23) {
      hour = 23;
      minute = 59 - 59 % step;
    }
  } else if (twelve) {
    hour = hour % 12 + (memory.pm ? 12 : 0);
  }
  return { ...day, hour: Math.min(Math.max(hour, 0), 23), minute: Math.min(Math.max(minute, 0), 59), second: 0 };
}
function clockOf(host, memory, moment) {
  const twelve = host.querySelector(`button.${PERIOD}`) !== null;
  if (!moment) {
    memory.hour = "";
    memory.minute = "";
    memory.pm = false;
    return;
  }
  memory.hour = digits(twelve ? (moment.hour + 11) % 12 + 1 : moment.hour);
  memory.minute = digits(moment.minute);
  memory.pm = moment.hour >= 12;
}
function outOfRange(host, moment) {
  const [min, max] = boundsOf(host);
  return min !== null && seconds(moment) < seconds(min) || max !== null && seconds(moment) > seconds(max);
}
function write(host, parts, moment, unreadable = "") {
  const memory = memoryOf(host);
  const value = moment ? iso(moment, isTime(host)) : "";
  memory.text = moment ? format(host, moment) : unreadable;
  memory.written = memory.text;
  memory.outside = moment !== null && outOfRange(host, moment);
  memory.unreadable = moment === null && unreadable !== "";
  if (isTime(host)) {
    clockOf(host, memory, moment);
  }
  const change = parts.input.value !== value;
  if (change) {
    parts.input.value = value;
  }
  restore(host);
  if (change) {
    changed(parts.input);
  }
}
function restore(host) {
  const parts = partsOf(host);
  if (!parts) {
    return;
  }
  const memory = memoryOf(host);
  const { input, text, toggle, popup } = parts;
  if (memory.renderedValue !== input.defaultValue || memory.renderedText !== text.defaultValue) {
    memory.renderedValue = input.defaultValue;
    memory.renderedText = text.defaultValue;
    memory.renderedInvalid = host.classList.contains(INVALID) && !memory.outside && !memory.unreadable;
    memory.text = text.defaultValue;
    memory.written = text.defaultValue;
    memory.outside = false;
    memory.unreadable = false;
    if (isTime(host)) {
      clockOf(host, memory, valueOf(host, parts));
    }
    if (memory.pending === 0) {
      memory.accepted = [input.value];
    }
  }
  set(input, "tabindex", "-1");
  set(input, "aria-hidden", "true");
  named(Array.from(input.labels ?? []), host, [text, popup]);
  if (text.value !== memory.text) {
    text.value = memory.text;
  }
  const invalid = memory.renderedInvalid || memory.outside || memory.unreadable;
  if (host.classList.contains(INVALID) !== invalid) {
    host.classList.toggle(INVALID, invalid);
  }
  set(text, "aria-invalid", invalid ? "true" : null);
  const open2 = memory.open && !text.disabled && !text.readOnly && host.isConnected;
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
  if (open2) {
    draw(host, parts, memory);
    drawClock(host, parts, memory);
    const button = popup.querySelector(`button.${TODAY}`);
    const off = !offered(host, today());
    if (button && button.disabled !== off) {
      button.disabled = off;
    }
    showPopup(host, parts, true);
    queueMicrotask(() => {
      const page = host.ownerDocument;
      const active = page.activeElement;
      const again = partsOf(host);
      if (again && memory.open && stateOf(host).current === host && (active === null || active === page.body)) {
        focusActive(again);
      }
    });
  } else {
    showPopup(host, parts, false);
  }
  settled(host);
}
function showPopup(host, parts, open2) {
  const { popup } = parts;
  if (!open2) {
    if (popup.hasAttribute("popover") && popup.matches(":popover-open")) {
      popup.hidePopover();
    }
    if (!popup.hidden) {
      popup.hidden = true;
    }
    if (popup.classList.contains(RAISED)) {
      popup.classList.remove(RAISED);
    }
    style(popup, "left", null);
    style(popup, "top", null);
    style(popup, "line-height", null);
    if (host.classList.contains(UP)) {
      host.classList.remove(UP);
    }
    return;
  }
  if (popup.hidden) {
    popup.hidden = false;
  }
  if (popup.hasAttribute("popover") && !popup.matches(":popover-open")) {
    popup.showPopover();
  }
  if (!popup.classList.contains(RAISED)) {
    popup.classList.add(RAISED);
  }
  const height = viewOf(host).getComputedStyle(host).lineHeight;
  style(popup, "line-height", height.endsWith("px") ? height : null);
  placePopup(host, parts);
}
function placePopup(host, parts) {
  const field = parts.field.getBoundingClientRect();
  const box = parts.popup.getBoundingClientRect();
  const view = viewOf(host);
  const below = view.innerHeight - field.bottom - GAP - MARGIN;
  const above = field.top - GAP - MARGIN;
  const up = box.height > below && above > below;
  const top = up ? Math.max(MARGIN, field.top - GAP - box.height) : field.bottom + GAP;
  const left = Math.max(MARGIN, Math.min(field.left, view.innerWidth - MARGIN - box.width));
  style(parts.popup, "left", `${Math.round(left)}px`);
  style(parts.popup, "top", `${Math.round(top)}px`);
  if (host.classList.contains(UP) !== up) {
    host.classList.toggle(UP, up);
  }
}
function draw(host, parts, memory) {
  const value = valueOf(host, parts);
  const day = today();
  const [from, to] = rangeOf(host);
  const key = [
    memory.view,
    iso({ ...memory.focus, hour: 0, minute: 0, second: 0 }, false),
    parts.input.value,
    iso({ ...day, hour: 0, minute: 0, second: 0 }, false),
    ordinal(from),
    ordinal(to)
  ].join(" ");
  if (drawn.get(parts.body) === key && parts.body.firstElementChild) {
    return;
  }
  drawn.set(parts.body, key);
  set(parts.body, "data-view", memory.view);
  if (memory.view === "days") {
    drawDays(host, parts, memory, value, day);
  } else if (memory.view === "months") {
    drawMonths(host, parts, memory, value);
  } else {
    drawYears(host, parts, memory, value);
  }
}
function capitalized(parts, text) {
  const [first = ""] = text;
  const lang = parts.text.closest("[lang]")?.getAttribute("lang") || void 0;
  let upper;
  try {
    upper = first.toLocaleUpperCase(lang);
  } catch {
    upper = first.toUpperCase();
  }
  return upper + text.slice(first.length);
}
function header(parts, host, title, previous, next, choose) {
  if (parts.title.textContent !== title) {
    parts.title.textContent = title;
  }
  const label = (button, name) => {
    const text = host.getAttribute(name) ?? "";
    set(button, "aria-label", text);
    set(button, "title", text);
  };
  label(parts.previous, previous);
  label(parts.next, next);
  set(parts.title, "title", choose === null ? null : host.getAttribute(choose) ?? "");
  parts.title.disabled = choose === null;
}
function monthTitle(host, parts, day) {
  return filled(host.getAttribute(MONTH_TITLE) ?? "{month} {year}", {
    month: names(parts, "data-months")[day.month - 1] ?? String(day.month),
    year: String(day.year)
  });
}
function drawDays(host, parts, memory, value, present) {
  const focus = memory.focus;
  header(
    parts,
    host,
    capitalized(parts, monthTitle(host, parts, focus)),
    "data-previous-month",
    "data-next-month",
    "data-choose-month"
  );
  const table = copied(parts.template, PART_DAYS);
  const headRow = table?.querySelector("thead tr");
  const heading = headRow?.querySelector("th");
  const body = table?.querySelector("tbody");
  const row = body?.querySelector("tr");
  const cell = row?.querySelector("td");
  if (!table || !headRow || !heading || !body || !row || !cell) {
    parts.body.replaceChildren();
    return;
  }
  heading.remove();
  cell.remove();
  row.remove();
  set(table, "aria-labelledby", parts.title.id || null);
  const first = Number(host.getAttribute(FIRST_DAY) ?? "0");
  const long = names(parts, "data-weekdays");
  const short = names(parts, "data-weekdays-short");
  const months = names(parts, "data-months");
  for (let at = 0; at < 7; at += 1) {
    const day2 = (first + at) % 7;
    const th = heading.cloneNode(true);
    th.setAttribute("abbr", long[day2] ?? "");
    th.textContent = short[day2] ?? "";
    headRow.append(th);
  }
  const outside = (host.getAttribute(OUTSIDE_CLASS) ?? "").split(/\s+/).filter((name) => name !== "");
  const label = host.getAttribute(DAY_LABEL) ?? "{weekday} {day} {month} {year}";
  const start = { year: focus.year, month: focus.month, day: 1 };
  let day = addDays(start, -((weekday(start) - first + 7) % 7));
  for (let week = 0; week < WEEKS; week += 1) {
    const tr = row.cloneNode(false);
    for (let at = 0; at < 7; at += 1) {
      const td = cell.cloneNode(true);
      const button = td.querySelector("button");
      if (!button) {
        continue;
      }
      const chosen = value !== null && sameDay(value, day);
      button.setAttribute("data-value", iso({ ...day, hour: 0, minute: 0, second: 0 }, false));
      button.setAttribute(
        "aria-label",
        filled(label, {
          weekday: long[weekday(day)] ?? "",
          day: String(day.day),
          month: months[day.month - 1] ?? "",
          year: String(day.year)
        })
      );
      button.textContent = String(day.day);
      button.tabIndex = sameDay(day, focus) ? 0 : -1;
      button.setAttribute("aria-pressed", chosen ? "true" : "false");
      td.setAttribute("aria-selected", chosen ? "true" : "false");
      if (sameDay(day, present)) {
        button.setAttribute("aria-current", "date");
      }
      if (day.month !== focus.month) {
        button.classList.add(...outside);
      }
      if (!offered(host, day)) {
        button.setAttribute("aria-disabled", "true");
      }
      tr.append(td);
      day = dayOf(ordinal(day) + 1);
    }
    body.append(tr);
  }
  parts.body.replaceChildren(table);
}
function drawMonths(host, parts, memory, value) {
  const focus = memory.focus;
  header(parts, host, String(focus.year), "data-previous-year", "data-next-year", "data-choose-year");
  const box = copied(parts.template, PART_MONTHS);
  const proto = copied(parts.template, PART_MONTH);
  if (!box || !proto) {
    parts.body.replaceChildren();
    return;
  }
  const short = names(parts, "data-months-short");
  const [from, to] = rangeOf(host);
  for (let month = 1; month <= 12; month += 1) {
    const button = proto.cloneNode(true);
    const first = { year: focus.year, month, day: 1 };
    const last = { year: focus.year, month, day: daysIn(focus.year, month) };
    button.setAttribute("data-value", String(month));
    button.setAttribute("aria-label", monthTitle(host, parts, first));
    button.textContent = short[month - 1] ?? String(month);
    button.tabIndex = month === focus.month ? 0 : -1;
    button.setAttribute("aria-pressed", value?.year === focus.year && value.month === month ? "true" : "false");
    if (ordinal(last) < ordinal(from) || ordinal(first) > ordinal(to)) {
      button.setAttribute("aria-disabled", "true");
    }
    box.append(button);
  }
  parts.body.replaceChildren(box);
}
function firstYear(year) {
  return year - (year - 1) % YEARS;
}
function drawYears(host, parts, memory, value) {
  const focus = memory.focus;
  const start = firstYear(focus.year);
  const end = Math.min(start + YEARS - 1, LAST.year);
  const title = filled(host.getAttribute(YEARS_TITLE) ?? "{first} – {last}", {
    first: String(start),
    last: String(end)
  });
  header(parts, host, title, "data-previous-years", "data-next-years", null);
  const box = copied(parts.template, PART_YEARS);
  const proto = copied(parts.template, PART_YEAR);
  if (!box || !proto) {
    parts.body.replaceChildren();
    return;
  }
  const [from, to] = rangeOf(host);
  for (let year = start; year <= end; year += 1) {
    const button = proto.cloneNode(true);
    button.setAttribute("data-value", String(year));
    button.textContent = String(year);
    button.tabIndex = year === focus.year ? 0 : -1;
    button.setAttribute("aria-pressed", value?.year === year ? "true" : "false");
    if (year < from.year || year > to.year) {
      button.setAttribute("aria-disabled", "true");
    }
    box.append(button);
  }
  parts.body.replaceChildren(box);
}
function drawClock(host, parts, memory) {
  const active = host.ownerDocument.activeElement;
  if (parts.hour && active !== parts.hour && parts.hour.value !== memory.hour) {
    parts.hour.value = memory.hour;
  }
  if (parts.minute && active !== parts.minute && parts.minute.value !== memory.minute) {
    parts.minute.value = memory.minute;
  }
  if (parts.period) {
    const word = host.getAttribute(memory.pm ? PM : AM) ?? "";
    if (parts.period.textContent !== word) {
      parts.period.textContent = word;
    }
    set(parts.period, "data-pm", memory.pm ? "true" : "false");
  }
}
function focusActive(parts) {
  parts.body.querySelector('[tabindex="0"]')?.focus({ preventScroll: true });
}
function open(host) {
  const parts = partsOf(host);
  if (!parts || parts.text.disabled || parts.text.readOnly) {
    return;
  }
  const state = stateOf(host);
  if (state.current && state.current !== host) {
    close(state.current, false);
  }
  const memory = memoryOf(host);
  const [from, to] = rangeOf(host);
  const value = valueOf(host, parts);
  memory.focus = clamp(value ?? today(), from, to);
  memory.view = "days";
  memory.open = true;
  if (isTime(host)) {
    clockOf(host, memory, value ?? onClock(host, { ...memory, hour: "" }, memory.focus));
  }
  state.current = host;
  restore(host);
  focusActive(parts);
}
function close(host, focus) {
  const memory = memoryOf(host);
  memory.open = false;
  const state = stateOf(host);
  if (state.current === host) {
    state.current = null;
  }
  restore(host);
  const parts = focus ? partsOf(host) : null;
  if (parts && !parts.text.disabled) {
    parts.text.focus({ preventScroll: true });
  }
}
function moveTo(host, parts, day) {
  const memory = memoryOf(host);
  memory.focus = clamp(day, FIRST, LAST);
  restore(host);
  focusActive(parts);
}
function chooseDay(host, parts, day) {
  if (!offered(host, day)) {
    return;
  }
  const memory = memoryOf(host);
  memory.focus = day;
  if (!isTime(host)) {
    write(host, parts, { ...day, hour: 0, minute: 0, second: 0 });
    close(host, true);
    return;
  }
  write(host, parts, onClock(host, memory, day));
  parts.hour?.focus({ preventScroll: true });
}
function commitTyped(host, parts) {
  const memory = memoryOf(host);
  const typed = parts.text.value.trim();
  if (typed === memory.written) {
    return false;
  }
  const moment = typed === "" ? null : parseTyped(host, typed);
  write(host, parts, moment, moment === null ? typed : "");
  return true;
}
function commitClock(host, parts) {
  const memory = memoryOf(host);
  memory.hour = parts.hour?.value ?? "";
  memory.minute = parts.minute?.value ?? "";
  if (memory.hour === "") {
    return;
  }
  const day = valueOf(host, parts) ?? memory.focus;
  write(host, parts, onClock(host, memory, day));
}
function focusables(parts) {
  return Array.from(parts.popup.querySelectorAll("button, input")).filter(
    (element) => !element.disabled && element.tabIndex >= 0 && element.getClientRects().length > 0
  );
}
function bodyKey(event, host, parts, target) {
  const memory = memoryOf(host);
  const focus = memory.focus;
  if (memory.view === "days" && target.classList.contains(DAY)) {
    const first = Number(host.getAttribute(FIRST_DAY) ?? "0");
    const offset = (weekday(focus) - first + 7) % 7;
    const moves = {
      ArrowLeft: () => addDays(focus, -1),
      ArrowRight: () => addDays(focus, 1),
      ArrowUp: () => addDays(focus, -7),
      ArrowDown: () => addDays(focus, 7),
      Home: () => addDays(focus, -offset),
      End: () => addDays(focus, 6 - offset),
      PageUp: () => addMonths(focus, event.shiftKey ? -12 : -1),
      PageDown: () => addMonths(focus, event.shiftKey ? 12 : 1)
    };
    const move = moves[event.key];
    if (move) {
      moveTo(host, parts, move());
      return true;
    }
    if (event.key === "Enter" || event.key === " ") {
      const day = parseIso(target.getAttribute("data-value") ?? "", false);
      if (day) {
        chooseDay(host, parts, day);
      }
      return true;
    }
    return false;
  }
  const months = memory.view === "months" && target.classList.contains(MONTH);
  const years = memory.view === "years" && target.classList.contains(YEAR);
  if (!months && !years) {
    return false;
  }
  const by = {
    ArrowLeft: -1,
    ArrowRight: 1,
    ArrowUp: -COLUMNS,
    ArrowDown: COLUMNS,
    PageUp: months ? -12 : -YEARS,
    PageDown: months ? 12 : YEARS
  };
  if (by[event.key] !== void 0) {
    moveTo(host, parts, months ? addMonths(focus, by[event.key]) : addMonths(focus, by[event.key] * 12));
    return true;
  }
  if (event.key === "Home" || event.key === "End") {
    const end = event.key === "End";
    moveTo(
      host,
      parts,
      months ? { year: focus.year, month: end ? 12 : 1, day: Math.min(focus.day, daysIn(focus.year, end ? 12 : 1)) } : addMonths(focus, ((end ? firstYear(focus.year) + YEARS - 1 : firstYear(focus.year)) - focus.year) * 12)
    );
    return true;
  }
  if (event.key === "Enter" || event.key === " ") {
    pick(host, parts, target);
    return true;
  }
  return false;
}
function pick(host, parts, button) {
  if (button.getAttribute("aria-disabled") === "true") {
    return;
  }
  const memory = memoryOf(host);
  const number = Number(button.getAttribute("data-value"));
  if (button.classList.contains(MONTH)) {
    memory.focus = addMonths(memory.focus, number - memory.focus.month);
    memory.view = "days";
  } else {
    memory.focus = addMonths(memory.focus, (number - memory.focus.year) * 12);
    memory.view = "months";
  }
  const [from, to] = rangeOf(host);
  if (memory.view === "days") {
    memory.focus = clamp(memory.focus, from, to);
  }
  restore(host);
  focusActive(parts);
}
function turn(host, forward) {
  const memory = memoryOf(host);
  const months = memory.view === "days" ? 1 : memory.view === "months" ? 12 : YEARS * 12;
  memory.focus = addMonths(memory.focus, forward ? months : -months);
  restore(host);
}
function onKeydown(event) {
  if (event.defaultPrevented || event.isComposing) {
    return;
  }
  const target = event.target instanceof HTMLElement ? event.target : null;
  const host = hostOf(target);
  const parts = host && partsOf(host);
  if (!host || !parts || !target || parts.text.disabled || parts.text.readOnly) {
    return;
  }
  const memory = memoryOf(host);
  if (target === parts.text) {
    if (event.key === "ArrowDown" && event.altKey) {
      event.preventDefault();
      commitTyped(host, parts);
      open(host);
    } else if (event.key === "Escape" && memory.open) {
      event.preventDefault();
      close(host, false);
    } else if (event.key === "Enter" && commitTyped(host, parts)) {
      event.preventDefault();
    }
    return;
  }
  if (!memory.open || !parts.popup.contains(target)) {
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    close(host, true);
    return;
  }
  if (event.key === "Tab" && !event.altKey && !event.ctrlKey && !event.metaKey) {
    const all = focusables(parts);
    const at = all.indexOf(target);
    if (all.length > 0) {
      event.preventDefault();
      const next = event.shiftKey ? at <= 0 ? all.length - 1 : at - 1 : (at + 1) % all.length;
      all[next].focus({ preventScroll: true });
    }
    return;
  }
  if ((target === parts.hour || target === parts.minute) && event.key === "Enter") {
    event.preventDefault();
    commitClock(host, parts);
    return;
  }
  if (parts.body.contains(target) && bodyKey(event, host, parts, target)) {
    event.preventDefault();
  }
}
function onTextEvent(event) {
  const target = event.target;
  if (!(target instanceof HTMLInputElement) || !(target.classList.contains(TEXT) || target.classList.contains(HOUR) || target.classList.contains(MINUTE))) {
    return;
  }
  const host = hostOf(target);
  const parts = host && partsOf(host);
  if (!host || !parts || ![parts.text, parts.hour, parts.minute].includes(target)) {
    return;
  }
  event.stopPropagation();
  if (event.type !== "change") {
    if (target === parts.text) {
      memoryOf(host).text = target.value;
    }
    return;
  }
  if (target === parts.text) {
    commitTyped(host, parts);
  } else {
    commitClock(host, parts);
  }
}
function onClick(event) {
  const target = event.target instanceof Element ? event.target : null;
  const host = hostOf(target);
  const parts = host && partsOf(host);
  if (!host || !parts || !target || parts.text.disabled || parts.text.readOnly) {
    return;
  }
  const memory = memoryOf(host);
  const button = target.closest("button");
  if (!button || !host.contains(button)) {
    return;
  }
  if (button === parts.toggle) {
    event.preventDefault();
    if (memory.open) {
      close(host, true);
    } else {
      commitTyped(host, parts);
      open(host);
    }
    return;
  }
  if (!memory.open || !parts.popup.contains(button)) {
    return;
  }
  event.preventDefault();
  if (button === parts.previous || button === parts.next) {
    turn(host, button === parts.next);
  } else if (button === parts.title) {
    memory.view = memory.view === "days" ? "months" : "years";
    restore(host);
    focusActive(parts);
  } else if (button.classList.contains(DAY)) {
    const day = parseIso(button.getAttribute("data-value") ?? "", false);
    if (day && button.getAttribute("aria-disabled") !== "true") {
      chooseDay(host, parts, day);
    }
  } else if (button.classList.contains(MONTH) || button.classList.contains(YEAR)) {
    pick(host, parts, button);
  } else if (button === parts.period) {
    memory.pm = !memory.pm;
    commitClock(host, parts);
  } else if (button.classList.contains(TODAY)) {
    if (offered(host, today())) {
      const day = today();
      write(host, parts, isTime(host) ? onClock(host, { ...memory, hour: "" }, day) : { ...day, hour: 0, minute: 0, second: 0 });
      close(host, true);
    }
  } else if (button.classList.contains(CLEAR)) {
    write(host, parts, null);
    close(host, true);
  } else if (button.classList.contains(CLOSE)) {
    close(host, true);
  }
}
function onFocusIn(event) {
  const target = event.target;
  if (target instanceof HTMLInputElement && target.classList.contains(NATIVE)) {
    const host = hostOf(target);
    const parts = host && partsOf(host);
    if (parts && target === parts.input && !parts.text.disabled) {
      parts.text.focus({ preventScroll: true });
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
      const parts = partsOf(host);
      if (!parts) {
        continue;
      }
      const memory = memoryOf(host);
      memory.text = parts.text.defaultValue;
      memory.written = parts.text.defaultValue;
      memory.outside = false;
      memory.unreadable = false;
      if (isTime(host)) {
        clockOf(host, memory, valueOf(host, parts));
      }
      close(host, false);
    }
  });
}
var LISTENERS = [
  ["keydown", onKeydown, false],
  ["input", onTextEvent, true],
  ["change", onTextEvent, true],
  ["click", onClick, false],
  ["focusin", onFocusIn, false],
  ["reset", onReset, false]
];
function startDatePickers(adapter, page = document) {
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
        if (parts && memory.pending === 0 && records.some((record) => record.target === parts.input)) {
          memory.accepted = [parts.input.value];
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
          placePopup(host, parts);
        }
      },
      changes: memoryOf,
      values: (host) => {
        const parts = partsOf(host);
        return parts ? [parts.input.value] : null;
      },
      refused(host, accepted) {
        const parts = partsOf(host);
        if (!parts) {
          return;
        }
        const value = accepted[0] ?? "";
        parts.input.value = value;
        const moment = parseIso(value, isTime(host));
        const memory = memoryOf(host);
        memory.text = moment ? format(host, moment) : value;
        memory.written = memory.text;
        memory.outside = false;
        memory.unreadable = false;
        if (isTime(host)) {
          clockOf(host, memory, moment);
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
  startDatePickers
};
