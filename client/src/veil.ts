/*
 * What the page shows while it waits for the server: the class bails-busy on <html>, the veil over the page after a
 * moment, and the message of an error. Their look is set through the CSSOM, which a strict Content Security Policy
 * allows; a page restyles them with !important.
 */

const BUSY_CLASS = 'bails-busy';
const VEIL_CLASS = 'bails-veil';
const ERROR_CLASS = 'bails-error';
const TOP = '2147483647';

/** The busy state of a page, its veil and its error message. */
export class Busy {
	readonly #document: Document;
	readonly #delay: () => number;
	#timer: ReturnType<typeof setTimeout> | undefined = undefined;
	#veil: HTMLElement | null = null;
	#message: HTMLElement | null = null;
	/** Whether the veil waits while a form's files go, so that it covers no bar of theirs (#177). */
	#held = false;

	/**
	 * @param document the page
	 * @param delay the milliseconds before the veil shows
	 */
	constructor(document: Document, delay: () => number) {
		this.#document = document;
		this.#delay = delay;
	}

	/** A request waits or is on its way: the page is busy, and the veil shows after a moment. */
	start(): void {
		this.#hideMessage();
		this.#document.documentElement.classList.add(BUSY_CLASS);
		if (this.#held || this.#timer !== undefined || this.#veil?.isConnected) {
			return;
		}
		const delay = this.#delay();
		if (delay <= 0) {
			this.showVeil();
		} else if (Number.isFinite(delay)) {
			this.#timer = setTimeout(() => this.showVeil(), delay);
		}
	}

	/** No request waits any more. */
	stop(): void {
		this.#document.documentElement.classList.remove(BUSY_CLASS);
		clearTimeout(this.#timer);
		this.#timer = undefined;
		this.#veil?.remove();
	}

	/** The client stops: no timer is left, and the page is neither busy nor veiled, nor shows a message (#72). */
	end(): void {
		this.#held = false;
		this.stop();
		this.#hideMessage();
	}

	/** A form's files go, and its bars show how much went (#177): the veil waits, and goes if it showed. */
	hold(): void {
		this.#held = true;
		clearTimeout(this.#timer);
		this.#timer = undefined;
		this.#veil?.remove();
	}

	/** The files went, or failed to: the veil shows after a moment again while the page is busy. */
	release(): void {
		if (!this.#held) {
			return;
		}
		this.#held = false;
		if (this.#document.documentElement.classList.contains(BUSY_CLASS)) {
			this.start();
		}
	}

	/** Puts the veil over the page now. */
	showVeil(): void {
		clearTimeout(this.#timer);
		this.#timer = undefined;
		if (!this.#veil) {
			const veil = this.#document.createElement('div');
			veil.className = VEIL_CLASS;
			veil.setAttribute('aria-hidden', 'true');
			Object.assign(veil.style, {
				position: 'fixed',
				top: '0',
				right: '0',
				bottom: '0',
				left: '0',
				zIndex: TOP,
				cursor: 'wait',
				background: 'rgba(128, 128, 128, 0.25)'
			});
			this.#veil = veil;
		}
		if (!this.#veil.isConnected) {
			this.#parent().append(this.#veil);
		}
	}

	/** Shows the message of an error, which a click takes away. */
	showMessage(text: string): void {
		if (!this.#message) {
			const message = this.#document.createElement('div');
			message.className = ERROR_CLASS;
			message.setAttribute('role', 'alert');
			Object.assign(message.style, {
				position: 'fixed',
				top: '1rem',
				left: '50%',
				transform: 'translateX(-50%)',
				maxWidth: 'calc(100% - 2rem)',
				zIndex: TOP,
				padding: '0.75rem 1rem',
				borderRadius: '0.375rem',
				background: '#b3261e',
				color: '#fff',
				font: '0.875rem/1.4 system-ui, sans-serif',
				boxShadow: '0 2px 8px rgba(0, 0, 0, 0.3)',
				cursor: 'pointer'
			});
			message.addEventListener('click', () => this.#hideMessage());
			this.#message = message;
		}
		this.#message.textContent = text;
		if (!this.#message.isConnected) {
			this.#parent().append(this.#message);
		}
	}

	#hideMessage(): void {
		this.#message?.remove();
	}

	#parent(): Element {
		return this.#document.body ?? this.#document.documentElement;
	}
}

/**
 * The indicators of the calls that wait or are on their way (#186): each element of an indicator's id shows while one
 * of its calls does, without its `hidden`, and the element of each call is `aria-busy` meanwhile.
 */
export class Indicators {
	readonly #document: Document;
	/** How many calls show each indicator, by its id. */
	readonly #shown = new Map<string, number>();
	/** How many calls of each element wait or are on their way. */
	readonly #busy = new Map<Element, number>();

	constructor(document: Document) {
		this.#document = document;
	}

	/** A call of `source` with the indicator `id` waits: the indicator shows, and `source` is busy. */
	show(id: string, source: Element): void {
		this.#shown.set(id, (this.#shown.get(id) ?? 0) + 1);
		this.#document.getElementById(id)?.removeAttribute('hidden');
		this.#busy.set(source, (this.#busy.get(source) ?? 0) + 1);
		source.setAttribute('aria-busy', 'true');
	}

	/** The call of `source` with the indicator `id` is done: the last one of each hides it and frees `source`. */
	hide(id: string, source: Element): void {
		const shown = (this.#shown.get(id) ?? 1) - 1;
		if (shown > 0) {
			this.#shown.set(id, shown);
		} else {
			this.#shown.delete(id);
			this.#document.getElementById(id)?.setAttribute('hidden', '');
		}
		const busy = (this.#busy.get(source) ?? 1) - 1;
		if (busy > 0) {
			this.#busy.set(source, busy);
		} else {
			this.#busy.delete(source);
			source.removeAttribute('aria-busy');
		}
	}

	/** The client stops: every indicator hides, and no element is busy. */
	end(): void {
		for (const id of this.#shown.keys()) {
			this.#document.getElementById(id)?.setAttribute('hidden', '');
		}
		for (const source of this.#busy.keys()) {
			source.removeAttribute('aria-busy');
		}
		this.#shown.clear();
		this.#busy.clear();
	}
}
