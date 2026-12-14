/*
 * Sends the page where the server says once its session ended on its own (#577): the idle timeout after the page's last
 * request, the page asks the server, which does not renew the session, and waits again for the time it has left. With
 * the session guard (#793), it warns before the end, and keeps the session when the user asks or while a hold keeps it.
 */

import { SessionWarning, type WarningTexts } from './warning.ts';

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
	readonly #warning: SessionWarning;
	#timer: ReturnType<typeof setTimeout> | null = null;
	#asking: AbortController | null = null;
	#url = '';
	#texts: WarningTexts | null = null;
	/** How many holds keep the session (#793): while one does, the page keeps it rather than warn. */
	#holds = 0;

	constructor(window: Window, ask: Ask, go: (url: string) => void) {
		this.#window = window;
		this.#ask = ask;
		this.#go = go;
		this.#warning = new SessionWarning(window.document);
	}

	/**
	 * Asks `url` once `seconds` and the margin passed, in place of a wait or a check under way; with `texts`, the session
	 * guard's warning (#793), it asks once the warning's time before the end came, and warns or keeps the session then.
	 */
	arm(url: string, seconds: number, texts: WarningTexts | null = null): void {
		this.stop();
		this.#url = url;
		this.#texts = texts;
		this.#wait(seconds);
	}

	stop(): void {
		this.#clear();
		this.#warning.hide();
	}

	/** Holds the session while work that must not be cut off goes on; the function returned lets it go, once. */
	hold(): () => void {
		this.#holds++;
		if (this.#warning.shown) {
			void this.#keep();
		}
		let held = true;
		return () => {
			if (held) {
				held = false;
				this.#holds--;
			}
		};
	}

	get held(): boolean {
		return this.#holds > 0;
	}

	#clear(): void {
		if (this.#timer !== null) {
			clearTimeout(this.#timer);
			this.#timer = null;
		}
		this.#asking?.abort();
		this.#asking = null;
	}

	/** What the page does with `seconds` left of its session. */
	#wait(seconds: number): void {
		const texts = this.#texts;
		if (texts === null) {
			this.#after(seconds * 1_000 + EXPIRY_MARGIN, () => this.#check());
			return;
		}
		if (seconds > texts.seconds) {
			this.#warning.hide();
			this.#after((seconds - texts.seconds) * 1_000, () => this.#check());
			return;
		}
		if (this.#holds > 0) {
			void this.#keep();
			return;
		}
		this.#warning.show(texts, seconds, () => void this.#keep());
		this.#after(seconds * 1_000 + EXPIRY_MARGIN, () => this.#check());
	}

	#after(wait: number, then: () => void): void {
		this.#timer = setTimeout(() => {
			this.#timer = null;
			then();
		}, Math.min(wait, LONGEST_TIMER));
	}

	/** Asks the server about the session, or, with `keep`, renews it. */
	async #check(keep = false): Promise<void> {
		this.#clear();
		const asking = new AbortController();
		this.#asking = asking;
		let answer: unknown;
		let refused = false;
		try {
			const init: RequestInit = { credentials: 'same-origin', cache: 'no-store', signal: asking.signal };
			if (keep) {
				init.method = 'POST';
			}
			const response = await this.#ask(this.#url, init);
			refused = response.status === 403 || response.status === 404;
			answer = response.ok ? await response.json() : null;
		} catch {
			answer = null;
		}
		if (this.#asking !== asking) {
			return;
		}
		this.#asking = null;
		if (refused) {
			this.#warning.hide();
			return;
		}
		const told = answer !== null && typeof answer === 'object' ? (answer as { left?: unknown; redirect?: unknown }) : {};
		if (typeof told.redirect === 'string') {
			const target = ownPage(this.#window, told.redirect);
			if (target === null) {
				console.error(`Bails: the session ended, but "${told.redirect}" is not a page of the site, so the page stays`);
			} else {
				this.#warning.hide();
				this.#go(target);
			}
			return;
		}
		if (typeof told.left === 'number' && Number.isInteger(told.left) && told.left >= 0) {
			this.#wait(told.left);
			return;
		}
		if (keep) {
			this.#warning.failed();
		}
		this.#after(RETRY_WAIT, () => this.#check(keep && this.#holds > 0));
	}

	#keep(): Promise<void> {
		return this.#check(true);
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
