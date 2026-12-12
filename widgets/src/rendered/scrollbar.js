/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/scrollbar.ts
var SCROLLBAR = "data-antilia-scrollbar";
var HEADER = "data-antilia-scrollbar-header";
var SCROLL_CALL = "antilia-scrollbar";
var WRAPPER = "antilia-scrollbar";
var HOSTS = `[${SCROLLBAR}], .${WRAPPER} > :first-child, .ant-data-table-body`;
var HOST = "antilia-scrollbar-host";
var TRACK = "antilia-scrollbar-track";
var RAIL = "antilia-scrollbar-rail";
var THUMB = "antilia-scrollbar-thumb";
var AXES = ["x", "y", "both"];
var MIN_THUMB = 24;
var MOST_SELECTOR = 500;
var FRAME = [
  "background",
  "inset-top",
  "inset-right",
  "inset-bottom",
  "inset-left",
  "radius-top-right",
  "radius-bottom-right",
  "radius-bottom-left"
].map((name) => `--antilia-scrollbar-${name}`);
var started = /* @__PURE__ */ new WeakMap();
function scrolls(overflow) {
  return overflow === "auto" || overflow === "scroll";
}
function transparent(color) {
  return !color || color === "transparent" || /^rgba\(.*,\s*0\)$/.test(color);
}
function innerRadius(radius, border) {
  const value = parseFloat(radius) - parseFloat(border);
  return `${value > 0 ? value : 0}px`;
}
function query(within, selector) {
  if (!selector || selector.length > MOST_SELECTOR) {
    return null;
  }
  try {
    return within.querySelector(selector);
  } catch {
    return null;
  }
}
var Bars = class {
  constructor(page, host) {
    this.bars = [];
    this.listening = new AbortController();
    this.page = page;
    this.host = host;
    const document = page.document;
    const view = document.defaultView;
    let wrapper = host.parentElement;
    if (!wrapper?.classList.contains(WRAPPER)) {
      wrapper = document.createElement("div");
      wrapper.className = WRAPPER;
      host.before(wrapper);
      wrapper.append(host);
    }
    wrapper.querySelectorAll(`:scope > .${TRACK}`).forEach((track) => track.remove());
    this.wrapper = wrapper;
    host.classList.add(HOST);
    const axis = host.getAttribute(SCROLLBAR) ?? "y";
    const auto = !AXES.includes(axis);
    const style = view?.getComputedStyle(host);
    if (axis === "y" || axis === "both" || auto && scrolls(style?.overflowY ?? "")) {
      this.bars.push(this.bar(true));
    }
    if (axis === "x" || axis === "both" || auto && scrolls(style?.overflowX ?? "")) {
      this.bars.push(this.bar(false));
    }
    wrapper.classList.toggle(`${WRAPPER}--both`, this.bars.length === 2);
    host.addEventListener("scroll", () => this.update(), { passive: true, signal: this.listening.signal });
    this.resizing = typeof view?.ResizeObserver === "function" ? new view.ResizeObserver(() => this.update()) : null;
    this.mutating = typeof view?.MutationObserver === "function" ? new view.MutationObserver(() => {
      this.observeSizes();
      this.update();
    }) : null;
    this.observeSizes();
    this.mutating?.observe(host, { childList: true, attributes: true, attributeFilter: ["class"] });
    this.mutating?.observe(wrapper, { childList: true, attributes: true, attributeFilter: ["class", "style"] });
    page.bars.set(host, this);
    this.update();
  }
  /** Watches the size of the element and of its children, whose sizes make the size of what it scrolls. */
  observeSizes() {
    const observer = this.resizing;
    if (observer) {
      observer.disconnect();
      observer.observe(this.host);
      Array.from(this.host.children).forEach((child) => observer.observe(child));
    }
  }
  bar(vertical) {
    const document = this.page.document;
    const track = document.createElement("div");
    track.className = `${TRACK} ${TRACK}--${vertical ? "y" : "x"}`;
    track.setAttribute("aria-hidden", "true");
    const rail = document.createElement("div");
    rail.className = RAIL;
    const thumb = document.createElement("div");
    thumb.className = THUMB;
    rail.append(thumb);
    track.append(rail);
    this.wrapper.append(track);
    const bar = { vertical, track, rail, thumb };
    track.addEventListener("pointerdown", (event) => this.pressed(bar, event), { signal: this.listening.signal });
    return bar;
  }
  /**
   * Puts back what an update took of the bars, sizes and places the thumbs for the scroll position, and hides the bar
   * of an axis along which nothing scrolls; the bars of a host out of the page, or out of their wrapper, are taken.
   */
  update() {
    const host = this.host;
    const wrapper = this.wrapper;
    if (!host.isConnected || host.parentElement !== wrapper) {
      this.destroy();
      if (host.isConnected) {
        barsOf(this.page, host);
      }
      return;
    }
    this.repair(host, HOST);
    this.repair(wrapper, WRAPPER);
    if (wrapper.classList.contains(`${WRAPPER}--both`) !== (this.bars.length === 2)) {
      wrapper.classList.toggle(`${WRAPPER}--both`);
    }
    this.bars.filter(({ track }) => track.parentElement !== wrapper).forEach(({ track }) => wrapper.append(track));
    this.fitFrame();
    for (const bar of this.bars) {
      const client = bar.vertical ? host.clientHeight : host.clientWidth;
      const size = bar.vertical ? host.scrollHeight : host.scrollWidth;
      const position = bar.vertical ? host.scrollTop : host.scrollLeft;
      const overflows = size - client > 1;
      bar.track.hidden = !overflows;
      if (!overflows) {
        bar.range = void 0;
        continue;
      }
      const length = bar.vertical ? bar.rail.clientHeight : bar.rail.clientWidth;
      const thumb = Math.min(length, Math.max(MIN_THUMB, length * client / size));
      const offset = (length - thumb) * position / (size - client);
      bar.range = { length, thumb, scroll: size - client };
      bar.thumb.style.setProperty(bar.vertical ? "height" : "width", `${thumb}px`);
      bar.thumb.style.setProperty("transform", `translate${bar.vertical ? "Y" : "X"}(${offset}px)`);
    }
  }
  /** Gives an element back a class an update took, leaving it untouched while it has it. */
  repair(element, name) {
    if (!element.classList.contains(name)) {
      element.classList.add(name);
    }
  }
  /**
   * Lays the bars inside the border of the element, with its rounded corners, on its background, so that the content
   * scrolling below them does not show through; the vertical bar starts below the header, if any.
   */
  fitFrame() {
    const view = this.page.document.defaultView;
    if (!view) {
      return;
    }
    const style = view.getComputedStyle(this.host);
    const header = this.headerHeight();
    const values = [
      this.background(view),
      header ? `${(parseFloat(style.borderTopWidth) || 0) + header}px` : style.borderTopWidth || "0px",
      style.borderRightWidth || "0px",
      style.borderBottomWidth || "0px",
      style.borderLeftWidth || "0px",
      header ? "0px" : innerRadius(style.borderTopRightRadius, style.borderRightWidth),
      innerRadius(style.borderBottomRightRadius, style.borderRightWidth),
      innerRadius(style.borderBottomLeftRadius, style.borderLeftWidth)
    ];
    FRAME.forEach((name, index) => {
      if (this.wrapper.style.getPropertyValue(name) !== values[index]) {
        this.wrapper.style.setProperty(name, values[index]);
      }
    });
  }
  /** @returns the color the element is painted on: its own background color or else that of the nearest ancestor */
  background(view) {
    for (let current = this.host; current; current = current.parentElement) {
      const color = view.getComputedStyle(current).backgroundColor;
      if (!transparent(color)) {
        return color;
      }
    }
    return "transparent";
  }
  /** @returns the height of the header staying at the top of the element, 0 if it has none */
  headerHeight() {
    return query(this.host, this.host.getAttribute(HEADER))?.offsetHeight ?? 0;
  }
  /** Scrolls the element to a position, an axis left out staying where it is. */
  scrollTo(position, smooth) {
    const host = this.host;
    if (smooth && typeof host.scrollTo === "function") {
      host.scrollTo({ ...position, behavior: "smooth" });
      return;
    }
    if (position.top !== void 0) {
      host.scrollTop = position.top;
    }
    if (position.left !== void 0) {
      host.scrollLeft = position.left;
    }
    this.update();
  }
  /** Scrolls the element so that one inside it starts at its top, and horizontally into view. */
  scrollToElement(found, smooth) {
    const host = this.host;
    const box = host.getBoundingClientRect();
    const rect = found.getBoundingClientRect();
    const position = { top: host.scrollTop + rect.top - box.top - host.clientTop - this.headerHeight() };
    const left = rect.left - box.left - host.clientLeft;
    if (left < 0 || left + rect.width > host.clientWidth) {
      position.left = host.scrollLeft + left;
    }
    this.scrollTo(position, smooth);
  }
  /** Starts dragging the thumb, or pages towards a press on the track. */
  pressed(bar, event) {
    if (event.button !== 0 || !bar.range) {
      return;
    }
    event.preventDefault();
    const host = this.host;
    const vertical = bar.vertical;
    if (event.target !== bar.thumb) {
      const rect = bar.thumb.getBoundingClientRect();
      const before = vertical ? event.clientY < rect.top : event.clientX < rect.left;
      const page = (vertical ? host.clientHeight - this.headerHeight() : host.clientWidth) * 0.9;
      const by = before ? -page : page;
      host.scrollBy({ top: vertical ? by : 0, left: vertical ? 0 : by, behavior: "smooth" });
      return;
    }
    const start = vertical ? event.clientY : event.clientX;
    const from = vertical ? host.scrollTop : host.scrollLeft;
    const ratio = bar.range.scroll / Math.max(1, bar.range.length - bar.range.thumb);
    const thumb = bar.thumb;
    const dragging = `${WRAPPER}--dragging`;
    const drag = new AbortController();
    thumb.setPointerCapture?.(event.pointerId);
    this.wrapper.classList.add(dragging);
    thumb.addEventListener("pointermove", (moved) => {
      const at = from + ((vertical ? moved.clientY : moved.clientX) - start) * ratio;
      if (vertical) {
        host.scrollTop = at;
      } else {
        host.scrollLeft = at;
      }
    }, { signal: drag.signal });
    const end = () => {
      drag.abort();
      this.wrapper.classList.remove(dragging);
    };
    thumb.addEventListener("pointerup", end, { signal: drag.signal });
    thumb.addEventListener("pointercancel", end, { signal: drag.signal });
    this.listening.signal.addEventListener("abort", end, { signal: drag.signal });
  }
  /** Removes the bars, giving the element its native scroll bars back; the element stays in the wrapper. */
  destroy() {
    if (this.page.bars.get(this.host) !== this) {
      return;
    }
    this.page.bars.delete(this.host);
    this.listening.abort();
    this.resizing?.disconnect();
    this.mutating?.disconnect();
    this.bars.forEach((bar) => bar.track.remove());
    this.wrapper.classList.remove(`${WRAPPER}--both`, `${WRAPPER}--dragging`);
    FRAME.forEach((name) => this.wrapper.style.removeProperty(name));
    this.host.classList.remove(HOST);
  }
};
function barsOf(page, element) {
  const own = page.bars.get(element);
  if (own || !(element instanceof HTMLElement) || !element.matches(HOSTS) || element.classList.contains(HOST) || element.classList.contains(TRACK)) {
    return own;
  }
  return new Bars(page, element);
}
function added(page, root) {
  if (root instanceof Element) {
    barsOf(page, root);
  }
  root.querySelectorAll(HOSTS).forEach((host) => barsOf(page, host));
}
function removing(page, element) {
  for (const [host, bars] of page.bars) {
    if (element.contains(host)) {
      bars.destroy();
    }
  }
}
function scrollSent(page, sent) {
  if (typeof sent !== "object" || sent === null) {
    return;
  }
  const { id, to, top, left, element, smooth } = sent;
  const host = typeof id === "string" && id.length <= MOST_SELECTOR ? page.document.getElementById(id) : null;
  const bars = host ? barsOf(page, host) : void 0;
  if (!bars) {
    return;
  }
  const smoothly = smooth === true;
  if (to === "top") {
    bars.scrollTo({ top: 0 }, smoothly);
  } else if (to === "bottom") {
    bars.scrollTo({ top: bars.host.scrollHeight - bars.host.clientHeight }, smoothly);
  } else if (typeof element === "string") {
    const found = query(bars.host, element);
    if (found && found !== bars.host) {
      bars.scrollToElement(found, smoothly);
    }
  } else {
    const position = {};
    if (typeof top === "number" && Number.isFinite(top)) {
      position.top = top;
    }
    if (typeof left === "number" && Number.isFinite(left)) {
      position.left = left;
    }
    bars.scrollTo(position, smoothly);
  }
}
function startScrollbars(adapter, document = window.document) {
  const running = started.get(document);
  if (running) {
    return running;
  }
  const page = { document, bars: /* @__PURE__ */ new Map() };
  const unsubscribe = [
    adapter.register(SCROLL_CALL, (sent) => scrollSent(page, sent)),
    adapter.onNodeAdded((element) => added(page, element)),
    adapter.onNodeRemoving((element) => removing(page, element)),
    adapter.onCall((_call, phase) => {
      if (phase === "done") {
        added(page, document);
      }
    })
  ];
  added(page, document);
  const stop = () => {
    if (started.get(document) === stop) {
      started.delete(document);
      unsubscribe.forEach((each) => each());
      [...page.bars.values()].forEach((bars) => bars.destroy());
    }
  };
  started.set(document, stop);
  return stop;
}
export {
  HEADER,
  HOSTS,
  SCROLLBAR,
  SCROLL_CALL,
  WRAPPER,
  startScrollbars
};
