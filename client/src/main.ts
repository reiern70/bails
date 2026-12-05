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

if (!window.Bails) {
	const client = new Client({
		window,
		fetch: (url, init) => window.fetch(url, init),
		upload: xhrUpload(window),
		assign: (url) => window.location.assign(url),
		reload: () => window.location.reload(),
		events: (url) => new EventSource(url),
		socket: (url) => new WebSocket(url),
		save: (blob, name) => saveBlob(window, blob, name),
		open: (url) => openWindow(window, url)
	});
	client.listen();
	window.Bails = client.api();
}
