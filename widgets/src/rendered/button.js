/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/button.ts
var BUSY_CLASS = "ant-button--busy";
var BUSY_ON = "data-antilia-busy";
var BUSY_CALL = "antilia.button.busy";
var MAX_ID = 256;
var running = /* @__PURE__ */ new WeakMap();
var started = /* @__PURE__ */ new WeakMap();
function setButtonBusy(button, busy) {
  if (!button) {
    return;
  }
  button.classList.toggle(BUSY_CLASS, busy);
  if (busy) {
    button.setAttribute("aria-busy", "true");
  } else {
    button.removeAttribute("aria-busy");
  }
}
function isButtonBusy(button) {
  return !!button?.classList.contains(BUSY_CLASS);
}
function guard(event) {
  const target = event.target instanceof Element ? event.target : null;
  if (isButtonBusy(target?.closest(`.${BUSY_CLASS}`))) {
    event.preventDefault();
    event.stopImmediatePropagation();
  }
}
function busySent(page, sent) {
  const { id, busy } = typeof sent === "object" && sent !== null ? sent : {};
  if (typeof id !== "string" || id === "" || id.length > MAX_ID || typeof busy !== "boolean") {
    return;
  }
  const button = page.getElementById(id);
  if (button?.classList.contains("ant-button")) {
    setButtonBusy(button, busy);
  }
}
function onCall(call, phase) {
  const button = call.element;
  if (button.getAttribute(BUSY_ON) !== "call" || phase === "success") {
    return;
  }
  const calls = Math.max(0, (running.get(button) ?? 0) + (phase === "start" ? 1 : -1));
  if (calls === 0) {
    running.delete(button);
  } else {
    running.set(button, calls);
  }
  setButtonBusy(button, calls > 0);
}
function startButtons(adapter, page = document) {
  const before = started.get(page);
  if (before) {
    return before;
  }
  page.addEventListener("click", guard, true);
  const unsubscribe = [adapter.register(BUSY_CALL, (sent) => busySent(page, sent)), adapter.onCall(onCall)];
  const stop = () => {
    if (started.get(page) === stop) {
      started.delete(page);
      page.removeEventListener("click", guard, true);
      unsubscribe.forEach((each) => each());
    }
  };
  started.set(page, stop);
  return stop;
}
export {
  BUSY_CALL,
  BUSY_CLASS,
  BUSY_ON,
  MAX_ID,
  isButtonBusy,
  setButtonBusy,
  startButtons
};
