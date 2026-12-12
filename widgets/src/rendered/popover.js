/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/placement.ts
var GAP = 10;
var MARGIN = 8;
var ARROW_INSET = 14;
var ARROW_EDGE = 20;
var OPPOSITE = { top: "bottom", bottom: "top", left: "right", right: "left" };
var ALIGNMENTS = { left: "start", top: "start", right: "end", bottom: "end" };
function parse(placement) {
  const [side, edge] = placement.split("-");
  if (!(side in OPPOSITE)) {
    return ["bottom", "center"];
  }
  const vertical = side === "top" || side === "bottom";
  const along = edge && (vertical ? edge === "left" || edge === "right" : edge === "top" || edge === "bottom") ? ALIGNMENTS[edge] : "center";
  return [side, along];
}
function placeBubble(anchor, width, height, viewport, placement) {
  const room = {
    top: anchor.top - MARGIN,
    bottom: viewport.height - anchor.bottom - MARGIN,
    left: anchor.left - MARGIN,
    right: viewport.width - anchor.right - MARGIN
  };
  const vertical = (side2) => side2 === "top" || side2 === "bottom";
  const needs = (side2) => (vertical(side2) ? height : width) + GAP;
  const fits = (side2) => room[side2] >= needs(side2) && (vertical(side2) ? width <= viewport.width - 2 * MARGIN : height <= viewport.height - 2 * MARGIN);
  const byRoom = (sides) => [...sides].sort((a, b) => room[b] - room[a]);
  let candidates;
  let along;
  if (placement === "auto") {
    candidates = byRoom(["bottom", "top", "right", "left"]);
    along = "center";
  } else {
    let first;
    [first, along] = parse(placement);
    candidates = [first, OPPOSITE[first], ...byRoom(vertical(first) ? ["left", "right"] : ["top", "bottom"])];
  }
  const side = candidates.find(fits) ?? candidates.reduce((best, each) => room[each] - needs(each) > room[best] - needs(best) ? each : best);
  const clamp = (value, min, max) => Math.min(Math.max(value, min), Math.max(min, max));
  const upright = vertical(side);
  const start = upright ? anchor.left : anchor.top;
  const length = upright ? anchor.width : anchor.height;
  const size = upright ? width : height;
  const limit = (upright ? viewport.width : viewport.height) - size - MARGIN;
  const middle = start + length / 2;
  const offset = along === "start" ? Math.min(start, middle - ARROW_EDGE) : along === "end" ? Math.max(start + length - size, middle + ARROW_EDGE - size) : middle - size / 2;
  const position = clamp(offset, MARGIN, limit);
  const arrow = clamp(middle - position, ARROW_INSET, size - ARROW_INSET);
  const beside = side === "bottom" ? anchor.bottom + GAP : side === "top" ? anchor.top - GAP - height : side === "right" ? anchor.right + GAP : anchor.left - GAP - width;
  const across = clamp(beside, MARGIN, (upright ? viewport.height - height : viewport.width - width) - MARGIN);
  const [x, y] = upright ? [position, across] : [across, position];
  return { side, align: along, x, y, arrow, cramped: Math.round(across) !== Math.round(beside) };
}

// src/popover.ts
var HOST = "data-antilia-popover";
var TRIGGER = "data-trigger";
var PLACEMENT = "data-placement";
var MAX_WIDTH = "data-max-width";
var CLOSE = "close";
var OPENING = "opening";
var COUNT = /^\d{1,9}$/;
var BUBBLE = "antilia-popover";
var CROSS = "antilia-popover-close";
var BODY = "antilia-popover-body";
var OPEN = "antilia-popover-open";
var X = "--antilia-popover-x";
var Y = "--antilia-popover-y";
var ARROW = "--antilia-popover-arrow";
var WIDEST = "--antilia-popover-max-width";
var LENGTH = /^\d{1,5}(?:\.\d{1,4})?(?:px|%|rem|em|vw|ch)$/;
var TRIGGER_ID = /^[A-Za-z_][\w:.-]{0,255}$/;
var ATTRIBUTES = [HOST, TRIGGER, PLACEMENT, MAX_WIDTH, "hidden", "popover", "style", "data-side"];
var started = /* @__PURE__ */ new WeakMap();
function keyOf(host) {
  return host.id || host;
}
function bubbleOf(host) {
  return host.querySelector(`:scope > .${BUBBLE}`);
}
function triggerOf(page, host) {
  const id = bubbleOf(host)?.getAttribute(TRIGGER) ?? "";
  const trigger = TRIGGER_ID.test(id) ? page.document.getElementById(id) : null;
  return trigger instanceof HTMLElement && !host.contains(trigger) ? trigger : null;
}
function hosts(page) {
  return Array.from(page.document.querySelectorAll(`[${HOST}]`));
}
function shown(page) {
  return hosts(page).flatMap((host) => {
    const bubble = bubbleOf(host);
    const memory = page.memories.get(keyOf(host));
    return bubble && memory && !memory.closing ? [{ host, bubble }] : [];
  });
}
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
  if (element.style.getPropertyValue(name) === value) {
    return;
  }
  if (value) {
    element.style.setProperty(name, value);
  } else {
    element.style.removeProperty(name);
  }
}
function raise(bubble, on) {
  set(bubble, "hidden", on ? null : "");
  if (!bubble.hasAttribute("popover") || typeof bubble.showPopover !== "function") {
    return;
  }
  const open = bubble.matches(":popover-open");
  if (on && !open && bubble.isConnected) {
    bubble.showPopover();
  } else if (!on && open) {
    bubble.hidePopover();
  }
}
function mark(trigger, bubble, open) {
  if (!trigger) {
    return;
  }
  set(trigger, "aria-expanded", String(open));
  set(trigger, "aria-controls", open && bubble?.id ? bubble.id : null);
  if (trigger.classList.contains(OPEN) !== open) {
    trigger.classList.toggle(OPEN, open);
  }
}
function place(page, host, bubble) {
  const trigger = triggerOf(page, host);
  if (!trigger) {
    return;
  }
  const root = page.document.documentElement;
  const viewport = { width: root.clientWidth || page.view.innerWidth, height: root.clientHeight || page.view.innerHeight };
  const placed = placeBubble(
    trigger.getBoundingClientRect(),
    bubble.offsetWidth,
    bubble.offsetHeight,
    viewport,
    host.getAttribute(PLACEMENT) ?? "bottom-center"
  );
  set(bubble, "data-side", placed.side);
  set(bubble, "data-align", placed.align);
  set(bubble, "data-cramped", placed.cramped ? "" : null);
  style(bubble, X, `${Math.round(placed.x)}px`);
  style(bubble, Y, `${Math.round(placed.y)}px`);
  style(bubble, ARROW, `${Math.round(placed.arrow)}px`);
}
function placeAll(page) {
  for (const { host, bubble } of shown(page)) {
    place(page, host, bubble);
  }
  page.observer.takeRecords();
}
function follow(page) {
  page.view.cancelAnimationFrame(page.frame);
  page.frame = page.view.requestAnimationFrame(() => placeAll(page));
}
function watchSizes(page) {
  page.resizer?.disconnect();
  page.resizer = null;
  const bubbles = shown(page).map(({ bubble }) => bubble);
  if (bubbles.length > 0 && typeof page.view.ResizeObserver === "function") {
    page.resizer = new page.view.ResizeObserver(() => follow(page));
    bubbles.forEach((bubble) => page.resizer?.observe(bubble));
  }
}
function focusInside(bubble) {
  const body = bubble.querySelector(`:scope > .${BODY}`);
  const first = body?.querySelector("[autofocus]") ?? bubble;
  first.focus({ preventScroll: true });
}
function requestClose(page, host, refocus) {
  const memory = page.memories.get(keyOf(host));
  const bubble = bubbleOf(host);
  if (!memory || memory.closing || !bubble) {
    return;
  }
  const hadFocus = bubble.contains(page.document.activeElement);
  memory.closing = true;
  raise(bubble, false);
  const trigger = triggerOf(page, host);
  mark(trigger, bubble, false);
  page.observer.takeRecords();
  watchSizes(page);
  if ((refocus || hadFocus) && trigger) {
    trigger.focus({ preventScroll: true });
  }
  const opening = host.getAttribute(HOST) ?? "";
  if (page.adapter.takes(host, CLOSE) && COUNT.test(opening)) {
    page.adapter.fire(host, CLOSE, { [OPENING]: opening });
  }
}
function sync(page, host) {
  const key = keyOf(host);
  const memory = page.memories.get(key);
  const bubble = bubbleOf(host);
  const trigger = triggerOf(page, host);
  if (!bubble) {
    if (memory) {
      page.memories.delete(key);
      const active = page.document.activeElement;
      mark(trigger, null, false);
      if (trigger && !memory.closing && (!active || active === page.document.body || !active.isConnected)) {
        trigger.focus({ preventScroll: true });
      }
    }
    return;
  }
  const widest = host.getAttribute(MAX_WIDTH) ?? "";
  style(bubble, WIDEST, LENGTH.test(widest) ? widest : "");
  const opened = host.getAttribute(HOST) ?? "";
  if (memory && memory.opened === opened) {
    if (!memory.closing && !trigger) {
      requestClose(page, host, false);
      return;
    }
    raise(bubble, !memory.closing);
    mark(trigger, bubble, !memory.closing);
    if (!memory.closing && trigger) {
      place(page, host, bubble);
      const active = page.document.activeElement;
      if (!active || active === page.document.body) {
        focusInside(bubble);
      }
    }
    return;
  }
  if (!trigger) {
    raise(bubble, false);
    return;
  }
  for (const other of hosts(page)) {
    if (other !== host) {
      requestClose(page, other, false);
    }
  }
  page.memories.set(key, { opened, closing: false });
  raise(bubble, true);
  mark(trigger, bubble, true);
  place(page, host, bubble);
  focusInside(bubble);
}
function syncAll(page) {
  const present = new Set(hosts(page).map(keyOf));
  for (const [key, memory] of page.memories) {
    if (!present.has(key) && !memory.closing) {
      page.memories.delete(key);
    }
  }
  for (const host of hosts(page)) {
    sync(page, host);
  }
  page.observer.takeRecords();
  watchSizes(page);
}
function hostOf(page, node) {
  if (!(node instanceof Node)) {
    return null;
  }
  return shown(page).find(({ host, bubble }) => bubble.contains(node) || !!triggerOf(page, host)?.contains(node))?.host ?? null;
}
function onPointerDown(page, event) {
  for (const { host } of shown(page)) {
    if (hostOf(page, event.target) !== host) {
      requestClose(page, host, false);
    }
  }
}
function onClick(page, event) {
  const target = event.target;
  if (!(target instanceof Element)) {
    return;
  }
  const cross = target.closest(`.${CROSS}`);
  for (const { host, bubble } of shown(page)) {
    if (cross && cross.closest(`.${BUBBLE}`) === bubble) {
      event.preventDefault();
      requestClose(page, host, true);
      return;
    }
    if (triggerOf(page, host)?.contains(target)) {
      event.preventDefault();
      event.stopPropagation();
      requestClose(page, host, true);
      return;
    }
  }
}
function onKey(page, event) {
  if (event.key !== "Escape" || event.defaultPrevented) {
    return;
  }
  const host = hostOf(page, event.target);
  if (host) {
    event.preventDefault();
    requestClose(page, host, true);
  }
}
function startPopovers(adapter, document = window.document) {
  const running = started.get(document);
  if (running) {
    return running;
  }
  const view = document.defaultView ?? window;
  let queued = false;
  const page = {
    adapter,
    document,
    view,
    memories: /* @__PURE__ */ new Map(),
    frame: 0,
    resizer: null,
    observer: new view.MutationObserver((records) => {
      const ours = records.some(({ type, target }) => type === "childList" || target instanceof view.Element && target.closest(`[${HOST}]`));
      if (ours && !queued) {
        queued = true;
        queueMicrotask(() => {
          queued = false;
          if (started.get(document) === stop) {
            syncAll(page);
          }
        });
      }
    })
  };
  const listening = new AbortController();
  const signal = listening.signal;
  document.addEventListener("pointerdown", (event) => onPointerDown(page, event), { capture: true, signal });
  document.addEventListener("click", (event) => onClick(page, event), { capture: true, signal });
  document.addEventListener("keydown", (event) => onKey(page, event), { signal });
  view.addEventListener("scroll", () => follow(page), { capture: true, passive: true, signal });
  view.addEventListener("resize", () => follow(page), { signal });
  page.observer.observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ATTRIBUTES });
  const stop = () => {
    if (started.get(document) === stop) {
      started.delete(document);
      listening.abort();
      page.observer.disconnect();
      page.resizer?.disconnect();
      view.cancelAnimationFrame(page.frame);
      page.memories.clear();
    }
  };
  started.set(document, stop);
  syncAll(page);
  return stop;
}
export {
  CLOSE,
  LENGTH,
  OPENING,
  TRIGGER_ID,
  startPopovers
};
