/* Advanced Widgets (https://github.com/reiern70/advanced-widgets), @antilia/rendered, built by scripts/build.mjs. Apache-2.0. */

// src/adapter.ts
var CALL_NAME = /^[a-z][a-z0-9.-]*$/;
var noServer = Object.freeze({
  name: "none",
  fire: () => false,
  takes: () => false,
  onNodeAdded: () => () => void 0,
  onNodeRemoving: () => () => void 0,
  onCall: () => () => void 0,
  register: (name) => {
    checkCallName(name);
    return () => void 0;
  },
  resourceUrl: () => null,
  token: () => null,
  headers: () => Object.freeze({})
});
var EVENT = /^[a-z][a-z0-9-]*$/;
function fieldsOf(fields = {}) {
  const list = [];
  for (const [name, value] of Object.entries(fields)) {
    const values = Array.isArray(value) ? value : [value];
    for (const each of values) {
      if (each !== null && each !== void 0) {
        list.push({ name, value: String(each) });
      }
    }
  }
  return list;
}
function routeOf(element, prefix, event) {
  return EVENT.test(event) ? element.closest(`[${prefix}${event}]`) : null;
}
function checkCallName(name) {
  if (typeof name !== "string" || !CALL_NAME.test(name)) {
    throw new TypeError(`@antilia/rendered: "${String(name)}" is no name of a function an answer calls`);
  }
}
function sameOrigin(url, document2) {
  if (url === null || url.trim() === "") {
    return null;
  }
  try {
    const resolved = new URL(url, document2.baseURI);
    const page = new URL(document2.URL);
    return (resolved.protocol === "http:" || resolved.protocol === "https:") && resolved.origin === page.origin ? url : null;
  } catch {
    return null;
  }
}
function withQuery(url, fields = {}) {
  const pairs = fieldsOf(fields).map(({ name, value }) => `${encodeURIComponent(name)}=${encodeURIComponent(value)}`);
  if (pairs.length === 0) {
    return url;
  }
  const hash = url.indexOf("#");
  const path = hash < 0 ? url : url.slice(0, hash);
  const fragment = hash < 0 ? "" : url.slice(hash);
  const joint = !path.includes("?") ? "?" : path.endsWith("?") || path.endsWith("&") ? "" : "&";
  return `${path}${joint}${pairs.join("&")}${fragment}`;
}
function fieldsFrom(sent) {
  const pairs = Array.isArray(sent) ? sent.flatMap((each) => {
    const { name, value } = each ?? {};
    return typeof name === "string" ? [[name, value]] : [];
  }) : typeof sent === "object" && sent !== null ? Object.entries(sent) : [];
  const fields = {};
  for (const [name, value] of pairs) {
    const values = (Array.isArray(value) ? value : [value]).filter(
      (each) => ["string", "number", "boolean"].includes(typeof each)
    );
    for (const each of values) {
      const before = fields[name];
      fields[name] = before === void 0 ? each : [...Array.isArray(before) ? before : [before], each];
    }
  }
  for (const value of Object.values(fields)) {
    if (Array.isArray(value)) {
      Object.freeze(value);
    }
  }
  return Object.freeze(fields);
}
var calls = /* @__PURE__ */ new WeakMap();
function callOf(kept, read) {
  if (typeof kept !== "object" || kept === null) {
    return null;
  }
  let call = calls.get(kept);
  if (!call) {
    const made = read(kept);
    if (!made) {
      return null;
    }
    call = Object.freeze({ element: made.element, event: made.event, fields: made.fields });
    calls.set(kept, call);
  }
  return call;
}

// src/adapters/bails.ts
var BAILS_EVENT_PREFIX = "data-bails-on-";
var BAILS_TOKEN = "bails-token";
var BAILS_TOKEN_HEADER = "Bails-Token";
var BAILS_STATE = "bails-state";
var BAILS_STATE_PARAM = "s";
var CALL_TOPICS = [
  ["start", "AJAX_CALL_INIT", "/ajax/call/init"],
  ["success", "AJAX_CALL_SUCCESS", "/ajax/call/success"],
  ["done", "AJAX_CALL_DONE", "/ajax/call/done"]
];
var registered = /* @__PURE__ */ new WeakMap();
function pageClient() {
  return window.Bails;
}
function meta(name) {
  return document.querySelector(`meta[name="${name}"]`)?.getAttribute("content") || null;
}
function readCall(kept) {
  const { element, e, ep } = kept;
  return element instanceof Element && typeof e === "string" ? { element, event: e, fields: fieldsFrom(ep) } : null;
}
function bailsAdapter(client = pageClient) {
  return {
    name: "bails",
    fire(element, event, fields) {
      const bails = client();
      return !!bails && routeOf(element, BAILS_EVENT_PREFIX, event) !== null && bails.fire(element, event, fields);
    },
    takes(element, event) {
      return !!client() && routeOf(element, BAILS_EVENT_PREFIX, event) === element;
    },
    onNodeAdded(listener) {
      return client()?.onNodeAdded(listener) ?? (() => void 0);
    },
    onNodeRemoving(listener) {
      return client()?.onNodeRemoving?.(listener) ?? (() => void 0);
    },
    onCall(listener) {
      const events = client()?.Event;
      if (!events?.subscribe) {
        return () => void 0;
      }
      const stops = CALL_TOPICS.map(
        ([phase, key, topic]) => events.subscribe(events.Topic?.[key] ?? topic, (_event, kept) => {
          const call = callOf(kept, readCall);
          if (call) {
            listener(call, phase);
          }
        })
      );
      return () => stops.forEach((stop) => stop());
    },
    register(name, fn) {
      checkCallName(name);
      const bails = client();
      if (!bails?.register) {
        return () => void 0;
      }
      const names = registered.get(bails) ?? /* @__PURE__ */ new Set();
      registered.set(bails, names);
      if (names.has(name)) {
        throw new Error(`@antilia/rendered: a function is registered as "${name}" already`);
      }
      names.add(name);
      let live = true;
      bails.register(name, (args) => {
        if (live) {
          fn(args);
        }
      });
      return () => {
        if (live) {
          live = false;
          names.delete(name);
        }
      };
    },
    resourceUrl(url, fields = {}) {
      const own = sameOrigin(url, document);
      const state = meta(BAILS_STATE);
      return own === null ? null : withQuery(own, state === null ? fields : { ...fields, [BAILS_STATE_PARAM]: state });
    },
    token() {
      return meta(BAILS_TOKEN);
    },
    headers() {
      const token = meta(BAILS_TOKEN);
      const headers = token === null ? {} : { [BAILS_TOKEN_HEADER]: token };
      return Object.freeze(headers);
    }
  };
}
export {
  BAILS_EVENT_PREFIX,
  BAILS_STATE,
  BAILS_STATE_PARAM,
  BAILS_TOKEN,
  BAILS_TOKEN_HEADER,
  bailsAdapter
};
