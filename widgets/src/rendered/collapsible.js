/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/collapsible.ts
var EXPANDED = "data-antilia-expanded";
var TOGGLE = "toggle";
var started = /* @__PURE__ */ new WeakMap();
function startCollapsibles(adapter, page = document) {
  const before = started.get(page);
  if (before) {
    return before;
  }
  const toggled = (event) => {
    const details = event.target;
    if (!(details instanceof Element) || details.localName !== "details" || !details.classList.contains("antilia-collapsible") || !details.hasAttribute(EXPANDED)) {
      return;
    }
    const open = details.open;
    if (details.getAttribute(EXPANDED) === "true" !== open && adapter.fire(details, TOGGLE, { open })) {
      details.setAttribute(EXPANDED, String(open));
    }
  };
  page.addEventListener(TOGGLE, toggled, true);
  const stop = () => {
    if (started.get(page) === stop) {
      started.delete(page);
      page.removeEventListener(TOGGLE, toggled, true);
    }
  };
  started.set(page, stop);
  return stop;
}
export {
  EXPANDED,
  TOGGLE,
  startCollapsibles
};
