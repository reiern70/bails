/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/clipboard.ts
var COPY = "data-antilia-copy";
var COPY_ON = "data-antilia-copy-on";
var COPIED = "data-antilia-copied";
var HOST_CLASS = "data-antilia-host-class";
var MARK = "antilia-clipboard-copied";
var BUFFER = "antilia-clipboard-buffer";
var STATUS = "antilia-clipboard-status";
var SHOWN = 1500;
var COPY_CALL = "antilia.clipboard.copy";
var MAX_TEXT = 64 * 1024;
var shown = /* @__PURE__ */ new WeakMap();
var started = /* @__PURE__ */ new WeakMap();
function windowOf(page) {
  return page.defaultView ?? window;
}
function copyOf(button, selector) {
  const template = button.querySelector(":scope > template");
  const part = template?.content.querySelector(selector)?.cloneNode(true);
  return part instanceof Element ? part : null;
}
function status(button) {
  const page = button.ownerDocument;
  const found = page.getElementById(STATUS);
  if (found) {
    return found;
  }
  const made = copyOf(button, '[role="status"]');
  if (!(made instanceof HTMLElement) || !page.body) {
    return null;
  }
  made.id = STATUS;
  page.body.append(made);
  return made;
}
function start(root) {
  const button = root instanceof Element && root.matches(`[${COPY}]`) ? root : root.querySelector(`[${COPY}]`);
  if (button) {
    status(button);
  }
}
function copyThroughBuffer(text, page, button) {
  const before = page.activeElement;
  const buffer = page.createElement("textarea");
  buffer.className = BUFFER;
  buffer.value = text;
  buffer.readOnly = true;
  buffer.tabIndex = -1;
  buffer.setAttribute("aria-hidden", "true");
  page.body.append(buffer);
  try {
    buffer.select();
    if (!page.execCommand("copy")) {
      throw new Error("the browser copies nothing");
    }
  } finally {
    buffer.remove();
    button?.focus({ preventScroll: true });
    if (page.activeElement !== button && before instanceof HTMLElement) {
      before.focus({ preventScroll: true });
    }
  }
}
async function write(text, page, button) {
  const clipboard = windowOf(page).navigator.clipboard;
  if (clipboard && typeof clipboard.writeText === "function") {
    try {
      await clipboard.writeText(text);
      return;
    } catch {
    }
  }
  copyThroughBuffer(text, page, button);
}
function showMark(button) {
  const view = windowOf(button.ownerDocument);
  const before = shown.get(button);
  if (before) {
    view.clearTimeout(before.timer);
    before.mark.remove();
    button.classList.remove(...before.added);
  }
  const mark = copyOf(button, `.${MARK}`);
  if (!mark) {
    return;
  }
  const classes = (button.getAttribute(HOST_CLASS) ?? "").split(/\s+/).filter((name) => name !== "");
  const added = classes.filter((name) => !button.classList.contains(name));
  button.classList.add(...added);
  button.append(mark);
  const timer = view.setTimeout(() => {
    mark.remove();
    button.classList.remove(...added);
    shown.delete(button);
  }, SHOWN);
  shown.set(button, { mark, added, timer });
}
async function copy(button) {
  const text = button.getAttribute(COPY) ?? "";
  try {
    await write(text, button.ownerDocument, button);
  } catch (problem) {
    console.error("@antilia/rendered: the text could not be copied", problem);
    return;
  }
  showMark(button);
  const region = status(button);
  if (region) {
    region.textContent = button.getAttribute(COPIED) ?? "";
  }
}
async function copySent(page, sent) {
  const text = typeof sent === "object" && sent !== null ? sent.text : void 0;
  if (typeof text !== "string") {
    return;
  }
  if (text.length > MAX_TEXT) {
    console.error(`@antilia/rendered: a text of ${text.length} characters is not copied, more than ${MAX_TEXT}`);
    return;
  }
  try {
    await write(text, page);
  } catch (problem) {
    console.error("@antilia/rendered: the text could not be copied", problem);
  }
}
function onEvent(event) {
  const target = event.target;
  const button = target instanceof Element ? target.closest(`[${COPY}]`) : null;
  if (!button || (button.getAttribute(COPY_ON) ?? "click") !== event.type) {
    return;
  }
  if (event.type === "dblclick") {
    windowOf(button.ownerDocument).getSelection()?.removeAllRanges();
  }
  void copy(button);
}
function startClipboard(adapter, page = document) {
  const running = started.get(page);
  if (running) {
    return running;
  }
  page.addEventListener("click", onEvent);
  page.addEventListener("dblclick", onEvent);
  const unsubscribe = [adapter.register(COPY_CALL, (sent) => void copySent(page, sent)), adapter.onNodeAdded(start)];
  start(page);
  const stop = () => {
    if (started.get(page) === stop) {
      started.delete(page);
      page.removeEventListener("click", onEvent);
      page.removeEventListener("dblclick", onEvent);
      unsubscribe.forEach((each) => each());
    }
  };
  started.set(page, stop);
  return stop;
}
export {
  COPIED,
  COPY,
  COPY_CALL,
  COPY_ON,
  HOST_CLASS,
  MAX_TEXT,
  SHOWN,
  STATUS,
  startClipboard
};
