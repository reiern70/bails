/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/notifications.ts
var HOST = "data-antilia-notifications";
var LIVE = "data-antilia-notifications-live";
var POSITION = "data-position";
var POSITIONS = [
  "top-left",
  "top-center",
  "top-right",
  "middle-left",
  "middle-right",
  "bottom-left",
  "bottom-center",
  "bottom-right"
];
var INCOMING = "data-antilia-notifications-incoming";
var TEMPLATE = "data-antilia-notification";
var NOTIFICATION = "antilia-notification";
var CLOSE = "antilia-notification-close";
var TITLE = "antilia-notification-title";
var BODY = "antilia-notification-body";
var COUNTDOWN = "antilia-notification-countdown";
var TIMED = "antilia-notification-timed";
var PAUSED = "antilia-notification-paused";
var LEAVING = "antilia-notification-leaving";
var DURATION = "--antilia-notification-timeout";
var LEAVE = 200;
var DIALOG = ".modal-dialog-overlay";
var LEVELS = /* @__PURE__ */ new Set(["success", "info", "warning", "error"]);
var TYPE = /^[a-z][a-z0-9-]{0,39}$/;
var MAX = 5;
var PENDING = 50;
var SHOW = "antilia.notifications.show";
var CLOSE_ALL = "antilia.notifications.close-all";
var shown = /* @__PURE__ */ new WeakMap();
var started = /* @__PURE__ */ new WeakMap();
var made = 0;
function windowOf(page) {
  return page.defaultView ?? window;
}
function notificationOf(node) {
  return node instanceof Element ? node.closest(`.${NOTIFICATION}`) : null;
}
function livesOf(host) {
  return Array.from(host.querySelectorAll(`:scope > [${LIVE}]`));
}
function placeOf(host, live) {
  return live.getAttribute(LIVE) || (host.getAttribute(HOST) ?? "");
}
function liveOf(host, position) {
  const lives = livesOf(host);
  return (position ? lives.find((live) => placeOf(host, live) === position) : void 0) ?? lives[0] ?? null;
}
function atBottom(host, live) {
  return placeOf(host, live).startsWith("bottom");
}
function maxOf(host) {
  const max = Number(host.dataset.max);
  return Number.isInteger(max) && max > 0 ? max : MAX;
}
function pausesOnHover(host) {
  return host.dataset.pauseOnHover !== "false";
}
function hostOf(element) {
  return element.closest(`[${HOST}]`);
}
function start(page, root) {
  const found = /* @__PURE__ */ new Set();
  if (root instanceof Element) {
    const around = hostOf(root);
    if (around) {
      found.add(around);
    }
  }
  root.querySelectorAll(`[${HOST}]`).forEach((host) => found.add(host));
  found.forEach((host) => {
    const own = liveOf(host);
    if (!own) {
      return;
    }
    if (!page.hosts.includes(host)) {
      page.hosts.push(host);
    }
    livesOf(host).forEach((live) => listen(page, live));
    const incoming = Array.from(host.querySelectorAll(`[${INCOMING}] > .${NOTIFICATION}`));
    const oldest = atBottom(host, own) ? incoming : incoming.reverse();
    grouped(host, oldest, (element) => element.getAttribute(POSITION)).forEach((elements, live) => {
      place(host, live, atBottom(host, live) ? elements : elements.reverse());
    });
  });
}
function grouped(host, items, positionOf) {
  const groups = /* @__PURE__ */ new Map();
  items.forEach((item) => {
    const live = liveOf(host, positionOf(item));
    if (live) {
      groups.set(live, [...groups.get(live) ?? [], item]);
    }
  });
  return groups;
}
function raise(live) {
  if (!live.isConnected || !live.hasAttribute("popover") || typeof live.showPopover !== "function") {
    return;
  }
  if (live.matches(":popover-open")) {
    live.hidePopover();
  }
  live.showPopover();
}
function toggled(page, event) {
  if (event.newState === "open" && event.target instanceof Element && event.target.matches(DIALOG)) {
    page.hosts.forEach((host) => livesOf(host).filter((live) => live.childElementCount > 0).forEach(raise));
  }
}
function place(host, live, notifications) {
  if (notifications.length === 0) {
    return;
  }
  if (atBottom(host, live)) {
    live.append(...notifications);
  } else {
    live.prepend(...notifications);
  }
  raise(live);
  notifications.forEach((element) => begin(element, host));
  trim(host, live);
}
function begin(element, host) {
  if (shown.has(element)) {
    return;
  }
  element.querySelectorAll(`button.${CLOSE}`).forEach((button) => {
    button.type = "button";
  });
  const time = Number(element.dataset.timeout);
  const remaining = Number.isFinite(time) && time > 0 ? time : 0;
  const notification = {
    element,
    remaining,
    started: 0,
    timer: void 0,
    hovered: false,
    focused: element.contains(element.ownerDocument.activeElement),
    closed: false
  };
  shown.set(element, notification);
  if (remaining > 0) {
    element.classList.add(TIMED);
    element.style.setProperty(DURATION, `${remaining}ms`);
    element.querySelector(`.${COUNTDOWN}`)?.removeAttribute("hidden");
  }
  run(notification, host);
}
function staying(host, live) {
  const all = Array.from(live.children).filter(
    (child) => child instanceof HTMLElement && shown.has(child) && !shown.get(child)?.closed
  );
  return atBottom(host, live) ? all : all.reverse();
}
function trim(host, live) {
  const all = staying(host, live);
  all.slice(0, Math.max(0, all.length - maxOf(host))).forEach((element) => {
    close(shown.get(element));
  });
}
function waits(notification, host) {
  return notification.focused || notification.hovered && host !== null && pausesOnHover(host);
}
function run(notification, host) {
  if (notification.closed || notification.remaining <= 0 || notification.timer !== void 0 || waits(notification, host)) {
    return;
  }
  notification.element.classList.remove(PAUSED);
  notification.started = Date.now();
  notification.timer = windowOf(notification.element.ownerDocument).setTimeout(
    () => close(notification),
    notification.remaining
  );
}
function pause(notification, host) {
  if (notification.timer === void 0 || !waits(notification, host)) {
    return;
  }
  windowOf(notification.element.ownerDocument).clearTimeout(notification.timer);
  notification.timer = void 0;
  notification.remaining = Math.max(0, notification.remaining - (Date.now() - notification.started));
  notification.element.classList.add(PAUSED);
}
function stop(notification) {
  notification.closed = true;
  if (notification.timer !== void 0) {
    windowOf(notification.element.ownerDocument).clearTimeout(notification.timer);
    notification.timer = void 0;
  }
}
function close(notification) {
  if (notification.closed) {
    return;
  }
  stop(notification);
  const element = notification.element;
  const focused = element.contains(element.ownerDocument.activeElement);
  element.classList.add(LEAVING);
  element.removeAttribute("role");
  if (focused) {
    focusAfter(element);
  }
  windowOf(element.ownerDocument).setTimeout(() => element.remove(), LEAVE);
}
function focusAfter(element) {
  const siblings = Array.from(element.parentElement?.children ?? []);
  const at = siblings.indexOf(element);
  const button = (sibling) => sibling.classList.contains(LEAVING) ? null : sibling.querySelector(`.${CLOSE}`);
  const next = siblings.slice(at + 1).map(button).find((found) => found !== null) ?? siblings.slice(0, Math.max(0, at)).reverse().map(button).find((found) => found !== null);
  const active = element.ownerDocument.activeElement;
  if (next) {
    next.focus();
  } else if (active instanceof HTMLElement && element.contains(active)) {
    active.blur();
  }
}
function listen(page, live) {
  if (page.listened.has(live)) {
    return;
  }
  page.listened.add(live);
  const options = { signal: page.listening.signal };
  const of = (event) => {
    const element = notificationOf(event.target);
    const notification = element && live.contains(element) ? shown.get(element) : void 0;
    return notification && !notification.closed ? notification : void 0;
  };
  live.addEventListener("click", (event) => {
    const notification = of(event);
    if (notification && event.target instanceof Element && event.target.closest(`.${CLOSE}`)) {
      event.preventDefault();
      close(notification);
    }
  }, options);
  live.addEventListener("keydown", (event) => {
    const notification = of(event);
    if (notification && event.key === "Escape" && notification.element.querySelector(`.${CLOSE}`)) {
      event.preventDefault();
      event.stopPropagation();
      close(notification);
    }
  }, options);
  live.addEventListener("focusin", (event) => {
    const notification = of(event);
    if (notification) {
      notification.focused = true;
      pause(notification, hostOf(live));
    }
  }, options);
  live.addEventListener("focusout", (event) => {
    const notification = of(event);
    if (notification && !notification.element.contains(event.relatedTarget)) {
      notification.focused = false;
      run(notification, hostOf(live));
    }
  }, options);
  live.addEventListener("pointerover", (event) => {
    const notification = of(event);
    if (notification && !notification.element.contains(event.relatedTarget)) {
      notification.hovered = true;
      pause(notification, hostOf(live));
    }
  }, options);
  live.addEventListener("pointerout", (event) => {
    const notification = of(event);
    if (notification && !notification.element.contains(event.relatedTarget)) {
      notification.hovered = false;
      run(notification, hostOf(live));
    }
  }, options);
}
function removing(page, element) {
  const notifications = element.classList.contains(NOTIFICATION) ? [element] : Array.from(element.querySelectorAll(`.${NOTIFICATION}`));
  notifications.forEach((node) => {
    const notification = shown.get(node);
    if (notification) {
      stop(notification);
    }
  });
  if (element.hasAttribute(HOST) || element.querySelector(`[${HOST}]`)) {
    page.hosts = page.hosts.filter((host) => !element.contains(host));
  }
}
function read(sent) {
  if (typeof sent !== "object" || sent === null) {
    return null;
  }
  const { type, title, body, timeout, position } = sent;
  const text = (value) => value === void 0 || value === null ? "" : String(value);
  const notification = {
    level: typeof type === "string" && TYPE.test(type) ? type : "info",
    title: text(title),
    body: text(body),
    timeout: typeof timeout === "number" && Number.isFinite(timeout) && timeout >= 0 ? Math.round(timeout) : void 0,
    position: typeof position === "string" && POSITIONS.includes(position) ? position : void 0
  };
  return notification.title === "" && notification.body === "" ? null : notification;
}
function show(page, sent) {
  const notification = read(sent);
  if (!notification) {
    return;
  }
  page.pending.push(notification);
  if (page.pending.length > PENDING) {
    page.pending = page.pending.slice(-PENDING);
  }
  if (!page.flushing) {
    page.flushing = true;
    queueMicrotask(() => flush(page));
  }
}
function closeAll(page) {
  page.pending = [];
  page.hosts.filter((host) => host.isConnected).forEach((host) => {
    livesOf(host).forEach((live) => staying(host, live).forEach((element) => close(shown.get(element))));
  });
}
function flush(page) {
  page.flushing = false;
  const sent = page.pending;
  page.pending = [];
  page.hosts = page.hosts.filter((host2) => host2.isConnected);
  const host = page.hosts.at(-1);
  if (!host || !liveOf(host)) {
    console.error(`@antilia/rendered: ${SHOW}: the page has no notifications to show it in`);
    return;
  }
  grouped(host, sent, (notification) => notification.position).forEach((notifications, live) => {
    const elements = notifications.slice(-maxOf(host)).map((notification) => fromTemplate(host, notification)).filter((element) => element !== null);
    place(host, live, atBottom(host, live) ? elements : elements.reverse());
  });
}
function fromTemplate(host, sent) {
  const of = (type) => host.querySelector(`:scope > template[${TEMPLATE}="${type}"]`);
  const template = of(sent.level) ?? (LEVELS.has(sent.level) ? null : of("info"));
  const copy = template?.content.firstElementChild?.cloneNode(true);
  if (!(copy instanceof HTMLElement)) {
    console.error(`@antilia/rendered: ${SHOW}: the notifications have no template of the level ${sent.level}`);
    return null;
  }
  const prefix = host.id || "antilia-notifications";
  do {
    made += 1;
  } while (host.ownerDocument.getElementById(`${prefix}~${made}`));
  copy.id = `${prefix}~${made}`;
  const title = copy.querySelector(`.${TITLE}`);
  if (title) {
    if (sent.title !== "") {
      title.textContent = sent.title;
    }
    title.id = `${copy.id}-title`;
    copy.setAttribute("aria-labelledby", title.id);
  }
  const body = copy.querySelector(`.${BODY}`);
  if (sent.body === "") {
    body?.remove();
  } else if (body) {
    body.textContent = sent.body;
  }
  if (sent.timeout !== void 0) {
    copy.dataset.timeout = String(sent.timeout);
  }
  if (sent.position !== void 0) {
    copy.setAttribute(POSITION, sent.position);
  }
  return copy;
}
function startNotifications(adapter, document = window.document) {
  const running = started.get(document);
  if (running) {
    return running;
  }
  const page = {
    hosts: [],
    pending: [],
    flushing: false,
    listened: /* @__PURE__ */ new WeakSet(),
    listening: new AbortController()
  };
  document.addEventListener("toggle", (event) => toggled(page, event), {
    capture: true,
    signal: page.listening.signal
  });
  const unsubscribe = [
    adapter.register(SHOW, (sent) => show(page, sent)),
    adapter.register(CLOSE_ALL, () => closeAll(page)),
    adapter.onNodeAdded((element) => start(page, element)),
    adapter.onNodeRemoving((element) => removing(page, element))
  ];
  start(page, document);
  const stop2 = () => {
    if (started.get(document) === stop2) {
      started.delete(document);
      page.listening.abort();
      unsubscribe.forEach((each) => each());
    }
  };
  started.set(document, stop2);
  return stop2;
}
export {
  CLOSE_ALL,
  LEAVE,
  MAX,
  PENDING,
  POSITIONS,
  SHOW,
  startNotifications
};
