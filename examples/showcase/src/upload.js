// The log of the hooks of the field uploading to its resource: the browser's as its element hears them, the server's
// as the answers call showcase.upload.hook.

const FIELD = "upload-resource-files";
const LOG = "upload-hook-log";
const HOOKS = ["before-send", "success", "error", "cancel"];

const said = (name) => document.querySelector(`#upload-hook-texts [data-text="${name}"]`)?.textContent ?? "";

const hook = (side, where, name, text) => {
	const log = document.getElementById(LOG);
	if (!log || typeof where !== "string" || typeof name !== "string" || typeof text !== "string") {
		return;
	}
	const item = document.createElement("li");
	item.className = `upload-demo__hook upload-demo__hook--${side === "server" ? "server" : "browser"}`;
	const time = document.createElement("span");
	time.className = "upload-demo__hook-time";
	time.textContent = new Date().toLocaleTimeString(document.documentElement.lang || undefined);
	const place = document.createElement("span");
	place.className = "upload-demo__hook-side";
	place.textContent = where;
	const called = document.createElement("code");
	called.textContent = name;
	const what = document.createElement("span");
	what.textContent = text;
	item.append(time, place, called, what);
	log.append(item);
};

const why = (detail) => {
	if (typeof detail?.message === "string" && detail.message) {
		return detail.message;
	}
	if (typeof detail?.reason === "string") {
		return detail.reason;
	}
	return typeof detail?.status === "number" ? `HTTP ${detail.status}` : "";
};

for (const name of HOOKS) {
	document.addEventListener(`antilia-upload:${name}`, (event) => {
		if (!(event.target instanceof Element) || event.target.id !== FIELD) {
			return;
		}
		const text = name === "error" ? said(name).replace("{0}", () => why(event.detail)) : said(name);
		hook("browser", said("browser"), `antilia-upload:${name}`, text);
	});
}

window.Bails?.register("showcase.upload.hook", (where, name, text) => hook("server", where, name, text));
window.Bails?.register("showcase.upload.clear", () => document.getElementById(LOG)?.replaceChildren());
