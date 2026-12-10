/*
 * Sends the page where the server says once its session ended on its own (#577): the idle timeout after the page's last
 * request, the page asks the server, which does not renew the session, and waits again for the time it has left.
 */

/** The milliseconds the page waits past the end of its session, so the server finds it ended. */
export const EXPIRY_MARGIN = 2_000;

/** The wait after a check that failed, in milliseconds. */
export const RETRY_WAIT = 60_000;

/** The longest wait a timer takes, in milliseconds. */
export const LONGEST_TIMER = 2_147_483_647;

/** Asks the server about the page's session, as `fetch`; the tests give their own. */
export type Ask = (url: string, init: RequestInit) => Promise<Response>;

export class SessionWatch {
	readonly #window: Window;
	readonly #ask: Ask;
	readonly #go: (url: string) => void;
	#timer: ReturnType<typeof setTimeout> | null = null;
	#asking: AbortController | null = null;

	constructor(window: Window, ask: Ask, go: (url: string) => void) {
		this.#window = window;
		this.#ask = ask;
		this.#go = go;
	}

	/** Asks `url` once `seconds` and the margin passed, in place of a wait or a check under way. */
	arm(url: string, seconds: number): void {
		this.stop();
		const wait = Math.min(seconds * 1_000 + EXPIRY_MARGIN, LONGEST_TIMER);
		this.#timer = setTimeout(() => void this.#check(url), wait);
	}

	stop(): void {
		if (this.#timer !== null) {
			clearTimeout(this.#timer);
			this.#timer = null;
		}
		this.#asking?.abort();
		this.#asking = null;
	}

	async #check(url: string): Promise<void> {
		this.#timer = null;
		const asking = new AbortController();
		this.#asking = asking;
		let answer: unknown;
		try {
			const response = await this.#ask(url, { credentials: 'same-origin', cache: 'no-store', signal: asking.signal });
			if (response.status === 403 || response.status === 404) {
				return;
			}
			answer = response.ok ? await response.json() : null;
		} catch {
			answer = null;
		}
		if (this.#asking !== asking) {
			return;
		}
		this.#asking = null;
		const told = answer !== null && typeof answer === 'object' ? (answer as { left?: unknown; redirect?: unknown }) : {};
		if (typeof told.redirect === 'string') {
			const target = ownPage(this.#window, told.redirect);
			if (target === null) {
				console.error(`Bails: the session ended, but "${told.redirect}" is not a page of the site, so the page stays`);
			} else {
				this.#go(target);
			}
			return;
		}
		if (typeof told.left === 'number' && Number.isInteger(told.left) && told.left >= 0) {
			this.arm(url, told.left);
			return;
		}
		this.arm(url, (RETRY_WAIT - EXPIRY_MARGIN) / 1_000);
	}
}

/** `url` when it is a path of the page's own site, `/…`; `null` for anything else. */
function ownPage(window: Window, url: string): string | null {
	if (!url.startsWith('/') || url.startsWith('//') || url.startsWith('/\\')) {
		return null;
	}
	try {
		const target = new URL(url, window.location.href);
		return target.origin === window.location.origin ? url : null;
	} catch {
		return null;
	}
}
