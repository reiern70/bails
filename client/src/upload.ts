/*
 * Sends a request with files by XMLHttpRequest (#177), which, unlike fetch, tells how much of a request's body went.
 */

import type { Upload } from './client.ts';

/** The headers of a response, as XMLHttpRequest gives them: one per line, `name: value`. */
function headersOf(text: string): Headers {
	const headers = new Headers();
	for (const line of text.trim().split(/[\r\n]+/)) {
		const colon = line.indexOf(':');
		if (colon > 0) {
			try {
				headers.append(line.slice(0, colon).trim(), line.slice(colon + 1).trim());
			} catch {
				// A header a Headers object refuses is left out.
			}
		}
	}
	return headers;
}

/** The statuses whose response has no body. */
const EMPTY = new Set([101, 103, 204, 205, 304]);

/**
 * Sends requests with files through `window`'s XMLHttpRequest, answering as `fetch` does: a response once its body
 * came, a rejection when the request failed, or an `AbortError` when its signal aborted it.
 */
export function xhrUpload(window: Window & typeof globalThis): Upload {
	return (url, init, progress) =>
		new Promise<Response>((resolve, reject) => {
			const signal = init.signal;
			const aborted = (): DOMException => new window.DOMException('The upload was aborted', 'AbortError');
			if (signal?.aborted) {
				reject(aborted());
				return;
			}
			const xhr = new window.XMLHttpRequest();
			xhr.open(init.method ?? 'POST', url);
			xhr.withCredentials = init.credentials === 'include';
			for (const [name, value] of new Headers(init.headers)) {
				xhr.setRequestHeader(name, value);
			}
			let total = 0;
			let told = -1;
			const tell = (loaded: number): void => {
				if (loaded !== told) {
					told = loaded;
					progress(loaded, total);
				}
			};
			xhr.upload.addEventListener('progress', (event) => {
				total = event.lengthComputable ? event.total : 0;
				tell(event.loaded);
			});
			// The last bytes went: told as such, whether the browser told their last progress or not.
			xhr.upload.addEventListener('load', () => {
				if (total > 0) {
					tell(total);
				}
			});
			const abort = (): void => xhr.abort();
			signal?.addEventListener('abort', abort, { once: true });
			const settle = (): void => signal?.removeEventListener('abort', abort);
			xhr.addEventListener('load', () => {
				settle();
				const status = xhr.status;
				const body = EMPTY.has(status) ? null : xhr.responseText;
				try {
					resolve(new window.Response(body, { status, statusText: xhr.statusText, headers: headersOf(xhr.getAllResponseHeaders()) }));
				} catch (error) {
					reject(error);
				}
			});
			xhr.addEventListener('error', () => {
				settle();
				reject(new TypeError('the upload failed'));
			});
			xhr.addEventListener('timeout', () => {
				settle();
				reject(new TypeError('the upload timed out'));
			});
			xhr.addEventListener('abort', () => {
				settle();
				reject(aborted());
			});
			xhr.send(init.body as XMLHttpRequestBodyInit | null | undefined);
		});
}
