/*
 * Lazy panels (#771): each placeholder with data-bails-lazy asks for its content as the client finds it, all of a page's
 * at once, beside the queue of events, by a GET that makes no version and spends no render. The answer is an Ajax
 * update that takes the placeholder's place; one that comes after the page's version changed is asked for again with
 * the new version. A failure shows its text and a button that tries again. The placeholder's look is set through the
 * CSSOM; a page restyles it with !important.
 */

import { AJAX_HEADER, STATE_PARAM, type Answer } from './protocol.ts';

/** The attribute of a placeholder that holds the URL of its content. */
export const LAZY_ATTRIBUTE = 'data-bails-lazy';

/** The attribute of a placeholder that holds the text of a failure. */
export const LAZY_FAILURE_ATTRIBUTE = 'data-bails-lazy-failure';

/** The attribute of a placeholder that holds the text of the button that tries again. */
export const LAZY_RETRY_ATTRIBUTE = 'data-bails-lazy-retry';

/** The attribute of a placeholder that names its spinner: `ring`, `dots` or `bar`. */
export const LAZY_SPINNER_ATTRIBUTE = 'data-bails-lazy-spinner';

/** The attribute of a placeholder that holds the milliseconds before its veil and spinner show (#800). */
export const LAZY_DELAY_ATTRIBUTE = 'data-bails-lazy-delay';

/** The hidden input of a placeholder in a form, which names the panel whose fields a submit leaves alone (#779). */
export const LAZY_FIELD = 'bails-lazy';

/** The milliseconds before a placeholder's veil and spinner show, unless its attribute says otherwise (#800). */
export const LAZY_VEIL_DELAY = 300;

/** How often a load is asked for again because the page's version changed while it was on its way. */
export const LAZY_TRIES = 3;

/** What the lazy panels need of the client. */
export interface LazyHost {
	readonly document: Document;
	fetch(url: string, init: RequestInit): Promise<Response>;
	/** The page's state token now. */
	state(): string;
	/** The milliseconds a load may take; zero for no limit. */
	timeout(): number;
	/** Applies the answer of a load; `since` is the count of the user's edits when it went. */
	apply(answer: Answer, since: number, signal: AbortSignal): Promise<void>;
	/** The count of the user's edits now. */
	edits(): number;
}

interface Load {
	controller: AbortController;
	/** What the placeholder held before a failure replaced it. */
	content: Node[] | null;
}

/** The placeholders of a page and their loads. */
export class LazyPanels {
	readonly #host: LazyHost;
	readonly #loads = new Map<Element, Load>();

	constructor(host: LazyHost) {
		this.#host = host;
	}

	/** Starts the load of each placeholder of the page that has none on its way. */
	scan(): void {
		for (const [element, load] of this.#loads) {
			// An update that rendered the placeholder anew morphs it in place and drops its look: its load starts again.
			if (!element.isConnected || (element instanceof element.ownerDocument.defaultView!.HTMLElement && !element.dataset.bailsLazyStyled)) {
				load.controller.abort();
				this.#loads.delete(element);
			}
		}
		for (const element of this.#host.document.querySelectorAll(`[${LAZY_ATTRIBUTE}]`)) {
			if (!this.#loads.has(element)) {
				this.#start(element);
			}
		}
	}

	/** The page goes or hides: no load goes on, and the next scan starts them again. */
	stop(): void {
		for (const load of this.#loads.values()) {
			load.controller.abort();
		}
		this.#loads.clear();
	}

	/** Whether a load of `element` is on its way. */
	loading(element: Element): boolean {
		return this.#loads.has(element);
	}

	#start(element: Element): void {
		const load: Load = { controller: new AbortController(), content: null };
		this.#loads.set(element, load);
		styleLazy(element);
		void this.#load(element, load, 0);
	}

	async #load(element: Element, load: Load, tries: number): Promise<void> {
		const host = this.#host;
		const signal = load.controller.signal;
		const state = host.state();
		const url = contentUrl(host.document, element.getAttribute(LAZY_ATTRIBUTE) ?? '', state);
		if (url === null) {
			console.error('Bails: a lazy panel names no URL of the page for its content');
			this.#fail(element, load);
			return;
		}
		const since = host.edits();
		const timeout = host.timeout();
		const timer = timeout > 0 ? setTimeout(() => load.controller.abort(), timeout) : undefined;
		let answer: Answer;
		try {
			const response = await host.fetch(url, {
				method: 'GET',
				headers: { [AJAX_HEADER]: '1', Accept: 'application/json' },
				credentials: 'same-origin',
				signal
			});
			if (response.status !== 200 || !(response.headers.get('Content-Type') ?? '').startsWith('application/json')) {
				throw new Error(`the answer is ${response.status}, not JSON`);
			}
			answer = (await response.json()) as Answer;
		} catch (error) {
			clearTimeout(timer);
			if (this.#loads.get(element) === load && element.isConnected) {
				console.error('Bails: a lazy panel could not load its content', error);
				this.#fail(element, load);
			}
			return;
		}
		clearTimeout(timer);
		if (this.#loads.get(element) !== load || !element.isConnected) {
			return;
		}
		// The page's version changed while the content was on its way: the content of the new one.
		if (host.state() !== state && tries + 1 < LAZY_TRIES) {
			await this.#load(element, load, tries + 1);
			return;
		}
		// The load stays noted while the answer waits for its calls (#1604), so that no scan starts another.
		try {
			await host.apply(answer, since, signal);
		} finally {
			if (this.#loads.get(element) === load) {
				this.#loads.delete(element);
			}
		}
		this.scan();
	}

	/** Shows the failure in the placeholder, with a button that tries again. */
	#fail(element: Element, load: Load): void {
		const document = this.#host.document;
		load.content = [...element.childNodes];
		// The panel's name stays, so a submit still leaves its fields alone (#779).
		element.replaceChildren(...load.content.filter((node) => node instanceof Element && node.matches(`input[name="${LAZY_FIELD}"]`)));
		element.setAttribute('aria-busy', 'false');
		const message = document.createElement('span');
		message.className = 'bails-lazy-failure';
		message.setAttribute('role', 'alert');
		message.textContent = element.getAttribute(LAZY_FAILURE_ATTRIBUTE) || 'The content could not be loaded.';
		const retry = document.createElement('button');
		retry.type = 'button';
		retry.className = 'bails-lazy-retry';
		retry.textContent = element.getAttribute(LAZY_RETRY_ATTRIBUTE) || 'Try again';
		Object.assign(retry.style, { marginInlineStart: '0.5em' });
		retry.addEventListener('click', () => {
			if (this.#loads.get(element) !== load) {
				return;
			}
			element.replaceChildren(...(load.content ?? []));
			element.setAttribute('aria-busy', 'true');
			this.#loads.delete(element);
			this.#start(element);
		});
		element.append(message, retry);
	}
}

/**
 * The URL of a placeholder's content, `url` with the page's version of `state` in its `s`, when it is the page's own
 * origin; else `null`.
 */
export function contentUrl(document: Document, url: string, state: string): string | null {
	if (url === '') {
		return null;
	}
	let parsed: URL;
	try {
		parsed = new URL(url, document.baseURI);
	} catch {
		return null;
	}
	if (parsed.origin !== document.location?.origin) {
		return null;
	}
	if (state !== '') {
		parsed.searchParams.set(STATE_PARAM, state.split('~')[0]);
	}
	return parsed.href;
}

/** The milliseconds before the veil of the placeholder `element` shows: its attribute's, of up to six digits. */
function delayOf(element: Element): number {
	const value = element.getAttribute(LAZY_DELAY_ATTRIBUTE);
	return value !== null && /^\d{1,6}$/.test(value) ? Number(value) : LAZY_VEIL_DELAY;
}

/** Styles the placeholder `element`, its veil, spinner and status, unless it was styled. */
function styleLazy(element: Element): void {
	if (!(element instanceof element.ownerDocument.defaultView!.HTMLElement) || element.dataset.bailsLazyStyled) {
		return;
	}
	element.dataset.bailsLazyStyled = '1';
	const window = element.ownerDocument.defaultView!;
	if (window.getComputedStyle?.(element).position === 'static') {
		element.style.position = 'relative';
	}
	Object.assign(element.style, { minHeight: '3rem' });
	const still = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
	const veil = element.querySelector<HTMLElement>(':scope > .bails-lazy-veil');
	if (veil) {
		Object.assign(veil.style, {
			position: 'absolute',
			inset: '0',
			display: 'flex',
			alignItems: 'center',
			justifyContent: 'center',
			background: 'rgba(128, 128, 128, 0.15)',
			cursor: 'wait',
			zIndex: '1'
		});
		const delay = delayOf(element);
		if (delay > 0) {
			// A quick load flashes nothing: the veil and its spinner show once the delay is over (#800).
			veil.style.visibility = 'hidden';
			window.setTimeout(() => {
				veil.style.visibility = '';
			}, delay);
		}
	}
	const status = element.querySelector<HTMLElement>(':scope > .bails-lazy-status');
	if (status) {
		Object.assign(status.style, {
			position: 'absolute',
			width: '1px',
			height: '1px',
			overflow: 'hidden',
			clipPath: 'inset(50%)',
			whiteSpace: 'nowrap'
		});
	}
	const spinner = veil?.querySelector<HTMLElement>('.bails-lazy-spinner');
	if (!spinner) {
		return;
	}
	switch (element.getAttribute(LAZY_SPINNER_ATTRIBUTE)) {
		case 'dots':
			Object.assign(spinner.style, { display: 'flex', gap: '0.4rem' });
			[...spinner.children].forEach((dot, index) => {
				Object.assign((dot as HTMLElement).style, {
					width: '0.6rem',
					height: '0.6rem',
					borderRadius: '50%',
					background: '#555'
				});
				if (!still) {
					dot.animate?.([{ opacity: 1 }, { opacity: 0.2 }, { opacity: 1 }], {
						duration: 900,
						delay: index * 150,
						iterations: Infinity
					});
				}
			});
			break;
		case 'bar':
			Object.assign(spinner.style, {
				width: '6rem',
				height: '0.3rem',
				borderRadius: '0.15rem',
				background: '#555',
				transformOrigin: 'left'
			});
			if (!still) {
				spinner.animate?.([{ transform: 'scaleX(0.1)' }, { transform: 'scaleX(1)' }, { transform: 'scaleX(0.1)' }], {
					duration: 1200,
					iterations: Infinity
				});
			}
			break;
		default:
			Object.assign(spinner.style, {
				width: '2rem',
				height: '2rem',
				boxSizing: 'border-box',
				borderRadius: '50%',
				border: '0.25rem solid rgba(128, 128, 128, 0.4)',
				borderTopColor: '#555'
			});
			if (!still) {
				spinner.animate?.([{ transform: 'rotate(0)' }, { transform: 'rotate(360deg)' }], {
					duration: 800,
					iterations: Infinity
				});
			}
	}
}
