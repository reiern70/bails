/*
 * The file pickers, the bars of the uploads and the fields that upload to their resource of antilia-widgets (#407),
 * Bails' own module. The server draws each picker in Advanced Widgets' look after its file input, which stays in the
 * page and holds the files: the module opens the browser's dialog, puts dropped files into the input, keeps the files
 * chosen before in an input of several, lists them, checks them against the field's limits and tells the server of
 * them. A bar follows the uploads of its form, or of a field. A field that uploads to its resource posts
 * its files there, and tells the server how the upload ended; while it runs, a guard asks before the page is left and
 * stops the page's other Ajax requests.
 */

const PICKER = '[data-antilia-file-picker]';
const NATIVE = 'input.antilia-file-picker-native';
const BAR = '[data-antilia-upload-progress]';
const TO = 'data-antilia-upload-to';
const AT_ONCE = 'data-antilia-upload-at-once';
const BYPASS = '[data-antilia-upload-bypass]';
const BLOCKED = 'data-antilia-upload-blocked';
const BLOCKED_MILLIS = 1200;
const NOTE_MILLIS = 2500;
const UPLOAD_FIELD = 'bails-upload';
const UPLOAD_PATH = '/_bails/upload';
const POLL_MILLIS = 500;
const POLL_TIMEOUT_MILLIS = 10000;

const START = 'antilia-upload:start';
const PROGRESS = 'antilia-upload:progress';
const END = 'antilia-upload:end';
const REFUSED = 'antilia-upload:refused';
const BLOCKED_EVENT = 'antilia-upload:blocked';

const REASONS = ['none', 'too-large', 'too-many', 'too-much', 'wrong-type'];

type Outcome = 'done' | 'canceled' | 'failed';

interface Detail {
	source: string;
	total?: number;
	loaded?: number;
	outcome?: Outcome;
	status?: number;
	message?: string;
}

interface Problem {
	kind: string;
	message: string;
}

interface Picker {
	chosen: File[];
	rejected: string[];
	dragging: number;
	busy: boolean;
}

interface Upload {
	xhr: XMLHttpRequest;
	guard: Guard;
}

interface Guard {
	leaving: boolean;
	requests: boolean;
	field: Element;
}

const pickers = new WeakMap<HTMLElement, Picker>();
const uploads = new Map<string, Upload>();
const guards = new Set<Guard>();
const formUploads = new WeakSet<object>();
/** The forms the browser is posting whole, with files. */
/** The forms the browser posts whole, by their ids, each with what stops asking how far its upload got. */
const posted = new Map<string, () => void>();

/** The text `name` of the template of `host`, `{0}`, `{1}` replaced by `values`. */
function text(host: Element, name: string, ...values: unknown[]): string {
	const template = host.querySelector<HTMLTemplateElement>(':scope > template');
	const item = template?.content.querySelector(`li[data-text="${name}"]`);
	return (item?.textContent ?? '').replace(/\{(\d+)\}/g, (match, index: string) =>
		Number(index) < values.length ? String(values[Number(index)]) : match);
}

function locale(host: Element): string | undefined {
	return host.getAttribute('data-locale') || document.documentElement.lang || undefined;
}

function number(host: Element, name: string): number | undefined {
	const value = Number(host.getAttribute(name) ?? NaN);
	return Number.isFinite(value) && value >= 0 ? value : undefined;
}

function toggleClasses(element: Element, classes: string | null, on: boolean): void {
	for (const name of (classes ?? '').split(/\s+/).filter(Boolean)) {
		element.classList.toggle(name, on);
	}
}

const UNITS = ['byte', 'kilobyte', 'megabyte', 'gigabyte', 'terabyte'] as const;

function formatBytes(bytes: number, where?: string): string {
	let value = Math.max(0, bytes);
	let unit = 0;
	while (value >= 1024 && unit < UNITS.length - 1) {
		value /= 1024;
		unit++;
	}
	return new Intl.NumberFormat(where, { style: 'unit', unit: UNITS[unit], unitDisplay: 'short',
		maximumFractionDigits: unit === 0 ? 0 : 1 }).format(value);
}

function formatDuration(seconds: number, where?: string): string {
	const whole = Math.max(0, Math.ceil(seconds));
	const unit = (value: number, name: 'second' | 'minute' | 'hour') =>
		new Intl.NumberFormat(where, { style: 'unit', unit: name, unitDisplay: 'short' }).format(value);
	if (whole < 60) {
		return unit(whole, 'second');
	}
	if (whole < 3600) {
		const rest = whole % 60;
		return rest ? `${unit(Math.floor(whole / 60), 'minute')}, ${unit(rest, 'second')}` : unit(whole / 60, 'minute');
	}
	const minutes = Math.floor((whole % 3600) / 60);
	return minutes ? `${unit(Math.floor(whole / 3600), 'hour')}, ${unit(minutes, 'minute')}`
		: unit(Math.floor(whole / 3600), 'hour');
}

function accepts(accept: string | null, file: File): boolean {
	const patterns = (accept ?? '').split(',').map((pattern) => pattern.trim().toLowerCase()).filter(Boolean);
	if (!patterns.length) {
		return true;
	}
	const name = file.name.toLowerCase();
	const type = (file.type || '').toLowerCase();
	return patterns.some((pattern) => pattern.startsWith('.') ? name.endsWith(pattern)
		: pattern.endsWith('/*') ? type.startsWith(pattern.slice(0, -1)) : type === pattern);
}

function sameFile(a: File, b: File): boolean {
	return a === b || (a.name === b.name && a.size === b.size && a.lastModified === b.lastModified);
}

function merge(files: readonly File[], added: readonly File[]): File[] {
	const merged = [...files];
	for (const file of added) {
		if (!merged.some((other) => sameFile(other, file))) {
			merged.push(file);
		}
	}
	return merged;
}

function setFiles(input: HTMLInputElement, files: readonly File[]): boolean {
	if (typeof DataTransfer !== 'function') {
		return false;
	}
	const transfer = new DataTransfer();
	files.forEach((file) => transfer.items.add(file));
	try {
		input.files = transfer.files;
	} catch {
		return false;
	}
	input.dispatchEvent(new Event('input', { bubbles: true }));
	input.dispatchEvent(new Event('change', { bubbles: true }));
	return true;
}

function nativeOf(host: Element): HTMLInputElement | null {
	return host.querySelector<HTMLInputElement>(`:scope > ${NATIVE}`);
}

function filesOf(host: Element): File[] {
	return Array.from(nativeOf(host)?.files ?? []);
}

function stateOf(host: HTMLElement): Picker {
	let state = pickers.get(host);
	if (!state) {
		state = { chosen: filesOf(host), rejected: [], dragging: 0, busy: false };
		pickers.set(host, state);
	}
	return state;
}

/** The limits the files of a picker break, which keep them from being sent. */
function problems(host: Element): Problem[] {
	const files = filesOf(host);
	const where = locale(host);
	const found: Problem[] = [];
	const fileMax = number(host, 'data-file-max-size');
	const large = fileMax === undefined ? [] : files.filter((file) => file.size > fileMax);
	if (large.length) {
		found.push({ kind: 'too-large', message: text(host, 'too-large', large.map((file) => file.name).join(', '),
			formatBytes(fileMax!, where)) });
	}
	const countMax = number(host, 'data-file-count-max');
	if (countMax !== undefined && files.length > countMax) {
		found.push({ kind: 'too-many', message: text(host, 'too-many', files.length, countMax) });
	}
	const size = files.reduce((sum, file) => sum + file.size, 0);
	const max = number(host, 'data-max-size');
	if (max !== undefined && size > max) {
		found.push({ kind: 'too-much', message: text(host, 'too-much', formatBytes(size, where), formatBytes(max, where)) });
	}
	return found;
}

function render(host: HTMLElement): void {
	const input = nativeOf(host);
	const picker = host.querySelector<HTMLElement>(':scope > .antilia-file-picker');
	if (!input || !picker) {
		return;
	}
	const state = stateOf(host);
	input.tabIndex = -1;
	input.setAttribute('aria-hidden', 'true');
	const files = filesOf(host);
	const disabled = input.disabled || state.busy;
	const where = locale(host);
	const choose = picker.querySelector<HTMLButtonElement>('.antilia-file-picker-choose');
	const clear = picker.querySelector<HTMLButtonElement>('.antilia-file-picker-clear');
	const summary = picker.querySelector('.antilia-file-picker-summary');
	const list = picker.querySelector<HTMLElement>('.antilia-file-picker-files');
	const error = picker.querySelector<HTMLElement>('.antilia-file-picker-error');
	const zone = picker.querySelector('.antilia-file-picker-zone');
	if (choose) {
		choose.disabled = disabled;
	}
	if (clear) {
		clear.disabled = disabled;
		clear.hidden = !files.length;
	}
	picker.classList.toggle('antilia-file-picker-disabled', disabled);
	picker.toggleAttribute('aria-busy', state.busy);
	zone?.setAttribute('aria-disabled', String(disabled));
	if (summary) {
		let said = !files.length ? summary.getAttribute('data-none') ?? summary.textContent ?? ''
			: files.length === 1 ? `${files[0].name} (${formatBytes(files[0].size, where)})`
				: text(host, 'chosen', files.length, formatBytes(files.reduce((sum, file) => sum + file.size, 0), where));
		if (!summary.hasAttribute('data-none')) {
			summary.setAttribute('data-none', summary.textContent ?? '');
		}
		if (state.rejected.length) {
			said += ' · ' + text(host, 'rejected', state.rejected.join(', '));
		}
		summary.textContent = said;
	}
	const fileMax = number(host, 'data-file-max-size');
	const prototype = Array.from(host.querySelector<HTMLTemplateElement>(':scope > template')?.content.children ?? [])
		.find((child) => child.matches('li'));
	if (list && prototype) {
		list.replaceChildren(...(files.length > 1 ? files : []).map((file, index) => {
			const item = prototype.cloneNode(true) as HTMLElement;
			toggleClasses(item, host.getAttribute('data-file-invalid'), fileMax !== undefined && file.size > fileMax);
			const name = item.querySelector('.antilia-file-picker-name');
			const size = item.querySelector('.antilia-file-picker-size');
			const remove = item.querySelector<HTMLButtonElement>('.antilia-file-picker-remove');
			if (name) {
				name.textContent = file.name;
			}
			if (size) {
				size.textContent = formatBytes(file.size, where);
			}
			if (remove) {
				const label = text(host, 'remove', file.name);
				remove.setAttribute('aria-label', label);
				remove.title = label;
				remove.disabled = disabled;
				remove.dataset.index = String(index);
			}
			return item;
		}));
		list.hidden = files.length < 2;
	}
	const found = problems(host);
	if (error) {
		error.textContent = found.map((problem) => problem.message).join(' · ');
		error.hidden = !found.length;
	}
	picker.classList.toggle('antilia-file-picker-invalid', found.length > 0);
	if (zone) {
		toggleClasses(zone, host.getAttribute('data-zone-invalid'), found.length > 0);
	}
}

function open(host: HTMLElement): void {
	const input = nativeOf(host);
	if (input && !input.disabled && !stateOf(host).busy) {
		input.click();
	}
}

function clearFiles(host: HTMLElement): void {
	const input = nativeOf(host);
	if (!input || (!input.files?.length && !input.value)) {
		return;
	}
	input.value = '';
	input.dispatchEvent(new Event('input', { bubbles: true }));
	input.dispatchEvent(new Event('change', { bubbles: true }));
}

function removeFile(host: HTMLElement, index: number): void {
	const files = filesOf(host);
	if (index < 0 || index >= files.length) {
		return;
	}
	files.splice(index, 1);
	if (files.length) {
		setFiles(nativeOf(host)!, files);
	} else {
		clearFiles(host);
	}
	const buttons = Array.from(host.querySelectorAll<HTMLButtonElement>('.antilia-file-picker-remove'));
	const list = host.querySelector<HTMLElement>('.antilia-file-picker-files');
	(list?.hidden || !buttons.length ? host.querySelector<HTMLButtonElement>('.antilia-file-picker-choose')
		: buttons[Math.min(index, buttons.length - 1)])?.focus();
}

function drop(host: HTMLElement, dropped: readonly File[]): void {
	const input = nativeOf(host);
	const state = stateOf(host);
	if (!input || input.disabled || state.busy) {
		return;
	}
	const accept = input.getAttribute('accept');
	const accepted = dropped.filter((file) => accepts(accept, file));
	const taken = input.multiple ? accepted : accepted.slice(0, 1);
	state.rejected = dropped.filter((file) => !taken.includes(file)).map((file) => file.name);
	if (taken.length) {
		setFiles(input, input.multiple ? merge(filesOf(host), taken) : taken);
		state.rejected = dropped.filter((file) => !taken.includes(file)).map((file) => file.name);
	}
	render(host);
}

function hostOf(target: EventTarget | null): HTMLElement | null {
	return target instanceof Element ? target.closest<HTMLElement>(PICKER) : null;
}

function bails(): Window['Bails'] {
	return window.Bails;
}

/** The files chosen, told to the server, and an upload started at once when the field asks for it. */
function changed(host: HTMLElement): void {
	const state = stateOf(host);
	state.chosen = filesOf(host);
	render(host);
	const client = bails();
	if (client && host.hasAttribute('data-bails-on-chosen')) {
		const files = filesOf(host).slice(0, 1000).map((file) => ({ name: file.name.slice(0, 255), size: file.size,
			type: file.type.slice(0, 127) }));
		client.fire(host, 'chosen', { files: JSON.stringify(files) });
	}
	if (host.hasAttribute(AT_ONCE) && filesOf(host).length) {
		start({ id: host.id, leaving: true, requests: false });
	}
}

function fire(source: string, type: string, detail: Omit<Detail, 'source'>): void {
	(document.getElementById(source) ?? document).dispatchEvent(new CustomEvent(type, { bubbles: true,
		detail: { ...detail, source } }));
}

function meta(name: string): string | null {
	return document.querySelector(`meta[name="${name}"]`)?.getAttribute('content') || null;
}

function sameOrigin(url: string): string | null {
	try {
		const resolved = new URL(url, document.baseURI);
		return resolved.origin === window.location.origin ? resolved.href : null;
	} catch {
		return null;
	}
}

function hook(field: Element, name: string, detail: object, cancelable = false): boolean {
	return field.dispatchEvent(new CustomEvent('antilia-upload:' + name, { bubbles: true, cancelable, detail }));
}

function onBeforeUnload(event: BeforeUnloadEvent): void {
	if (Array.from(guards).some((guard) => guard.leaving)) {
		event.preventDefault();
		event.returnValue = '';
	}
}

function guard(next: Guard): void {
	if (!guards.size) {
		window.addEventListener('beforeunload', onBeforeUnload);
	}
	guards.add(next);
}

function unguard(done: Guard): void {
	if (guards.delete(done) && !guards.size) {
		window.removeEventListener('beforeunload', onBeforeUnload);
	}
}

/** Starts the upload of a field to its resource, unless one runs, or its files break its limits or are none. */
function start(args: { id?: unknown; leaving?: unknown; requests?: unknown }): void {
	const field = typeof args?.id === 'string' ? document.getElementById(args.id) : null;
	const url = field?.getAttribute(TO);
	const input = field && nativeOf(field);
	const client = bails();
	if (!field || !input || !url || !client || uploads.has(field.id) || input.disabled) {
		return;
	}
	const files = filesOf(field);
	const found = problems(field);
	if (!files.length || found.length) {
		const reason = files.length ? found[0].kind : 'none';
		const message = files.length ? found.map((problem) => problem.message).join(' · ')
			: field.querySelector('.antilia-file-picker-summary')?.getAttribute('data-none') ?? '';
		fire(field.id, REFUSED, { message });
		hook(field, 'error', { reason, message });
		client.fire(field, 'uploaded', { outcome: 'refused', reason });
		return;
	}
	const target = sameOrigin(url);
	if (!target || !hook(field, 'before-send', { files }, true)) {
		return;
	}
	const state = meta('bails-state');
	const address = new URL(target);
	if (state) {
		address.searchParams.set('s', state);
	}
	const body = new FormData();
	files.forEach((file) => body.append('files', file, file.name));
	const xhr = new XMLHttpRequest();
	const upload: Upload = { xhr, guard: { leaving: args.leaving !== false, requests: args.requests === true, field } };
	uploads.set(field.id, upload);
	guard(upload.guard);
	const total = files.reduce((sum, file) => sum + file.size, 0);
	const end = (outcome: Outcome, fields: Record<string, unknown>, status?: number) => {
		uploads.delete(field.id);
		unguard(upload.guard);
		fire(field.id, END, { outcome, status });
		if (field.isConnected) {
			client.fire(field, 'uploaded', { outcome, ...fields });
		}
	};
	xhr.upload.addEventListener('progress', (event) => {
		if (event.lengthComputable) {
			fire(field.id, PROGRESS, { loaded: event.loaded, total: event.total });
		}
	});
	xhr.addEventListener('load', () => {
		let answer: { receipt?: unknown; reason?: unknown } = {};
		try {
			answer = JSON.parse(xhr.responseText);
		} catch {
			answer = {};
		}
		if (xhr.status >= 200 && xhr.status < 300 && typeof answer.receipt === 'string') {
			hook(field, 'success', { files: files.length, status: xhr.status });
			clearFiles(field);
			end('done', { receipt: answer.receipt });
			return;
		}
		const reason = typeof answer.reason === 'string' && REASONS.includes(answer.reason) ? answer.reason : undefined;
		hook(field, 'error', { status: xhr.status, reason });
		end('failed', reason ? { status: xhr.status, reason } : { status: xhr.status }, xhr.status);
	});
	const lost = () => {
		hook(field, 'error', { status: 0 });
		end('failed', { status: 0 }, 0);
	};
	xhr.addEventListener('error', lost);
	xhr.addEventListener('timeout', lost);
	xhr.addEventListener('abort', () => {
		hook(field, 'cancel', {});
		end('canceled', {});
	});
	xhr.open('POST', address.href);
	const token = meta('bails-token');
	if (token) {
		xhr.setRequestHeader('Bails-Token', token);
	}
	fire(field.id, START, { total });
	xhr.send(body);
}

function cancel(args: { id?: unknown }): void {
	if (typeof args?.id === 'string') {
		uploads.get(args.id)?.xhr.abort();
	}
}

/** Whether the guards stop a call of the page's client, which they mark and tell of. */
function blocks(element: Element | undefined): boolean {
	const blocking = Array.from(guards).filter((guard) => guard.requests);
	if (!blocking.length || !element || element.closest(BYPASS) || blocking.some((guard) => guard.field === element)) {
		return false;
	}
	if (element.isConnected) {
		element.setAttribute(BLOCKED, '');
		window.setTimeout(() => element.removeAttribute(BLOCKED), BLOCKED_MILLIS);
	}
	document.dispatchEvent(new CustomEvent(BLOCKED_EVENT));
	return true;
}

/** A bar: what it follows, and how far the upload it shows got. */
interface Bar {
	running: boolean;
	started: number;
	loaded: number;
	total: number;
	expected: number;
	note: string | null;
	noteTimer?: number;
}

const bars = new WeakMap<HTMLElement, Bar>();

function sourceOf(bar: HTMLElement): string | null {
	return bar.getAttribute('data-antilia-upload-progress') || bar.closest('form')?.id || null;
}

function barOf(element: HTMLElement): Bar {
	let bar = bars.get(element);
	if (!bar) {
		bar = { running: false, started: 0, loaded: 0, total: 0, expected: 0, note: null };
		bars.set(element, bar);
	}
	return bar;
}

function setBar(element: HTMLElement, percent: number | null): void {
	const value = element.querySelector<HTMLProgressElement>('progress');
	const label = element.querySelector<HTMLElement>('.antilia-progress-bar-label');
	if (!value || !label) {
		return;
	}
	if (percent === null) {
		value.removeAttribute('value');
		value.textContent = '';
		label.hidden = true;
	} else {
		value.value = percent;
		value.setAttribute('value', String(percent));
		value.textContent = percent + '%';
		label.textContent = percent + '%';
		label.hidden = false;
	}
}

function setStatus(element: HTMLElement, said: string, outcome: Outcome | null): void {
	const status = element.querySelector('.antilia-upload-status');
	if (status) {
		status.textContent = said;
		toggleClasses(status, element.getAttribute('data-status-done'), outcome === 'done');
		toggleClasses(status, element.getAttribute('data-status-failed'), outcome === 'failed' || outcome === 'canceled');
	}
	element.setAttribute('data-state', outcome ?? 'running');
}

function percent(bar: Bar): number {
	return bar.total > 0 ? Math.floor(bar.loaded * 100 / bar.total) : 0;
}

function draw(element: HTMLElement): void {
	const bar = barOf(element);
	const where = locale(element);
	if (!bar.total) {
		setBar(element, null);
		setStatus(element, bar.note ?? text(element, 'starting'), null);
		return;
	}
	setBar(element, percent(bar));
	if (bar.note) {
		setStatus(element, bar.note, null);
		return;
	}
	if (bar.loaded >= bar.total) {
		setStatus(element, text(element, 'processing', formatBytes(bar.total, where)), null);
		return;
	}
	const seconds = (Date.now() - bar.started) / 1000;
	const parts = [text(element, 'sent', formatBytes(bar.loaded, where), formatBytes(bar.total, where))];
	if (seconds > 0.2 && bar.loaded > 0) {
		const rate = bar.loaded / seconds;
		parts.push(text(element, 'rate', formatBytes(rate, where)),
			text(element, 'remaining', formatDuration((bar.total - bar.loaded) / rate, where)));
	}
	setStatus(element, parts.join(' · '), null);
}

function bindBars(source: string, act: (element: HTMLElement, bar: Bar) => void): void {
	for (const element of document.querySelectorAll<HTMLElement>(BAR)) {
		if (sourceOf(element) === source) {
			act(element, barOf(element));
		}
	}
}

function startBars(source: string, total: number): void {
	bindBars(source, (element, bar) => {
		Object.assign(bar, { running: true, started: Date.now(), loaded: 0, total: 0, expected: total, note: null });
		element.hidden = false;
		draw(element);
	});
}

function endBars(source: string, outcome: Outcome, status?: number, message?: string): void {
	bindBars(source, (element, bar) => {
		if (!bar.running && outcome !== 'failed') {
			return;
		}
		bar.running = false;
		bar.note = null;
		window.clearTimeout(bar.noteTimer);
		element.hidden = false;
		const where = locale(element);
		if (outcome === 'done') {
			bar.total ||= bar.loaded || bar.expected;
			bar.loaded = bar.total;
			setBar(element, 100);
			setStatus(element, text(element, 'done', formatBytes(bar.expected || bar.total, where)), 'done');
		} else if (outcome === 'canceled') {
			setBar(element, bar.total ? percent(bar) : 0);
			setStatus(element, text(element, 'canceled'), 'canceled');
		} else {
			setBar(element, bar.total ? percent(bar) : 0);
			setStatus(element, message || (status === undefined ? text(element, 'failed') : status === 0
				? text(element, 'lost') : text(element, 'server-error', status)), 'failed');
		}
	});
}

/** Shows in the bar of `id` that its upload failed, and why: the server's call `antilia.upload.fail`. */
function fail(sent: { id?: unknown; message?: unknown } | undefined): void {
	const element = typeof sent?.id === 'string' ? document.getElementById(sent.id) : null;
	if (!element?.matches(BAR)) {
		return;
	}
	const bar = barOf(element);
	bar.running = false;
	bar.note = null;
	window.clearTimeout(bar.noteTimer);
	element.hidden = false;
	setBar(element, bar.total ? percent(bar) : 0);
	setStatus(element, typeof sent?.message === 'string' && sent.message ? sent.message : text(element, 'failed'), 'failed');
}

function setBusy(source: string, busy: boolean): void {
	const element = document.getElementById(source);
	if (!element) {
		return;
	}
	const hosts = element.matches(PICKER) ? [element] : Array.from(element.querySelectorAll<HTMLElement>(PICKER));
	for (const host of hosts) {
		stateOf(host).busy = busy;
		render(host);
	}
}

document.addEventListener(START, (event) => {
	const detail = (event as CustomEvent<Detail>).detail;
	setBusy(detail.source, true);
	startBars(detail.source, detail.total ?? 0);
});
document.addEventListener(PROGRESS, (event) => {
	const detail = (event as CustomEvent<Detail>).detail;
	bindBars(detail.source, (element, bar) => {
		if (bar.running) {
			bar.loaded = Math.max(0, Math.min(detail.loaded ?? 0, detail.total ?? 0));
			bar.total = Math.max(0, detail.total ?? 0);
			draw(element);
		}
	});
});
document.addEventListener(END, (event) => {
	const detail = (event as CustomEvent<Detail>).detail;
	setBusy(detail.source, false);
	endBars(detail.source, detail.outcome ?? 'done', detail.status, detail.message);
});
document.addEventListener(REFUSED, (event) => {
	const detail = (event as CustomEvent<Detail>).detail;
	bindBars(detail.source, (_element, bar) => {
		if (!bar.running) {
			Object.assign(bar, { loaded: 0, total: 0, running: true });
		}
	});
	endBars(detail.source, 'failed', undefined, detail.message);
});
document.addEventListener(BLOCKED_EVENT, () => {
	for (const element of document.querySelectorAll<HTMLElement>(BAR)) {
		const bar = barOf(element);
		if (bar.running) {
			bar.note = text(element, 'blocked');
			draw(element);
			window.clearTimeout(bar.noteTimer);
			bar.noteTimer = window.setTimeout(() => {
				bar.note = null;
				if (bar.running) {
					draw(element);
				}
			}, NOTE_MILLIS);
		}
	}
});

document.addEventListener('click', (event) => {
	const target = event.target instanceof Element ? event.target : null;
	const host = hostOf(target);
	if (!host || !target) {
		return;
	}
	const remove = target.closest<HTMLButtonElement>('.antilia-file-picker-remove');
	if (remove) {
		removeFile(host, Number(remove.dataset.index));
	} else if (target.closest('.antilia-file-picker-clear')) {
		clearFiles(host);
		host.querySelector<HTMLButtonElement>('.antilia-file-picker-choose')?.focus();
	} else if (target.closest('.antilia-file-picker-choose')
		|| (target.closest('.antilia-file-picker-zone') && !target.closest('button'))) {
		open(host);
	}
});

// Before the page's listeners hear of a choice in the dialog, which replaced the files of an input of several: those
// chosen before stay, those chosen are added, and the page hears of them all.
for (const type of ['input', 'change']) {
	document.addEventListener(type, (event) => {
		const input = event.target;
		const host = hostOf(input);
		if (!event.isTrusted || !host || !(input instanceof HTMLInputElement) || !input.multiple
			|| typeof DataTransfer !== 'function' || !stateOf(host).chosen.length) {
			return;
		}
		event.stopImmediatePropagation();
		if (type === 'change') {
			setFiles(input, merge(stateOf(host).chosen, filesOf(host)));
		}
	}, true);
}

document.addEventListener('change', (event) => {
	const host = hostOf(event.target);
	if (host && event.target instanceof HTMLInputElement && event.target.matches(NATIVE)) {
		stateOf(host).rejected = [];
		changed(host);
	}
});

function carriesFiles(event: DragEvent): boolean {
	return Array.from(event.dataTransfer?.types ?? []).includes('Files');
}

for (const [type, step] of [['dragenter', 1], ['dragover', 0], ['dragleave', -1]] as const) {
	document.addEventListener(type, (event) => {
		const host = hostOf(event.target);
		if (!host || !carriesFiles(event)) {
			return;
		}
		event.preventDefault();
		const state = stateOf(host);
		const disabled = !!nativeOf(host)?.disabled || state.busy;
		if (event.dataTransfer) {
			event.dataTransfer.dropEffect = disabled ? 'none' : 'copy';
		}
		state.dragging = Math.max(0, state.dragging + step);
		over(host, state.dragging > 0 && !disabled);
	});
}

function over(host: HTMLElement, on: boolean): void {
	host.querySelector('.antilia-file-picker')?.classList.toggle('antilia-file-picker-over', on);
	const zone = host.querySelector('.antilia-file-picker-zone');
	if (zone) {
		toggleClasses(zone, host.getAttribute('data-zone-over'), on);
	}
}

document.addEventListener('drop', (event) => {
	const host = hostOf(event.target);
	if (!host || !carriesFiles(event)) {
		return;
	}
	event.preventDefault();
	stateOf(host).dragging = 0;
	over(host, false);
	drop(host, Array.from(event.dataTransfer?.files ?? []));
});

/** The bytes of the files a form posts, `null` when it posts none. */
function postedBytes(form: HTMLFormElement): number | null {
	const files = Array.from(form.elements).flatMap((control) =>
		control instanceof HTMLInputElement && control.type === 'file' && control.name && !control.matches(':disabled')
			? Array.from(control.files ?? []) : []);
	return files.length ? files.reduce((sum, file) => sum + file.size, 0) : null;
}

/**
 * Names the upload of a form the browser posts whole, in a field before its files, and asks the server how much of it
 * came, for the form's bars, until what it returns is called. A server that does not read the upload, as another node,
 * leaves the bars without a percentage.
 */
function follow(form: HTMLFormElement): () => void {
	const source = form.id;
	const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, '0')).join('');
	const field = document.createElement('input');
	field.type = 'hidden';
	field.name = UPLOAD_FIELD;
	field.value = id;
	form.prepend(field);
	const url = `${document.querySelector<HTMLMetaElement>('meta[name="bails-base"]')?.content ?? ''}${UPLOAD_PATH}?u=${id}`;
	let timer: number | undefined;
	let stopped = false;
	const ask = async (): Promise<void> => {
		const abort = new AbortController();
		const timeout = window.setTimeout(() => abort.abort(), POLL_TIMEOUT_MILLIS);
		try {
			const response = await fetch(url, { cache: 'no-store', credentials: 'same-origin', signal: abort.signal });
			const status = response.ok ? await response.json() as { loaded?: unknown; total?: unknown } : {};
			if (!stopped && typeof status.loaded === 'number' && typeof status.total === 'number' && status.total > 0) {
				fire(source, PROGRESS, { loaded: status.loaded, total: status.total });
			}
		} catch {
			// The next answer may come.
		} finally {
			window.clearTimeout(timeout);
			next();
		}
	};
	const next = (): void => {
		if (!stopped) {
			timer = window.setTimeout(ask, POLL_MILLIS);
		}
	};
	next();
	return () => {
		stopped = true;
		window.clearTimeout(timer);
		field.remove();
	};
}

/** Whether a bar shows the uploads of `source`. */
function hasBar(source: string): boolean {
	return Array.from(document.querySelectorAll<HTMLElement>(BAR)).some((bar) => sourceOf(bar) === source);
}

// A form the browser posts whole: on the window, after the client and the page's listeners, unless one stopped it.
window.addEventListener('submit', (event) => {
	const form = event.target;
	if (event.defaultPrevented || !(form instanceof HTMLFormElement) || form.enctype !== 'multipart/form-data') {
		return;
	}
	const total = postedBytes(form);
	if (total === null) {
		return;
	}
	const found = Array.from(form.querySelectorAll<HTMLElement>(PICKER)).flatMap(problems);
	if (found.length) {
		event.preventDefault();
		fire(form.id, REFUSED, { message: found.map((problem) => problem.message).join(' · ') });
	} else {
		posted.get(form.id)?.();
		posted.set(form.id, hasBar(form.id) ? follow(form) : () => undefined);
		fire(form.id, START, { total });
	}
});

window.addEventListener('pageshow', (event) => {
	if (event.persisted) {
		for (const [source, stop] of posted) {
			stop();
			setBusy(source, false);
			bindBars(source, (element, bar) => {
				bar.running = false;
				element.hidden = true;
			});
		}
		posted.clear();
		document.querySelectorAll<HTMLElement>(PICKER).forEach(render);
	}
});

function attach(root: ParentNode): void {
	if (root instanceof HTMLElement && root.matches(PICKER)) {
		render(root);
	}
	root.querySelectorAll<HTMLElement>(PICKER).forEach(render);
}

/** The files of a form's call, sent by Ajax, told to its bars and its pickers. */
interface Attrs {
	f?: string;
	ep?: Array<{ name: string; value: unknown } | null>;
	element?: Element;
}

function client(): void {
	const page = bails();
	if (!page) {
		return;
	}
	page.register('antilia.upload.start', start as (...args: never[]) => unknown);
	page.register('antilia.upload.cancel', cancel as (...args: never[]) => unknown);
	page.register('antilia.upload.fail', fail as (...args: never[]) => unknown);
	page.onNodeAdded((element) => attach(element));
	const topics = page.Event;
	const topic = (key: string, fallback: string) => topics.Topic[key] ?? fallback;
	const sent = (attrs: Attrs) => (attrs.ep ?? []).reduce((sum, field) =>
		sum + (field?.value instanceof File ? field.value.size : 0), 0);
	topics.subscribe(topic('AJAX_CALL_PRECONDITION', '/ajax/call/precondition'), (_event, ...args: never[]) => {
		const attrs = args[0] as Attrs;
		if (blocks(attrs?.element)) {
			return false;
		}
		const form = attrs?.f ? document.getElementById(attrs.f) : null;
		if (form && (attrs.ep ?? []).some((field) => field?.value instanceof File)) {
			const found = Array.from(form.querySelectorAll<HTMLElement>(PICKER)).flatMap(problems);
			if (found.length) {
				fire(form.id, REFUSED, { message: found.map((problem) => problem.message).join(' · ') });
				return false;
			}
		}
		return undefined;
	});
	topics.subscribe(topic('AJAX_CALL_BEFORE_SEND', '/ajax/call/beforeSend'), (_event, ...args: never[]) => {
		const attrs = args[0] as Attrs;
		if (attrs?.f && (attrs.ep ?? []).some((field) => field?.value instanceof File)) {
			formUploads.add(attrs);
			fire(attrs.f, START, { total: sent(attrs) });
		}
	});
	topics.subscribe(topic('AJAX_CALL_PROGRESS', '/ajax/call/progress'), (_event, ...args: never[]) => {
		const [attrs, loaded, total] = args as unknown as [Attrs, number, number];
		if (attrs?.f && formUploads.has(attrs) && total > 0) {
			fire(attrs.f, PROGRESS, { loaded, total });
		}
	});
	topics.subscribe(topic('AJAX_CALL_SUCCESS', '/ajax/call/success'), (_event, ...args: never[]) => {
		const attrs = args[0] as Attrs;
		if (attrs?.f && formUploads.delete(attrs)) {
			fire(attrs.f, END, { outcome: 'done' });
		}
	});
	topics.subscribe(topic('AJAX_CALL_FAILURE', '/ajax/call/failure'), (_event, ...args: never[]) => {
		const [attrs, , status] = args as unknown as [Attrs, unknown, number];
		if (attrs?.f && formUploads.delete(attrs)) {
			fire(attrs.f, END, { outcome: 'failed', status: typeof status === 'number' ? status : 0 });
		}
	});
}

client();
attach(document);
