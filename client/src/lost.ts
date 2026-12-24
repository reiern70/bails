/*
 * The scripts of the page's head that the network lost (#1713): a browser drops the requests on their way when the
 * device's network changes, and the page would stay without those scripts until it is loaded again. The client asks for
 * them again, a few times.
 *
 * A browser may keep that a module's URL failed and never fetch it again for the page, as Chrome does; another fragment
 * makes it another module, of the same request. The first try has none, for a browser that fetches it again.
 */

import { trustedScriptUrl } from './trusted.ts';

/** The milliseconds before each try. */
const TRIES = [0, 250, 1_000, 3_000];

/** The attributes of a head item's script that its next try has too. */
const KEPT = ['type', 'media', 'crossorigin', 'data-bails-head'];

/** Asks again for the head's scripts that were lost. */
export class LostScripts {
	readonly #document: Document;
	readonly #nonce: string;
	readonly #tries = new Set<Element>();
	readonly #waiting = new Map<Element, Promise<void>>();

	constructor(document: Document, nonce: string) {
		this.#document = document;
		this.#nonce = nonce;
	}

	/** Hears the scripts that fail to load, until `signal` aborts. */
	start(signal: AbortSignal): void {
		const failed = (event: Event): void => {
			const script = event.target;
			if (script instanceof Element && this.#lost(script)) {
				const tries = this.#again(script as HTMLScriptElement, signal);
				this.#waiting.set(script, tries);
				void tries.then(() => this.#waiting.delete(script));
			}
		};
		this.#document.addEventListener('error', failed, { capture: true, signal });
	}

	/** The end of the tries for `script`, which failed; `undefined` when it is not asked for again. */
	again(script: Element): Promise<void> | undefined {
		return this.#waiting.get(script);
	}

	/** The end of the tries under way; `null` without any. */
	settled(): Promise<void> | null {
		return this.#waiting.size > 0 ? Promise.all(this.#waiting.values()).then(() => undefined) : null;
	}

	/**
	 * Whether the network may have lost `element`: a script of a head item, of the page's own origin and with its nonce,
	 * so that one its policy refused stays refused, which the server did not answer with an error.
	 */
	#lost(element: Element): boolean {
		if (!element.matches('script[src][data-bails-head]') || this.#tries.has(element) || this.#waiting.has(element)) {
			return false;
		}
		const script = element as HTMLScriptElement;
		const url = parsedUrl(script.src);
		if (url === null || url.origin !== this.#document.defaultView?.location.origin || (script.nonce ?? '') !== this.#nonce) {
			return false;
		}
		url.hash = '';
		const entries = this.#document.defaultView.performance?.getEntriesByName?.(url.href, 'resource') ?? [];
		// 0 for no answer, 200 for one cut off, or a script whose import was lost; a browser may not tell.
		return ((entries.at(-1) as PerformanceResourceTiming | undefined)?.responseStatus ?? 0) < 400;
	}

	async #again(lost: HTMLScriptElement, signal: AbortSignal): Promise<void> {
		const integrity = lost.getAttribute('integrity') ?? mappedIntegrity(this.#document, lost.src);
		let last = lost;
		for (const [tried, wait] of TRIES.entries()) {
			if (wait > 0) {
				await new Promise((resolve) => setTimeout(resolve, wait));
			}
			if (signal.aborted || !last.isConnected) {
				return;
			}
			const next = this.#document.createElement('script');
			for (const name of KEPT) {
				const value = lost.getAttribute(name);
				if (value !== null) {
					next.setAttribute(name, value);
				}
			}
			if (integrity !== '') {
				next.setAttribute('integrity', integrity);
			}
			if (this.#nonce !== '') {
				next.nonce = this.#nonce;
			}
			const url = new URL(lost.src);
			if (tried > 0) {
				url.hash = `bails-${tried}`;
			}
			// Added scripts run in the order they were added, as the page's own do.
			next.async = false;
			next.src = trustedScriptUrl(this.#document, url.href);
			this.#tries.add(next);
			const loaded = new Promise<boolean>((resolve) => {
				next.addEventListener('load', () => resolve(true), { once: true, signal });
				next.addEventListener('error', () => resolve(false), { once: true, signal });
				signal.addEventListener('abort', () => resolve(false), { once: true });
			});
			last.replaceWith(next);
			const found = await loaded;
			this.#tries.delete(next);
			if (found) {
				return;
			}
			last = next;
		}
		if (!signal.aborted) {
			console.error(`Bails: ${lost.getAttribute('src')} did not load`);
		}
	}
}

function parsedUrl(url: string): URL | null {
	try {
		return new URL(url);
	} catch {
		return null;
	}
}

/** The integrity the page's import map gives the module at `url`, which a browser looks up with its fragment. */
function mappedIntegrity(document: Document, url: string): string {
	try {
		const map = JSON.parse(document.querySelector('script[type=importmap]')?.textContent ?? '{}') as {
			integrity?: Record<string, unknown>;
		};
		for (const [key, value] of Object.entries(map.integrity ?? {})) {
			if (typeof value === 'string' && new URL(key, document.baseURI).href === url) {
				return value;
			}
		}
	} catch {
		// A map that does not read gives none in the browser either.
	}
	return '';
}
