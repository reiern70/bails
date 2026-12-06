/*
 * Starts the client of the page and makes it window.Bails, once, however often the script is loaded.
 */

import { Client, type Api } from './client.ts';
import { openWindow, saveBlob } from './download.ts';
import { xhrUpload } from './upload.ts';

declare global {
	interface Window {
		Bails?: Api;
	}
}

// The nonce of the page's Content Security Policy (#183), read from the client's own <script> while it runs: once the
// page has loaded, the browser hides it from the markup.
const nonce = (document.currentScript as HTMLScriptElement | null)?.nonce ?? '';

if (!window.Bails) {
	const client = new Client({
		nonce,
		window,
		fetch: (url, init) => window.fetch(url, init),
		upload: xhrUpload(window),
		assign: (url) => window.location.assign(url),
		replace: (url) => window.location.replace(url),
		reload: () => window.location.reload(),
		events: (url) => new EventSource(url),
		socket: (url) => new WebSocket(url),
		save: (blob, name) => saveBlob(window, blob, name),
		open: (url) => openWindow(window, url)
	});
	client.listen();
	window.Bails = client.api();
}
