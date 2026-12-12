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
function checkCallName(name) {
  if (typeof name !== "string" || !CALL_NAME.test(name)) {
    throw new TypeError(`@antilia/rendered: "${String(name)}" is no name of a function an answer calls`);
  }
}
function sameOrigin(url, document) {
  if (url === null || url.trim() === "") {
    return null;
  }
  try {
    const resolved = new URL(url, document.baseURI);
    const page = new URL(document.URL);
    return (resolved.protocol === "http:" || resolved.protocol === "https:") && resolved.origin === page.origin ? url : null;
  } catch {
    return null;
  }
}

// src/uploader.ts
var FIELD = "data-antilia-upload";
var TUS = "1.0.0";
var ERROR_HEADER = "antilia-upload-error";
var AT_ONCE = 3;
var UPLOAD_CALLS = Object.freeze({
  start: "antilia.upload.start",
  pause: "antilia.upload.pause",
  resume: "antilia.upload.resume",
  cancel: "antilia.upload.cancel"
});
var UNKNOWN_TYPE = "application/octet-stream";
var MOST_TRIES = 6;
var LONGEST_WAIT = 30;
var MOST_REMEMBERED = 20;
var STORAGE = "antilia-upload:";
var REMEMBERED_FOR = 60 * 60 * 1e3;
var PICKER_OVER = "antilia-file-picker-over";
var UNITS = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"];
var started = /* @__PURE__ */ new WeakMap();
function windowOf(page) {
  return page.defaultView ?? window;
}
function fill(text2, args) {
  return text2.split(/\{(\d+)\}/).map((part2, index) => index % 2 === 1 ? args[Number(part2)] ?? `{${part2}}` : part2).join("");
}
function text(field, name, ...args) {
  return fill(field.texts.get(name) ?? "", args);
}
function refusal(field, key) {
  return key === null ? null : field.errors.get(key) ?? null;
}
function size(field, bytes) {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 || value >= 10 ? 0 : 1;
  return format(
    field.locale,
    { style: "unit", unit: UNITS[unit], unitDisplay: "short", maximumFractionDigits: digits },
    value
  );
}
function duration(field, seconds) {
  const whole2 = Math.max(1, Math.round(seconds));
  const [unit, value] = whole2 < 60 ? ["second", whole2] : whole2 < 3600 ? ["minute", Math.round(whole2 / 60)] : ["hour", Math.round(whole2 / 360) / 10];
  return format(field.locale, { style: "unit", unit, unitDisplay: "short", maximumFractionDigits: 1 }, value);
}
function format(locale, options, value) {
  try {
    return new Intl.NumberFormat(locale, options).format(value);
  } catch {
    return new Intl.NumberFormat(void 0, options).format(value);
  }
}
function whole(value, fallback) {
  return value !== null && /^\d{1,16}$/.test(value) ? Number(value) : fallback;
}
function classes(element, names, on) {
  for (const name of names.split(/\s+/).filter((each) => each !== "")) {
    element.classList.toggle(name, on);
  }
}
function uploadUrl(field, raw) {
  if (raw === null) {
    return null;
  }
  const { document } = field.page;
  let url;
  let endpoint;
  let origin;
  try {
    origin = new URL(document.URL).origin;
    endpoint = new URL(field.endpoint, document.baseURI);
    url = new URL(raw, endpoint);
  } catch {
    return null;
  }
  const below = `${endpoint.pathname.replace(/\/$/, "")}/`;
  const id = url.pathname.slice(below.length);
  if (url.origin !== origin || endpoint.origin !== origin || url.search !== "" || url.hash !== "" || url.username !== "" || url.password !== "" || !url.pathname.startsWith(below) || !/^[A-Za-z0-9_-]{1,128}$/.test(id)) {
    return null;
  }
  return url.href;
}
function send(page, method, url, headers, body, progress2) {
  const request = new page.view.XMLHttpRequest();
  const answer = new Promise((resolve) => {
    request.addEventListener(
      "loadend",
      () => resolve({ status: request.status, header: (name) => request.getResponseHeader(name) })
    );
  });
  request.open(method, url);
  request.setRequestHeader("Tus-Resumable", TUS);
  if (sameOrigin(url, page.document) !== null) {
    for (const [name, value] of Object.entries(page.adapter.headers())) {
      request.setRequestHeader(name, value);
    }
  }
  for (const [name, value] of Object.entries(headers)) {
    request.setRequestHeader(name, value);
  }
  if (progress2) {
    request.upload.addEventListener("progress", (event) => progress2(event.loaded));
  }
  request.send(body);
  return { request, answer };
}
function grantOf(field) {
  return field.element.querySelector(':scope > input[type="hidden"][name$=".grant"]')?.value ?? "";
}
function granted(field, url) {
  const grant = grantOf(field);
  return grant === "" ? url : field.page.adapter.resourceUrl(url, { grant }) ?? url;
}
function base64(text2) {
  let binary = "";
  for (const byte of new TextEncoder().encode(text2)) {
    binary += String.fromCharCode(byte);
  }
  return btoa(binary);
}
function fingerprintOf(file) {
  return { name: file.name, size: file.size, type: file.type, modified: file.lastModified };
}
function same(a, b) {
  return a.name === b.name && a.size === b.size && (a.type || UNKNOWN_TYPE) === (b.type || UNKNOWN_TYPE) && a.modified === b.modified;
}
function remembered(field) {
  let stored;
  try {
    stored = JSON.parse(field.page.view.localStorage.getItem(field.storage) ?? "[]");
  } catch {
    stored = [];
  }
  const now = Date.now();
  const kept = [];
  for (const entry of Array.isArray(stored) ? stored : []) {
    if (typeof entry !== "object" || entry === null) {
      continue;
    }
    const { url, name, size: size2, type, modified, expires } = entry;
    const valid = typeof url === "string" && typeof name === "string" && name.length <= 1024 && typeof size2 === "number" && Number.isSafeInteger(size2) && size2 >= 0 && typeof type === "string" && type.length <= 255 && typeof modified === "number" && typeof expires === "number" && expires > now && uploadUrl(field, url) === url;
    if (valid) {
      kept.push({ url, name, size: size2, type, modified, expires });
    }
  }
  return kept.slice(-MOST_REMEMBERED);
}
function keep(field, entries) {
  try {
    const storage = field.page.view.localStorage;
    if (entries.length === 0) {
      storage.removeItem(field.storage);
    } else {
      storage.setItem(field.storage, JSON.stringify(entries.slice(-MOST_REMEMBERED)));
    }
  } catch {
  }
}
function remember(upload) {
  const { field, url } = upload;
  if (url === null || !field.remember) {
    return;
  }
  const entries = remembered(field).filter((entry) => entry.url !== url);
  entries.push({ url, ...upload.fingerprint, expires: upload.expires });
  keep(field, entries);
}
function forget(upload) {
  const { field, url } = upload;
  if (url !== null) {
    keep(
      field,
      remembered(field).filter((entry) => entry.url !== url)
    );
  }
}
function expiry(answer) {
  const told = Date.parse(answer.header("upload-expires") ?? "");
  return Number.isNaN(told) ? Date.now() + REMEMBERED_FOR : told;
}
function part(field, selector) {
  const found = field.template.content.querySelector(selector);
  if (!found) {
    throw new Error(`@antilia/rendered: the upload field has no ${selector} in its template`);
  }
  return found.cloneNode(true);
}
function of(upload, selector) {
  return upload.item.querySelector(selector);
}
function added(field, fingerprint, file, state) {
  const item = part(field, "li");
  const upload = {
    field,
    item,
    file,
    fingerprint,
    url: null,
    offset: 0,
    going: 0,
    state,
    request: null,
    run: 0,
    tries: 0,
    restarted: false,
    tried: false,
    timer: 0,
    expires: 0,
    rate: 0,
    sample: null
  };
  const name = of(upload, ".antilia-resumable-upload-name");
  if (name) {
    name.textContent = fingerprint.name;
  }
  of(upload, "progress")?.setAttribute("aria-label", fingerprint.name);
  listen(upload);
  field.uploads.push(upload);
  field.list.append(item);
  return upload;
}
function listen(upload) {
  const signal = upload.field.page.listening.signal;
  of(upload, ".antilia-resumable-upload-play")?.addEventListener("click", () => play(upload), { signal });
  of(upload, ".antilia-resumable-upload-pause")?.addEventListener("click", () => pause(upload), { signal });
  of(upload, ".antilia-resumable-upload-stop")?.addEventListener("click", () => cancel(upload), { signal });
}
function show(upload, quiet = false) {
  const { field, item, state, fingerprint } = upload;
  const done = state === "done";
  const failed = state === "failed" || state === "canceled";
  const stopped = state === "paused" || state === "offline" || state === "interrupted";
  const ready = state === "ready";
  item.dataset.state = state;
  classes(item, field.element.getAttribute("data-item-done") ?? "", done);
  classes(item, field.element.getAttribute("data-item-failed") ?? "", failed);
  classes(item, field.element.getAttribute("data-item-paused") ?? "", stopped);
  const name = fingerprint.name;
  const sizeText = of(upload, ".antilia-resumable-upload-size");
  if (sizeText) {
    sizeText.textContent = size(field, fingerprint.size);
  }
  const live2 = state === "queued" || state === "starting" || state === "uploading" || state === "retrying";
  const canPlay = stopped && (upload.file !== null || state === "interrupted") || (state === "failed" && upload.tried || ready) && upload.file !== null;
  const playButton = of(upload, ".antilia-resumable-upload-play");
  if (playButton) {
    const label2 = upload.file === null && state === "interrupted" ? text(field, "continue-file", name) : text(field, ready ? "start" : "resume", name);
    playButton.hidden = !canPlay;
    playButton.setAttribute("aria-label", label2);
    playButton.title = label2;
    playButton.disabled = field.disabled;
  }
  const pauseButton = of(upload, ".antilia-resumable-upload-pause");
  if (pauseButton) {
    pauseButton.hidden = !live2;
    pauseButton.setAttribute("aria-label", text(field, "pause", name));
    pauseButton.title = text(field, "pause", name);
    pauseButton.disabled = field.disabled;
  }
  const stopButton = of(upload, ".antilia-resumable-upload-stop");
  if (stopButton) {
    const label2 = done || failed ? text(field, "remove", name) : text(field, "cancel", name);
    stopButton.setAttribute("aria-label", label2);
    stopButton.title = label2;
    stopButton.disabled = field.disabled;
  }
  const sent = Math.min(fingerprint.size, upload.offset + upload.going);
  const percent = done ? 100 : fingerprint.size === 0 ? 0 : Math.floor(sent / fingerprint.size * 100);
  const shown = format(field.locale, { style: "percent", maximumFractionDigits: 0 }, percent / 100);
  const measureless = state === "starting" && sent === 0;
  const progress2 = of(upload, "progress");
  if (progress2) {
    if (measureless) {
      progress2.removeAttribute("value");
      progress2.textContent = "";
    } else {
      progress2.value = percent;
      progress2.textContent = shown;
    }
  }
  const label = of(upload, ".antilia-progress-bar-label");
  if (label) {
    label.textContent = shown;
    label.hidden = measureless;
  }
  const status = of(upload, ".antilia-upload-status");
  const said = statusOf(upload, sent);
  if (status) {
    status.textContent = said;
    classes(status, field.element.getAttribute("data-status-done") ?? "", done);
    classes(status, field.element.getAttribute("data-status-failed") ?? "", failed);
  }
  if (!quiet) {
    announce(field, `${name}: ${said}`);
  }
  update(field);
}
function statusOf(upload, sent) {
  const { field, fingerprint } = upload;
  const amounts = [size(field, sent), size(field, fingerprint.size)];
  switch (upload.state) {
    case "ready":
      return text(field, "ready");
    case "queued":
      return text(field, "queued");
    case "starting":
      return text(field, "starting");
    case "uploading": {
      const parts = [text(field, "sent", ...amounts)];
      if (upload.rate > 0) {
        parts.push(text(field, "rate", size(field, upload.rate)));
        parts.push(text(field, "remaining", duration(field, (fingerprint.size - sent) / upload.rate)));
      }
      return parts.join(" · ");
    }
    case "paused":
      return text(field, "paused", ...amounts);
    case "retrying":
      return text(field, "retrying", duration(field, waitOf(upload)));
    case "offline":
      return text(field, "disconnected", ...amounts);
    case "interrupted":
      return text(field, "interrupted", ...amounts);
    case "done":
      return text(field, "done", size(field, fingerprint.size));
    case "canceled":
      return text(field, "canceled");
    case "failed":
      return upload.item.dataset.failure ?? text(field, "failed");
  }
}
function waitOf(upload) {
  return Number(upload.item.dataset.wait ?? "1");
}
function announce(field, words) {
  field.announcer.textContent = words;
}
function update(field) {
  const states = field.uploads.map((upload) => upload.state);
  const any = (...wanted) => states.some((state) => wanted.includes(state));
  field.list.hidden = field.uploads.length === 0;
  if (any("starting", "uploading", "retrying")) {
    field.list.setAttribute("aria-busy", "true");
  } else {
    field.list.removeAttribute("aria-busy");
  }
  field.pauseAll.hidden = !any("queued", "starting", "uploading", "retrying");
  field.resumeAll.hidden = !field.uploads.some(resumable);
  field.clear.hidden = !any("done", "failed", "canceled");
  field.toolbar.hidden = field.uploads.length === 0;
}
function resumable(upload) {
  return (["ready", "paused", "offline"].includes(upload.state) || upload.state === "failed" && upload.tried) && upload.file !== null;
}
function going(field) {
  let count = 0;
  for (const each of field.page.fields.values()) {
    if (each === field || field.atOnce === null && each.atOnce === null) {
      count += each.uploads.filter((upload) => upload.state === "starting" || upload.state === "uploading").length;
    }
  }
  return count;
}
function next(page) {
  for (const field of page.fields.values()) {
    for (const upload of field.uploads) {
      if (upload.state === "queued" && going(field) < (field.atOnce ?? AT_ONCE)) {
        void run(upload);
      }
    }
  }
}
function tell(field, event, fields) {
  const adapter = field.page.adapter;
  if (adapter.takes(field.element, event)) {
    adapter.fire(field.element, event, fields);
  }
}
function halt(upload) {
  upload.run += 1;
  upload.field.page.view.clearTimeout(upload.timer);
  upload.timer = 0;
  const request = upload.request;
  upload.request = null;
  request?.abort();
  upload.going = 0;
  upload.sample = null;
  upload.rate = 0;
  return upload.run;
}
function fail(upload, key, why) {
  halt(upload);
  forget(upload);
  upload.url = null;
  upload.state = "failed";
  upload.item.dataset.failure = why;
  show(upload);
  tell(upload.field, "failed", { name: upload.fingerprint.name, error: key });
  next(upload.field.page);
}
async function run(upload) {
  const file = upload.file;
  if (file === null) {
    return;
  }
  const run2 = halt(upload);
  const field = upload.field;
  const page = field.page;
  upload.tried = true;
  upload.state = upload.url === null ? "starting" : "uploading";
  show(upload);
  const current = () => upload.run === run2;
  if (upload.url === null) {
    const url = page.adapter.resourceUrl(field.endpoint, { grant: grantOf(field) });
    if (url === null) {
      fail(upload, "failed", text(field, "failed"));
      return;
    }
    const place = field.element.getAttribute("data-place");
    const metadata = [
      `filename ${base64(file.name)}`,
      `filetype ${base64(file.type || UNKNOWN_TYPE)}`,
      `lastmodified ${base64(String(file.lastModified))}`,
      ...place ? [`place ${base64(place)}`] : []
    ].join(",");
    const sent = send(page, "POST", url, { "Upload-Length": String(file.size), "Upload-Metadata": metadata }, null);
    upload.request = sent.request;
    const answer = await sent.answer;
    if (!current()) {
      return;
    }
    upload.request = null;
    if (answer.status !== 201) {
      trouble(upload, answer);
      return;
    }
    const location = uploadUrl(field, answer.header("location"));
    if (location === null) {
      fail(upload, "failed", text(field, "failed"));
      return;
    }
    upload.url = location;
    upload.offset = 0;
    upload.expires = expiry(answer);
    remember(upload);
  } else {
    const sent = send(page, "HEAD", granted(field, upload.url), {}, null);
    upload.request = sent.request;
    const answer = await sent.answer;
    if (!current()) {
      return;
    }
    upload.request = null;
    if (answer.status !== 200) {
      trouble(upload, answer);
      return;
    }
    const offset = whole(answer.header("upload-offset"), -1);
    if (offset < 0 || offset > file.size || whole(answer.header("upload-length"), -1) !== file.size) {
      lost(upload);
      return;
    }
    upload.offset = offset;
    upload.expires = expiry(answer);
    remember(upload);
  }
  upload.state = "uploading";
  show(upload, true);
  while (upload.offset < file.size) {
    const url = upload.url;
    if (url === null) {
      return;
    }
    const piece = file.slice(upload.offset, Math.min(file.size, upload.offset + field.chunkSize));
    const sent = send(
      page,
      "PATCH",
      granted(field, url),
      { "Content-Type": "application/offset+octet-stream", "Upload-Offset": String(upload.offset) },
      piece,
      (bytes) => {
        if (current()) {
          progress(upload, bytes);
        }
      }
    );
    upload.request = sent.request;
    const answer = await sent.answer;
    if (!current()) {
      return;
    }
    upload.request = null;
    upload.going = 0;
    if (answer.status !== 204) {
      trouble(upload, answer);
      return;
    }
    const offset = whole(answer.header("upload-offset"), -1);
    if (offset <= upload.offset || offset > file.size) {
      lost(upload);
      return;
    }
    upload.offset = offset;
    upload.tries = 0;
    upload.expires = expiry(answer);
    remember(upload);
    show(upload, true);
  }
  finish(upload);
}
function progress(upload, bytes) {
  upload.going = bytes;
  const now = upload.field.page.view.performance.now();
  const sent = upload.offset + bytes;
  const sample = upload.sample;
  if (sample === null) {
    upload.sample = { at: now, bytes: sent };
  } else if (now - sample.at >= 500) {
    const rate = (sent - sample.bytes) * 1e3 / (now - sample.at);
    upload.rate = upload.rate === 0 ? rate : upload.rate * 0.7 + rate * 0.3;
    upload.sample = { at: now, bytes: sent };
  }
  show(upload, true);
}
function finish(upload) {
  const { field, url, fingerprint } = upload;
  halt(upload);
  forget(upload);
  const id = url === null ? "" : new URL(url).pathname.split("/").pop() ?? "";
  const input = field.page.document.createElement("input");
  input.type = "hidden";
  input.name = field.native.name;
  input.value = id;
  upload.item.append(input);
  upload.item.dataset.uploadId = id;
  upload.file = null;
  upload.state = "done";
  show(upload);
  tell(field, "uploaded", { id, name: fingerprint.name, type: fingerprint.type || UNKNOWN_TYPE, size: fingerprint.size });
  next(field.page);
}
function trouble(upload, answer) {
  const { field } = upload;
  const page = field.page;
  const status = answer.status;
  const key = answer.header(ERROR_HEADER);
  const told = refusal(field, key);
  if (key !== null && told !== null && key !== "antilia-upload-lost") {
    fail(upload, key, told);
    return;
  }
  if (status === 404 || status === 410 || key === "antilia-upload-lost") {
    lost(upload);
    return;
  }
  if (status === 409) {
    upload.tries += 1;
    if (upload.tries > MOST_TRIES) {
      fail(upload, "failed", text(field, "failed"));
    } else {
      upload.state = "queued";
      next(page);
    }
    return;
  }
  if (status !== 0 && status !== 423 && status < 500) {
    fail(upload, "server-error", text(field, "server-error", String(status)));
    return;
  }
  if (!page.view.navigator.onLine) {
    halt(upload);
    upload.state = "offline";
    show(upload);
    announce(field, text(field, "offline"));
    next(page);
    return;
  }
  upload.tries += 1;
  if (upload.tries > MOST_TRIES) {
    if (status === 0) {
      fail(upload, "lost", text(field, "lost"));
    } else {
      fail(upload, "server-error", text(field, "server-error", String(status)));
    }
    return;
  }
  retry(upload, Math.min(LONGEST_WAIT, 2 ** (upload.tries - 1)));
}
function retry(upload, seconds) {
  const page = upload.field.page;
  const run2 = halt(upload);
  upload.state = "retrying";
  upload.item.dataset.wait = String(seconds);
  show(upload);
  next(page);
  let left = seconds;
  const tick = () => {
    if (upload.run !== run2) {
      return;
    }
    left -= 1;
    if (left <= 0) {
      upload.timer = 0;
      upload.state = "queued";
      show(upload, true);
      next(page);
    } else {
      upload.item.dataset.wait = String(left);
      show(upload, true);
      upload.timer = page.view.setTimeout(tick, 1e3);
    }
  };
  upload.timer = page.view.setTimeout(tick, 1e3);
}
function lost(upload) {
  const { field } = upload;
  if (upload.restarted || upload.file === null) {
    fail(upload, "antilia-upload-lost", refusal(field, "antilia-upload-lost") ?? text(field, "lost"));
    return;
  }
  halt(upload);
  forget(upload);
  upload.restarted = true;
  upload.url = null;
  upload.offset = 0;
  upload.state = "queued";
  show(upload, true);
  next(field.page);
}
function play(upload) {
  if (upload.field.disabled) {
    return;
  }
  if (upload.file === null) {
    if (upload.state === "interrupted") {
      upload.field.native.click();
    }
    return;
  }
  if (upload.state === "failed") {
    forget(upload);
    upload.url = null;
    upload.offset = 0;
    upload.restarted = false;
    delete upload.item.dataset.failure;
  }
  upload.tries = 0;
  upload.state = "queued";
  show(upload, true);
  next(upload.field.page);
}
function pause(upload) {
  if (upload.field.disabled || !["queued", "starting", "uploading", "retrying"].includes(upload.state)) {
    return;
  }
  const page = upload.field.page;
  const run2 = halt(upload);
  upload.state = "paused";
  show(upload);
  next(page);
  const url = upload.url;
  if (url === null) {
    return;
  }
  void send(page, "HEAD", granted(upload.field, url), {}, null).answer.then((answer) => {
    const offset = whole(answer.header("upload-offset"), -1);
    const still = upload.run === run2 && upload.state === "paused";
    if (still && answer.status === 200 && offset >= 0 && offset <= upload.fingerprint.size) {
      upload.offset = offset;
      upload.expires = expiry(answer);
      show(upload, true);
    }
  });
}
function cancel(upload) {
  const { field } = upload;
  if (field.disabled) {
    return;
  }
  const state = upload.state;
  halt(upload);
  forget(upload);
  if (upload.url !== null && state !== "failed" && state !== "canceled") {
    void send(field.page, "DELETE", granted(field, upload.url), {}, null).answer;
  }
  if (state === "done" || state === "failed" || state === "canceled") {
    take(upload);
  } else {
    upload.url = null;
    upload.file = null;
    upload.state = "canceled";
    show(upload);
    tell(field, "canceled", { name: upload.fingerprint.name });
  }
  next(field.page);
}
function take(upload) {
  const { field } = upload;
  upload.item.remove();
  field.uploads = field.uploads.filter((each) => each !== upload);
  update(field);
}
function takeFiles(field, files) {
  if (field.disabled || files.length === 0) {
    return;
  }
  const rejected = [];
  for (const file of files) {
    const fingerprint = fingerprintOf(file);
    const waiting2 = field.uploads.find(
      (upload2) => upload2.state === "interrupted" && upload2.file === null && same(upload2.fingerprint, fingerprint)
    );
    const state = field.autoStart ? "queued" : "ready";
    if (waiting2) {
      waiting2.file = file;
      waiting2.state = state;
      show(waiting2, true);
      continue;
    }
    if (!accepts(field, file)) {
      rejected.push(file.name);
      continue;
    }
    const held = field.uploads.filter((upload2) => upload2.state !== "failed" && upload2.state !== "canceled").length;
    const upload = added(field, fingerprint, file, state);
    if (file.size > field.maxSize) {
      fail(upload, "too-large", text(field, "too-large", size(field, field.maxSize)));
    } else if (held >= field.maxFiles) {
      fail(upload, "antilia-upload-too-many", refusal(field, "antilia-upload-too-many") ?? text(field, "failed"));
    } else {
      show(upload, true);
    }
  }
  field.error.hidden = rejected.length === 0;
  field.error.textContent = rejected.map((name) => text(field, "rejected", name)).join(" ");
  if (field.zone) {
    classes(field.zone, field.element.getAttribute("data-zone-invalid") ?? "", rejected.length > 0);
  }
  const waiting = field.uploads.some((upload) => upload.state === "interrupted" && upload.file === null);
  if (field.asking?.reason === "recalled" && !waiting) {
    answered(field);
  }
  next(field.page);
}
function accepts(field, file) {
  const accept = field.native.accept.trim();
  if (accept === "") {
    return true;
  }
  const name = file.name.toLowerCase();
  const type = file.type.toLowerCase();
  return accept.split(",").map((each) => each.trim().toLowerCase()).some(
    (each) => each.startsWith(".") ? name.endsWith(each) : each.endsWith("/*") ? type.startsWith(each.slice(0, -1)) : type === each
  );
}
function ask(field, reason, yes, no) {
  const words = part(field, ".antilia-resumable-upload-question-text");
  words.textContent = text(field, reason);
  const actions = part(field, ".antilia-resumable-upload-question-actions");
  for (const [selector, [label, action]] of [
    [".antilia-resumable-upload-question-resume", yes],
    [".antilia-resumable-upload-question-cancel", no]
  ]) {
    const button = actions.querySelector(selector);
    if (button) {
      const span = button.querySelector(":scope > span:last-of-type") ?? button;
      span.textContent = label;
      button.disabled = field.disabled;
      button.addEventListener("click", action, { signal: field.page.listening.signal });
    }
  }
  field.question.replaceChildren(words, actions);
  field.question.dataset.reason = reason;
  field.question.hidden = false;
  field.asking = { reason, yes, no };
  announce(field, words.textContent);
}
function answered(field) {
  field.question.hidden = true;
  field.question.replaceChildren();
  delete field.question.dataset.reason;
  field.asking = null;
}
async function recall(field) {
  if (field.remember && field.recall) {
    await remind(field);
  }
  offer(field);
}
async function remind(field) {
  const entries = remembered(field);
  keep(field, entries);
  if (entries.length === 0) {
    return;
  }
  const answers = await Promise.all(
    entries.map(async (entry) => ({
      entry,
      answer: await send(field.page, "HEAD", granted(field, entry.url), {}, null).answer
    }))
  );
  const still = [];
  for (const { entry, answer } of answers) {
    const offset = whole(answer.header("upload-offset"), -1);
    if (answer.status !== 200 || offset < 0 || whole(answer.header("upload-length"), -1) !== entry.size) {
      continue;
    }
    if (field.uploads.some((upload2) => upload2.url === entry.url)) {
      continue;
    }
    still.push({ ...entry, expires: expiry(answer) });
    const { url, expires, ...fingerprint } = entry;
    const upload = added(field, fingerprint, null, "interrupted");
    upload.url = url;
    upload.offset = offset;
    upload.expires = expires;
    show(upload, true);
  }
  keep(field, still);
}
function offer(field) {
  if (field.asking === null && field.uploads.some((upload) => upload.state === "interrupted" && upload.file === null)) {
    ask(
      field,
      "recalled",
      [text(field, "continue-uploads"), () => field.native.click()],
      [
        text(field, "discard-uploads"),
        () => {
          for (const upload of field.uploads.filter((each) => each.state === "interrupted")) {
            cancel(upload);
            take(upload);
          }
          answered(field);
        }
      ]
    );
  }
}
function online(page) {
  for (const field of page.fields.values()) {
    const waiting = field.uploads.filter((upload) => upload.state === "offline");
    if (waiting.length === 0 || field.asking?.reason === "recalled") {
      continue;
    }
    if (!field.askToResume) {
      waiting.forEach(play);
      continue;
    }
    ask(
      field,
      "reconnected",
      [
        text(field, "resume-uploads"),
        () => {
          answered(field);
          for (const upload of field.uploads.filter((each) => each.state === "offline")) {
            play(upload);
          }
        }
      ],
      [
        text(field, "cancel-uploads"),
        () => {
          answered(field);
          for (const upload of field.uploads.filter((each) => each.state === "offline")) {
            cancel(upload);
          }
        }
      ]
    );
  }
}
function offline(page) {
  for (const field of page.fields.values()) {
    const held = field.uploads.filter((upload) => ["starting", "uploading", "retrying"].includes(upload.state));
    for (const upload of held) {
      halt(upload);
      upload.state = "offline";
      show(upload, true);
    }
    if (held.length > 0) {
      announce(field, text(field, "offline"));
    }
  }
}
function rendered(field) {
  for (const item of field.list.querySelectorAll(":scope > li[data-upload-id]")) {
    if (field.uploads.some((upload2) => upload2.item === item)) {
      continue;
    }
    const name = item.querySelector(".antilia-resumable-upload-name")?.textContent ?? "";
    const bytes = whole(item.getAttribute("data-size"), 0);
    const offered = item.dataset.state === "interrupted";
    const url = uploadUrl(field, `${field.endpoint.replace(/\/$/, "")}/${item.dataset.uploadId ?? ""}`);
    if (offered && (url === null || field.uploads.some((upload2) => upload2.url === url))) {
      item.remove();
      continue;
    }
    const upload = {
      field,
      item,
      file: null,
      fingerprint: {
        name,
        size: bytes,
        type: offered ? item.getAttribute("data-type") ?? "" : "",
        modified: offered ? whole(item.getAttribute("data-modified"), 0) : 0
      },
      url,
      offset: offered ? Math.min(bytes, whole(item.getAttribute("data-sent"), 0)) : bytes,
      going: 0,
      state: offered ? "interrupted" : "done",
      request: null,
      run: 0,
      tries: 0,
      restarted: false,
      tried: false,
      timer: 0,
      expires: 0,
      rate: 0,
      sample: null
    };
    listen(upload);
    field.uploads.push(upload);
    show(upload, true);
  }
}
function partsOf(element) {
  const find = (selector) => element.querySelector(selector);
  const widget = find(".antilia-resumable-upload");
  const native = find("input.antilia-file-picker-native");
  const picker = find(".antilia-file-picker");
  const zone = picker?.querySelector(".antilia-file-picker-zone") ?? null;
  const error = find(".antilia-file-picker-error");
  const question = find(".antilia-resumable-upload-question");
  const toolbar = find(".antilia-resumable-upload-toolbar");
  const pauseAll = find(".antilia-resumable-upload-pause-all");
  const resumeAll = find(".antilia-resumable-upload-resume-all");
  const clear = find(".antilia-resumable-upload-clear");
  const list = find(".antilia-resumable-upload-list");
  const announcer = find(".antilia-resumable-upload-announcer");
  const template = find(".antilia-resumable-upload > template");
  if (!widget || !native || !picker || !zone && !picker.classList.contains("antilia-file-picker-button") || !error || !question || !toolbar || !pauseAll || !resumeAll || !clear || !list || !announcer || !template) {
    return null;
  }
  const choose = find(".antilia-file-picker-choose");
  return {
    widget,
    native,
    choose,
    picker,
    zone,
    error,
    question,
    toolbar,
    pauseAll,
    resumeAll,
    clear,
    list,
    announcer,
    template
  };
}
function read(field) {
  const { element } = field;
  field.texts.clear();
  field.errors.clear();
  for (const each of field.template.content.querySelectorAll("li[data-text], li[data-error]")) {
    const name = each.getAttribute("data-text");
    if (name !== null) {
      field.texts.set(name, each.textContent ?? "");
    } else {
      field.errors.set(each.getAttribute("data-error") ?? "", each.textContent ?? "");
    }
  }
  const most = whole(element.getAttribute("data-max-files"), 1);
  field.maxFiles = most === 0 ? Number.MAX_SAFE_INTEGER : most;
  field.maxSize = whole(element.getAttribute("data-max-size"), Number.MAX_SAFE_INTEGER);
  const atOnce = whole(element.getAttribute("data-at-once"), 0);
  field.atOnce = atOnce > 0 ? atOnce : null;
  field.autoStart = element.getAttribute("data-auto-start") !== "false";
  field.keepOnPage = element.getAttribute("data-keep-on-page") === "true";
  field.askToResume = element.getAttribute("data-ask-to-resume") !== "false";
  field.remember = element.getAttribute("data-remember") !== "false";
  field.recall = element.getAttribute("data-recall") !== "false";
  field.chunkSize = Math.max(1, whole(element.getAttribute("data-chunk-size"), 1024 * 1024));
  field.locale = element.getAttribute("data-locale") ?? field.page.document.documentElement.lang;
  field.disabled = field.native.disabled;
}
function takeOver(page, element) {
  if (page.fields.has(element)) {
    return;
  }
  const parts = partsOf(element);
  const endpoint = element.getAttribute(FIELD);
  if (!parts || !endpoint) {
    return;
  }
  const place = element.getAttribute("data-place") ?? "";
  let storage;
  try {
    storage = `${STORAGE}${new URL(endpoint, page.document.baseURI).href}|${new URL(page.document.URL).pathname}|${place}`;
  } catch {
    return;
  }
  const field = {
    ...parts,
    page,
    element,
    endpoint,
    texts: /* @__PURE__ */ new Map(),
    errors: /* @__PURE__ */ new Map(),
    maxFiles: 1,
    maxSize: Number.MAX_SAFE_INTEGER,
    atOnce: null,
    autoStart: true,
    keepOnPage: false,
    askToResume: true,
    remember: true,
    recall: true,
    chunkSize: 1024 * 1024,
    storage,
    locale: "",
    disabled: false,
    uploads: [],
    asking: null,
    dragged: 0
  };
  page.fields.set(element, field);
  read(field);
  wire(field);
  rendered(field);
  update(field);
  void recall(field);
}
function wire(field) {
  const { native, picker, zone } = field;
  const signal = field.page.listening.signal;
  native.tabIndex = -1;
  native.setAttribute("aria-hidden", "true");
  native.addEventListener(
    "change",
    () => {
      const files = Array.from(native.files ?? []);
      native.value = "";
      takeFiles(field, files);
    },
    { signal }
  );
  field.choose?.addEventListener(
    "click",
    () => {
      if (!field.disabled) {
        native.click();
      }
    },
    { signal }
  );
  zone?.addEventListener(
    "click",
    (event) => {
      if (!field.disabled && !(event.target instanceof Element && event.target.closest("button"))) {
        native.click();
      }
    },
    { signal }
  );
  picker.addEventListener("dragenter", (event) => dragging(field, event, 1), { signal });
  picker.addEventListener("dragover", (event) => dragging(field, event, 0), { signal });
  picker.addEventListener("dragleave", (event) => dragging(field, event, -1), { signal });
  picker.addEventListener(
    "drop",
    (event) => {
      event.preventDefault();
      over(field, false);
      field.dragged = 0;
      takeFiles(field, Array.from(event.dataTransfer?.files ?? []));
    },
    { signal }
  );
  field.pauseAll.addEventListener(
    "click",
    () => {
      for (const upload of [...field.uploads]) {
        pause(upload);
      }
    },
    { signal }
  );
  field.resumeAll.addEventListener(
    "click",
    () => {
      for (const upload of field.uploads.filter(resumable)) {
        play(upload);
      }
    },
    { signal }
  );
  field.clear.addEventListener(
    "click",
    () => {
      for (const upload of field.uploads.filter((each) => ["done", "failed", "canceled"].includes(each.state))) {
        cancel(upload);
      }
    },
    { signal }
  );
}
function dragging(field, event, step) {
  if (field.disabled || !event.dataTransfer?.types.includes("Files")) {
    return;
  }
  event.preventDefault();
  event.dataTransfer.dropEffect = "copy";
  field.dragged = Math.max(0, field.dragged + step);
  over(field, field.dragged > 0);
}
function over(field, on) {
  field.picker.classList.toggle(PICKER_OVER, on);
  if (field.zone) {
    classes(field.zone, field.element.getAttribute("data-zone-over") ?? "", on);
  }
}
function start(page, root) {
  if (root instanceof HTMLElement && root.hasAttribute(FIELD)) {
    takeOver(page, root);
  }
  for (const element of root.querySelectorAll(`[${FIELD}]`)) {
    takeOver(page, element);
  }
  settle(page);
}
function settle(page) {
  for (const [element, field] of page.fields) {
    if (!element.isConnected) {
      for (const upload of field.uploads) {
        halt(upload);
      }
      page.fields.delete(element);
      continue;
    }
    if (field.widget.isConnected) {
      continue;
    }
    const parts = partsOf(element);
    if (!parts) {
      continue;
    }
    Object.assign(field, parts);
    read(field);
    wire(field);
    field.dragged = 0;
    field.uploads = field.uploads.filter((upload) => upload.state !== "done");
    for (const upload of field.uploads) {
      field.list.append(upload.item);
      show(upload, true);
    }
    rendered(field);
    update(field);
    const asked = field.asking;
    if (asked) {
      ask(field, asked.reason, asked.yes, asked.no);
    } else {
      offer(field);
    }
  }
  next(page);
}
function live(upload) {
  return ["queued", "starting", "uploading", "retrying"].includes(upload.state);
}
function fieldOf(page, args) {
  const id = typeof args === "object" && args !== null ? args.id : void 0;
  if (typeof id !== "string" || id === "") {
    return null;
  }
  return [...page.fields.values()].find((field) => field.element.id === id) ?? null;
}
function register(page) {
  const on = (name, act) => page.adapter.register(name, (args) => {
    const field = fieldOf(page, args);
    if (field && !field.disabled) {
      act(field);
    }
  });
  const resume = (field) => field.uploads.filter(resumable).forEach(play);
  return [
    on(UPLOAD_CALLS.start, resume),
    on(UPLOAD_CALLS.resume, resume),
    on(UPLOAD_CALLS.pause, (field) => [...field.uploads].forEach(pause)),
    on(
      UPLOAD_CALLS.cancel,
      (field) => field.uploads.filter((upload) => !["done", "failed", "canceled"].includes(upload.state)).forEach(cancel)
    )
  ];
}
function startUploader(adapter, document = window.document) {
  const running = started.get(document);
  if (running) {
    return running;
  }
  const view = windowOf(document);
  const page = { adapter, document, view, fields: /* @__PURE__ */ new Map(), listening: new AbortController() };
  const { signal } = page.listening;
  view.addEventListener("online", () => online(page), { signal });
  view.addEventListener("offline", () => offline(page), { signal });
  view.addEventListener(
    "beforeunload",
    (event) => {
      if ([...page.fields.values()].some((field) => field.keepOnPage && field.uploads.some(live))) {
        event.preventDefault();
      }
    },
    { signal }
  );
  const unsubscribe = [
    ...register(page),
    adapter.onNodeAdded((element) => start(page, element)),
    adapter.onCall((_call, phase) => {
      if (phase === "done") {
        settle(page);
      }
    })
  ];
  start(page, document);
  const stop = () => {
    if (started.get(document) === stop) {
      started.delete(document);
      page.listening.abort();
      unsubscribe.forEach((each) => each());
      for (const field of page.fields.values()) {
        for (const upload of field.uploads) {
          halt(upload);
        }
      }
      page.fields.clear();
    }
  };
  started.set(document, stop);
  return stop;
}
export {
  AT_ONCE,
  FIELD,
  MOST_REMEMBERED,
  MOST_TRIES,
  STORAGE,
  UPLOAD_CALLS,
  startUploader
};
