/*
 * The downloads an answer orders (#179): the client fetches the file at its one-time URL without leaving the page, in
 * one of four ways, and finds out how it went, which it tells the component whose handler ordered it.
 */

import { BASE_META, DOWNLOAD_COOKIE_PREFIX, DOWNLOAD_PATH, FAILURE_TEXT_LIMIT, basePathOf, type Download } from './protocol.ts';

/** How often the client looks for the cookie that tells how a download in a frame or a window went, in milliseconds. */
export const COOKIE_POLL = 100;

/**
 * How long the client waits at most for the cookie of a download in a frame or a window, in milliseconds, whatever the
 * call's `timeout`, even none: the ticket's life, 60 seconds, after which its URL is spent or worth nothing, and a little
 * more for the answer's headers. A download the browser blocked, or a frame that failed before any answer, sets no
 * cookie.
 */
export const COOKIE_WAIT = 65_000;

/**
 * How long a frame whose download came stays, in milliseconds (#704): its cookie can come before the browser has
 * handed the answer to its downloads, and a frame removed before that saves nothing.
 */
export const FRAME_LINGER = 1_000;

/** The name of a file saved without one. */
export const DEFAULT_FILE_NAME = 'download';

/** How a download went. */
export interface Outcome {
	/** Whether the file came: saved, or taken by the browser. */
	ok: boolean;
	/** Its answer's status; `0` when none came. */
	status: number;
	/** The failure's text, at most `FAILURE_TEXT_LIMIT` bytes; empty for a success. */
	text: string;
}

/** What a download needs of the browser; the tests give their own. */
export interface DownloadEnvironment {
	window: Window & typeof globalThis;
	fetch(url: string, init: RequestInit): Promise<Response>;
	/** Goes to another URL: the page's own window, for `same-window`. */
	assign(url: string): void;
	/** Saves `blob` as a file named `name`; without it, a link with `download` saves it. */
	save?(blob: Blob, name: string): void;
	/**
	 * Opens a new window at `url` that cannot reach this page, as `noopener` makes it, and gives it, so the client can
	 * close it after a failure; `null` when the browser refused, as a pop-up blocker does. Without it, `window.open`.
	 */
	open?(url: string): Window | null;
}

/**
 * Whether `url` is a download's one-time URL, of the page's own site and below the application's `base` path (#199):
 * `/_bails/download?…`, or `/shop/_bails/download?…` under `/shop`. Never with a base the page's meta did not give
 * right, `null`.
 */
export function isDownloadUrl(url: unknown, base: string | null = ''): url is string {
	return typeof url === 'string' && base !== null && url.startsWith(`${base}${DOWNLOAD_PATH}?`);
}

/**
 * Fetches the file of `download`, as its mode says: a blob read whole and saved, or a hidden frame, a new window or
 * the page's own window, whose outcome the cookie of its key tells. Rejects when `signal` aborts first, as when the
 * client stops or gives up waiting.
 */
export async function fetchDownload(environment: DownloadEnvironment, download: Download, signal: AbortSignal): Promise<Outcome> {
	const url = download.url;
	const base = basePathOf(environment.window.document);
	if (base === null) {
		throw new Error(`the page's ${BASE_META} is not a base path, so no download is fetched`);
	}
	if (!isDownloadUrl(url, base)) {
		throw new Error(`the download's URL, ${JSON.stringify(url)}, is not under ${base}${DOWNLOAD_PATH}`);
	}
	const mode = download.mode ?? 'blob';
	if (mode === 'blob') {
		return fetchBlob(environment, url, signal);
	}
	const key = download.key;
	if (typeof key !== 'string' || !/^[0-9a-f]{16}$/.test(key)) {
		throw new Error(`the download in mode ${String(mode)} has no key for its cookie`);
	}
	const document = environment.window.document;
	switch (mode) {
		case 'frame': {
			const frame = document.createElement('iframe');
			frame.hidden = true;
			frame.style.display = 'none';
			frame.tabIndex = -1;
			frame.setAttribute('aria-hidden', 'true');
			// Its source before it joins the page, so it adds no entry to the history.
			frame.src = url;
			document.body.append(frame);
			let outcome: Outcome | undefined;
			try {
				outcome = await cookieOutcome(document, key, signal);
				return outcome;
			} finally {
				if (outcome?.ok) {
					setTimeout(() => frame.remove(), FRAME_LINGER);
				} else {
					frame.remove();
				}
			}
		}
		case 'new-window': {
			const opened = environment.open ? environment.open(url) : openWindow(environment.window, url);
			if (!opened) {
				return { ok: false, status: 0, text: 'the browser opened no window' };
			}
			const outcome = await cookieOutcome(document, key, signal);
			if (!outcome.ok) {
				opened.close();
			}
			return outcome;
		}
		case 'same-window':
			environment.assign(url);
			return cookieOutcome(document, key, signal);
		default:
			throw new Error(`no download goes in mode ${String(mode)}`);
	}
}

/**
 * A blob's download: a `fetch` of `url`, which follows no redirect. A success is read whole and saved under the name of
 * its `Content-Disposition`; any other status is a failure, with the answer's text, read as text alone.
 */
async function fetchBlob(environment: DownloadEnvironment, url: string, signal: AbortSignal): Promise<Outcome> {
	const response = await environment.fetch(url, { credentials: 'same-origin', redirect: 'error', signal });
	if (response.status < 200 || response.status > 299) {
		return { ok: false, status: response.status, text: failureText(await response.text()) };
	}
	const blob = await response.blob();
	signal.throwIfAborted();
	const name = fileNameOf(response.headers.get('Content-Disposition'));
	if (environment.save) {
		environment.save(blob, name);
	} else {
		saveBlob(environment.window, blob, name);
	}
	return { ok: true, status: response.status, text: '' };
}

/** Saves `blob` as `name` with a link's `download`, then lets go of its object URL. */
export function saveBlob(window: Window & typeof globalThis, blob: Blob, name: string): void {
	const url = window.URL.createObjectURL(blob);
	const link = window.document.createElement('a');
	link.href = url;
	link.download = name;
	link.rel = 'noopener';
	link.hidden = true;
	window.document.body.append(link);
	try {
		link.click();
	} finally {
		link.remove();
		// The browser reads the blob once the click is handled: the URL goes after that.
		window.setTimeout(() => window.URL.revokeObjectURL(url), 0);
	}
}

/**
 * Opens a new window at `url` that cannot reach this page: a blank one first, whose `opener` the client takes away,
 * then the URL, so the client keeps the window to close it after a failure, which `noopener` would not give.
 */
export function openWindow(window: Window & typeof globalThis, url: string): Window | null {
	const opened = window.open('about:blank', '_blank');
	if (!opened) {
		return null;
	}
	opened.opener = null;
	opened.location.href = url;
	return opened;
}

/**
 * How a download in a frame or a window went, as the cookie of `key` tells; a failure with status `0` when none came in
 * {@link COOKIE_WAIT} milliseconds. Rejects when `signal` aborts first.
 */
async function cookieOutcome(document: Document, key: string, signal: AbortSignal): Promise<Outcome> {
	signal.throwIfAborted();
	const waiting = new AbortController();
	const giveUp = (): void => waiting.abort();
	signal.addEventListener('abort', giveUp, { once: true });
	const timer = setTimeout(giveUp, COOKIE_WAIT);
	try {
		return outcomeOf(await cookieOf(document, key, waiting.signal));
	} catch (error) {
		if (signal.aborted) {
			throw error;
		}
		return { ok: false, status: 0, text: 'no answer came in time' };
	} finally {
		clearTimeout(timer);
		signal.removeEventListener('abort', giveUp);
	}
}

/**
 * The value of the cookie `bails-download-<key>`, once it comes, looked for every {@link COOKIE_POLL} milliseconds,
 * and taken away once read. Rejects when `signal` aborts first.
 */
export function cookieOf(document: Document, key: string, signal: AbortSignal): Promise<string> {
	return new Promise((resolve, reject) => {
		const stop = (): void => {
			clearInterval(timer);
			signal.removeEventListener('abort', aborted);
		};
		const aborted = (): void => {
			stop();
			reject(signal.reason ?? new DOMException('aborted', 'AbortError'));
		};
		const timer = setInterval(() => {
			const value = takeCookie(document, DOWNLOAD_COOKIE_PREFIX + key);
			if (value !== null) {
				stop();
				resolve(value);
			}
		}, COOKIE_POLL);
		if (signal.aborted) {
			aborted();
		} else {
			signal.addEventListener('abort', aborted, { once: true });
		}
	});
}

/** The value of the cookie `name`, which goes once read; `null` when there is none. */
export function takeCookie(document: Document, name: string): string | null {
	for (const pair of document.cookie.split(';')) {
		const at = pair.indexOf('=');
		if (at > 0 && pair.slice(0, at).trim() === name) {
			const secure = document.location?.protocol === 'https:' ? '; Secure' : '';
			document.cookie = `${name}=; Path=/; Max-Age=0; SameSite=Strict${secure}`;
			return pair.slice(at + 1).trim();
		}
	}
	return null;
}

/** How a download went, as the value of its cookie tells: `200`, or `<status>:<text>` with the text percent-encoded. */
export function outcomeOf(value: string): Outcome {
	const at = value.indexOf(':');
	const code = at < 0 ? value : value.slice(0, at);
	const status = /^[0-9]{1,3}$/.test(code) ? Number(code) : 0;
	if (at < 0 && status >= 200 && status <= 299) {
		return { ok: true, status, text: '' };
	}
	let text = at < 0 ? '' : value.slice(at + 1);
	try {
		text = decodeURIComponent(text);
	} catch {
		// Kept as it came.
	}
	return { ok: false, status, text: failureText(text) };
}

/** `text` without its control characters, cut at `FAILURE_TEXT_LIMIT` bytes of UTF-8 on a character's boundary, trimmed. */
export function failureText(text: string): string {
	let kept = '';
	let bytes = 0;
	for (const c of text) {
		const point = c.codePointAt(0) ?? 0;
		if (point < 0x20 || (point >= 0x7f && point <= 0x9f)) {
			continue;
		}
		const size = point < 0x80 ? 1 : point < 0x800 ? 2 : point < 0x10000 ? 3 : 4;
		if (bytes + size > FAILURE_TEXT_LIMIT) {
			break;
		}
		bytes += size;
		kept += c;
	}
	return kept.trim();
}

/**
 * The name of the file of a `Content-Disposition`: its `filename*`, in UTF-8, first, then its `filename`, without the
 * characters that would name a folder or hide; {@link DEFAULT_FILE_NAME} when it names none.
 */
export function fileNameOf(disposition: string | null): string {
	const params = new Map<string, string>();
	for (const param of (disposition ?? '').split(';').slice(1)) {
		const at = param.indexOf('=');
		if (at > 0) {
			params.set(param.slice(0, at).trim().toLowerCase(), param.slice(at + 1).trim());
		}
	}
	let name = '';
	const encoded = params.get('filename*');
	if (encoded && encoded.toLowerCase().startsWith("utf-8''")) {
		try {
			name = decodeURIComponent(encoded.slice("utf-8''".length));
		} catch {
			name = '';
		}
	}
	if (name === '') {
		name = (params.get('filename') ?? '').replace(/^"|"$/g, '');
	}
	name = name.replace(/[\u0000-\u001f\u007f]/g, '').replace(/[/\\]/g, '_').replace(/^[.\s]+|[.\s]+$/g, '');
	return name === '' ? DEFAULT_FILE_NAME : name;
}
