/*
 * The development aids of the client (#184), which an application in development mode asks for with `client_log` and
 * `debug_bar`: a log of the Ajax calls in the browser's console, as Wicket's Ajax debug mode, and a bar with the sizes
 * of the page's state and of the session's data and the page's version, as Wicket's debug bar. A script of its own,
 * built apart from the client, which only such an application serves and writes after the client's script: it reads
 * which aids are on from the page's `<meta name="bails-debug">`, and listens to the client's topics (#152), as any
 * page's script can.
 *
 * Nothing it logs or shows holds a token whole: the state tokens, the request token, the link keys, the push tokens and
 * marks and the download tickets are cut to their first 4 characters, the values of password fields are hidden, and
 * the markup of the updates is told by its size alone. The bar shows sizes and the version, the application's own
 * figures (#1149), and the panel of the page's components (#1394).
 */

import type { Attributes, EventApi, Field } from './client.ts';
import { Inspector, renderOf, type Render } from './inspector.ts';
import type { TopicEvent } from './topics.ts';

/** The page's `<meta>` that says which aids are on, in its `content`: `log`, `bar`, or both. */
export const DEBUG_META = 'bails-debug';

/** The class of the debug bar, which Bails' style sheet `/_bails/debug-<hash>.css` gives its look. */
export const BAR_CLASS = 'bails-debug-bar';

/** How many characters of a token the log shows. */
export const SHOWN = 4;

/** What the log shows of a password field's value, whatever its length. */
export const HIDDEN = '•••';

/** The events of the client the aids listen to. */
export type Events = Pick<EventApi, 'Topic' | 'subscribe'>;

/** What the bar shows of the page: sizes in bytes, and its version. */
export interface Sizes {
	state: number;
	session: number;
	version: number;
}

/** A figure of the application's own (#1149): its name and its value, shown as text. */
export interface Figure {
	name: string;
	value: string;
}

/**
 * The parameters of a URL whose values are tokens: the page's state (`s`), a push token or a download's ticket (`t`),
 * a download's key (`k`), a push mark (`mark`) and the socket's cookie (`c`); and the link key of an event, after its
 * `~`.
 */
const TOKEN = /([?&](?:s|t|k|mark|c)=)([^&#\s"'<>]*)/g;
const LINK_KEY = /([?&]e=[^&#\s"'<>~%]*(?:~|%7[Ee]))([^&#\s"'<>]*)/g;

/** `token` cut to its first {@link SHOWN} characters: `7f3a…`. */
export function cut(token: string): string {
	return token.length > SHOWN ? `${token.slice(0, SHOWN)}…` : token;
}

/** `text`, a URL or what holds some, with the values of its tokens' parameters and its link keys cut. */
export function cutTokens(text: string): string {
	return text.replace(TOKEN, (_, name: string, value: string) => name + cut(value)).replace(LINK_KEY, (_, event: string, key: string) => event + cut(key));
}

/**
 * The fields of a call as the log shows them: the client's own, `bails-state`, `bails-token` and the like, cut; the
 * value of a password field of the call's form or element, hidden; a file, by its name and size.
 */
export function shownFields(attrs: Pick<Attributes, 'ep' | 'f' | 'element'>): Field[] {
	const document = attrs.element.ownerDocument;
	const form = attrs.f ? document.getElementById(attrs.f) : attrs.element.closest('form');
	return attrs.ep.map(({ name, value }) => {
		if (name.startsWith('bails-')) {
			return { name, value: cut(String(value)) };
		}
		if (isPassword(form, name) || isPassword(attrs.element, name)) {
			return { name, value: HIDDEN };
		}
		if (typeof Blob !== 'undefined' && value instanceof Blob) {
			const named = value as Blob & { name?: string };
			return { name, value: `${named.name ?? 'file'} (${formatBytes(value.size)})` };
		}
		return { name, value };
	});
}

/** Whether `around` is, or has, a password field named `name`. */
function isPassword(around: Element | null, name: string): boolean {
	if (!around) {
		return false;
	}
	for (const control of [around, ...around.querySelectorAll('input')] as HTMLInputElement[]) {
		if (control.localName === 'input' && control.type === 'password' && control.name === name) {
			return true;
		}
	}
	return false;
}

/**
 * An answer as the log shows it: its state token and push mark cut, its URLs' tokens cut, and each update's markup
 * told by its size, as it holds the page's links, with their state tokens and keys.
 */
export function shownAnswer(answer: unknown): unknown {
	if (!isObject(answer)) {
		return answer;
	}
	const shown: Record<string, unknown> = { ...answer };
	for (const key of ['state', 'mark']) {
		if (typeof shown[key] === 'string') {
			shown[key] = cut(shown[key]);
		}
	}
	for (const key of ['url', 'redirect']) {
		if (typeof shown[key] === 'string') {
			shown[key] = cutTokens(shown[key]);
		}
	}
	if (Array.isArray(shown.updates)) {
		shown.updates = shown.updates.map((update: unknown) =>
			isObject(update) && typeof update.html === 'string' ? { ...update, html: `(${update.html.length} characters)` } : update
		);
	}
	for (const key of ['prepend', 'append']) {
		const calls = shown[key];
		if (Array.isArray(calls)) {
			shown[key] = calls.map((call: unknown) =>
				isObject(call) && Array.isArray(call.args)
					? { ...call, args: call.args.map((arg: unknown) => (typeof arg === 'string' ? cutTokens(arg) : arg)) }
					: call
			);
		}
	}
	if (isObject(shown.download) && typeof shown.download.url === 'string') {
		shown.download = { ...shown.download, url: cutTokens(shown.download.url) };
	}
	return shown;
}

/** What an answer does, in a few words, for the log's line. */
export function summary(answer: unknown): string {
	if (!isObject(answer)) {
		return 'no answer of the protocol';
	}
	if (typeof answer.redirect === 'string') {
		return 'redirect';
	}
	if (answer.reload === true) {
		return 'reload';
	}
	const count = (key: string, one: string, many: string): string | null => {
		const items = answer[key];
		return Array.isArray(items) && items.length > 0 ? `${items.length} ${items.length === 1 ? one : many}` : null;
	};
	const parts = [
		count('updates', 'update', 'updates'),
		count('append', 'call', 'calls'),
		isObject(answer.download) ? 'a download' : null
	].filter((part) => part !== null);
	return parts.length > 0 ? parts.join(', ') : 'nothing to apply';
}

/**
 * The call's event and element, for the log's lines: the element's id, else the path of the component whose event the
 * URL sends, as for a component's element without an id (#140), else the page.
 */
function label(attrs: Pick<Attributes, 'e' | 'c' | 'u'>): string {
	if (attrs.c) {
		return `${attrs.e} #${attrs.c}`;
	}
	const path = componentOf(attrs.u);
	return `${attrs.e} ${path ? `of ${path}` : 'of the page'}`;
}

/**
 * The path of the component whose event `url` sends, from its parameter `e=<path>.<event>`, without a link's key after
 * `~`; null for none. The names are `EVENT_PARAM` and `LINK_KEY_SEPARATOR` of `protocol.ts`, which this script of its own
 * does not take in.
 */
function componentOf(url: string): string | null {
	const query = url.indexOf('?');
	if (query < 0) {
		return null;
	}
	for (const pair of url.slice(query + 1).split('&')) {
		if (pair.startsWith('e=')) {
			const event = decodeURIComponent(pair.slice(2)).split('~')[0] ?? '';
			const dot = event.lastIndexOf('.');
			return dot > 0 ? event.slice(0, dot) : null;
		}
	}
	return null;
}

/** Logs the Ajax calls the client makes into `console`, each as it goes, then its answer or its failure. */
export function startLog(events: Events, console: Console): void {
	const { Topic } = events;
	events.subscribe(Topic.AJAX_CALL_QUEUED, (_: TopicEvent, attrs: Attributes, channel: string) => {
		console.log(`Bails ▸ ${label(attrs)} waits${channel === '' ? '' : ` in the channel ${channel}`}`);
	});
	events.subscribe(Topic.AJAX_CALL_DROPPED, (_: TopicEvent, attrs: Attributes, reason: string) => {
		console.log(`Bails ▸ ${label(attrs)} is dropped: ${reason}`);
	});
	events.subscribe(Topic.AJAX_CALL_BEFORE_SEND, (_: TopicEvent, attrs: Attributes) => {
		console.groupCollapsed(`Bails ▸ ${label(attrs)} → ${cutTokens(attrs.u)}${attrs.socket ? ' (socket)' : ''}`);
		console.log('fields', shownFields(attrs));
		console.groupEnd();
	});
	events.subscribe(Topic.AJAX_CALL_SUCCESS, (_: TopicEvent, attrs: Attributes, answer: unknown, status: number) => {
		console.groupCollapsed(`Bails ◂ ${status} ${label(attrs)}: ${summary(answer)}`);
		console.log('answer', shownAnswer(answer));
		console.groupEnd();
	});
	events.subscribe(Topic.AJAX_CALL_FAILURE, (_: TopicEvent, attrs: Attributes, error: unknown, status: number) => {
		console.warn(`Bails ◂ ${status || 'no answer'} ${label(attrs)} failed: ${cutTokens(String(error))}`);
	});
	console.info('Bails: the Ajax calls are logged here (client_log, in development mode only)');
}

/** `bytes` as people read them: `512 B`, `1.5 KiB`, `2.0 MiB`. */
export function formatBytes(bytes: number): string {
	if (bytes < 1024) {
		return `${bytes} B`;
	}
	if (bytes < 1024 * 1024) {
		return `${(bytes / 1024).toFixed(1)} KiB`;
	}
	return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
}

/** The sizes of `value`, an answer's `debug` or what the page's `<meta>` holds; `null` when it holds none. */
export function sizesOf(value: unknown): Sizes | null {
	if (!isObject(value)) {
		return null;
	}
	const read = (key: string): number | null => {
		const number = typeof value[key] === 'string' ? Number(value[key]) : value[key];
		return typeof number === 'number' && Number.isSafeInteger(number) && number >= 0 ? number : null;
	};
	const [state, session, version] = [read('state'), read('session'), read('version')];
	return state === null || session === null || version === null ? null : { state, session, version };
}

/** The figures of `value`, an answer's `figures` or the JSON the page's `<meta>` holds; none when it holds none. */
export function figuresOf(value: unknown): Figure[] {
	let figures = value;
	if (typeof value === 'string') {
		try {
			figures = JSON.parse(value);
		} catch {
			return [];
		}
	}
	return Array.isArray(figures)
		? figures.filter((figure): figure is Figure => isObject(figure) && typeof figure.name === 'string' && typeof figure.value === 'string')
		: [];
}

/** The debug bar: an element of its own at the end of the page's body, which shows the sizes it is given. */
export class Bar {
	readonly element: HTMLElement;
	readonly #sizes: HTMLElement;
	readonly #inspector: Inspector | null;

	constructor(document: Document, render: Render | null = null) {
		this.#inspector = render && new Inspector(document, render);
		this.element = document.createElement('div');
		this.element.className = BAR_CLASS;
		this.element.setAttribute('aria-label', 'Bails debug bar');
		const title = document.createElement('strong');
		title.textContent = 'Bails';
		this.#sizes = document.createElement('span');
		const hide = document.createElement('button');
		hide.type = 'button';
		hide.textContent = '×';
		hide.title = 'Hide the debug bar';
		hide.setAttribute('aria-label', 'Hide the debug bar');
		hide.addEventListener('click', () => {
			this.#inspector?.stop();
			this.element.remove();
		});
		this.element.append(title, this.#sizes, ...(this.#inspector ? [this.#inspector.toggle, hide, this.#inspector.panel] : [hide]));
	}

	/** Shows `sizes`, then the application's `figures`. */
	show(sizes: Sizes, figures: readonly Figure[] = []): void {
		const shown = [`state ${formatBytes(sizes.state)}`, `session ${formatBytes(sizes.session)}`, `version ${sizes.version}`];
		this.#sizes.textContent = [...shown, ...figures.map(({ name, value }) => `${name} ${value}`)].join(' · ');
	}

	/** Shows what an answer rendered. */
	rendered(render: Render): void {
		this.#inspector?.update(render);
	}
}

/**
 * Shows the debug bar in `document`, with the page's `sizes` and `figures` and the components of its `render`, and
 * those of each answer after.
 */
export function startBar(
	document: Document,
	events: Events,
	sizes: Sizes | null,
	figures: readonly Figure[] = [],
	render: Render | null = null
): Bar {
	const bar = new Bar(document, render);
	const rendered = (answer: Record<string, unknown>): void => {
		const render = renderOf(answer.rendered);
		if (render) {
			bar.rendered(render);
		}
	};
	if (sizes) {
		bar.show(sizes, figures);
	}
	events.subscribe(events.Topic.AJAX_CALL_SUCCESS, (_: TopicEvent, _attrs: Attributes, answer: unknown) => {
		if (!isObject(answer)) {
			return;
		}
		const debug = sizesOf(answer.debug);
		if (debug) {
			bar.show(debug, figuresOf(answer.figures));
		}
		rendered(answer);
	});
	events.subscribe(events.Topic.LAZY_SUCCESS, (_: TopicEvent, answer: unknown) => {
		if (isObject(answer)) {
			rendered(answer);
		}
	});
	const place = (): void => {
		document.body.append(bar.element);
	};
	if (document.body) {
		place();
	} else {
		document.addEventListener('DOMContentLoaded', place, { once: true });
	}
	return bar;
}

/** The mark of a window whose aids started, so the script loaded twice starts them once. */
const STARTED = Symbol.for('bails-debug-started');

/** Starts the aids the page's `<meta name="bails-debug">` asks for, once, after the client's script made `window.Bails`. */
export function startDebug(window: Window): void {
	const document = window.document;
	const meta = document.querySelector(`meta[name="${DEBUG_META}"]`);
	const marked = window as unknown as Record<symbol, boolean>;
	if (!meta || marked[STARTED]) {
		return;
	}
	const events = window.Bails?.Event;
	if (!events) {
		console.warn("Bails: the development aids need the client, whose script comes before theirs");
		return;
	}
	marked[STARTED] = true;
	const aids = new Set((meta.getAttribute('content') ?? '').split(/\s+/));
	if (aids.has('log')) {
		startLog(events, console);
	}
	if (aids.has('bar')) {
		const sizes = sizesOf({ state: meta.getAttribute('data-state'), session: meta.getAttribute('data-session'), version: meta.getAttribute('data-version') });
		startBar(document, events, sizes, figuresOf(meta.getAttribute('data-figures')), renderOf(meta.getAttribute('data-rendered')));
	}
}

function isObject(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null;
}
