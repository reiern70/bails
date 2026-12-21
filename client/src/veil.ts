/*
 * What the page shows while it waits for the server: the class bails-busy on <html>, the veil over the page and its
 * spinner after a moment (#800), and the message of an error. Their look is set through the CSSOM, which a strict Content Security Policy
 * allows; a page restyles them with !important.
 */

const BUSY_CLASS = 'bails-busy';
const VEIL_CLASS = 'bails-veil';
const ERROR_CLASS = 'bails-error';
const LOCAL_CLASS = 'bails-local-veil';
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
	/** Whether a call of the queue wants the page's veil, not one of its own. */
	#wanted = false;
	readonly #lowered: () => void;

	/**
	 * @param document the page
	 * @param delay the milliseconds before the veil shows
	 * @param lowered what hears that the veil went down
	 */
	constructor(document: Document, delay: () => number, lowered: () => void = () => {}) {
		this.#document = document;
		this.#delay = delay;
		this.#lowered = lowered;
	}

	/** A request waits or is on its way: the page is busy, and the veil shows after a moment. */
	start(veil = true): void {
		this.#hideMessage();
		this.#document.documentElement.classList.add(BUSY_CLASS);
		this.#wanted ||= veil;
		if (!veil || this.#held || this.#timer !== undefined || this.#veil?.isConnected) {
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
		this.#wanted = false;
		clearTimeout(this.#timer);
		this.#timer = undefined;
		this.#lower();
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
		this.#lower();
	}

	/** The page stays busy, but no call left wants its veil (#1485): the veil goes if it showed, else it never shows. */
	unwanted(): void {
		this.#wanted = false;
		clearTimeout(this.#timer);
		this.#timer = undefined;
		this.#lower();
	}

	/** The files went, or failed to: the veil shows after a moment again while the page is busy. */
	release(): void {
		if (!this.#held) {
			return;
		}
		this.#held = false;
		if (this.#wanted) {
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
				display: 'flex',
				alignItems: 'center',
				justifyContent: 'center',
				cursor: 'wait',
				background: 'rgba(128, 128, 128, 0.25)'
			});
			veil.append(spinnerOf(this.#document, `${VEIL_CLASS}-spinner`));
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

	/** Whether the veil is over the page now. */
	veiled(): boolean {
		return this.#veil?.isConnected === true;
	}

	#lower(): void {
		if (this.#veil?.isConnected) {
			this.#veil.remove();
			this.#lowered();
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

/** A veil over one element, for as long as calls of its own wait or are on their way. */
interface Local {
	calls: number;
	region: Element;
	veil: HTMLElement | null;
	timer: ReturnType<typeof setTimeout> | undefined;
	frame: number | undefined;
}

/**
 * The veils over parts of the page (#601), each in place of the page's for the calls from inside an element with
 * `data-bails-veil`: over that element, or the element of the id the attribute names.
 */
export class LocalVeils {
	readonly #document: Document;
	readonly #delay: () => number;
	readonly #shown = new Map<string | Element, Local>();
	#held = false;
	readonly #lowered: () => void;

	constructor(document: Document, delay: () => number, lowered: () => void = () => {}) {
		this.#document = document;
		this.#delay = delay;
		this.#lowered = lowered;
	}

	/** The element a call from `source` veils, or `null` for the page's veil. */
	regionOf(source: Element): Element | null {
		const marked = source.closest('[data-bails-veil]');
		const id = marked?.getAttribute('data-bails-veil');
		return id ? this.#document.getElementById(id) : (marked ?? null);
	}

	/** A call that veils `region` waits; returns what `hide` takes once it is done. */
	show(region: Element): string | Element {
		const key = region.id || region;
		let local = this.#shown.get(key);
		if (!local) {
			local = { calls: 0, region, veil: null, timer: undefined, frame: undefined };
			this.#shown.set(key, local);
			this.#start(key, local);
		}
		local.calls += 1;
		return key;
	}

	/** A call that veiled `key` is done: the last one takes the veil away. */
	hide(key: string | Element): void {
		const local = this.#shown.get(key);
		if (local && --local.calls <= 0) {
			this.#remove(local);
			this.#shown.delete(key);
		}
	}

	/** Whether a veil shown now covers `element`. */
	covers(element: Element): boolean {
		for (const local of this.#shown.values()) {
			if (local.veil?.isConnected && local.region.contains(element)) {
				return true;
			}
		}
		return false;
	}

	/** A form's files go (#177): the veils wait, as the page's does. */
	hold(): void {
		this.#held = true;
		this.#shown.forEach((local) => this.#remove(local));
	}

	release(): void {
		if (this.#held) {
			this.#held = false;
			this.#shown.forEach((local, key) => this.#start(key, local));
		}
	}

	end(): void {
		this.#held = false;
		this.#shown.forEach((local) => this.#remove(local));
		this.#shown.clear();
	}

	#start(key: string | Element, local: Local): void {
		const delay = this.#delay();
		if (this.#held || !Number.isFinite(delay)) {
			return;
		}
		if (delay <= 0) {
			this.#cover(key, local);
		} else {
			local.timer = setTimeout(() => this.#cover(key, local), delay);
		}
	}

	#remove(local: Local): void {
		clearTimeout(local.timer);
		local.timer = undefined;
		if (local.frame !== undefined) {
			this.#document.defaultView?.cancelAnimationFrame?.(local.frame);
			local.frame = undefined;
		}
		const veil = local.veil;
		local.veil = null;
		if (veil?.isConnected) {
			veil.remove();
			this.#lowered();
		}
	}

	#cover(key: string | Element, local: Local): void {
		local.timer = undefined;
		const veil = this.#document.createElement('div');
		veil.className = LOCAL_CLASS;
		veil.setAttribute('aria-hidden', 'true');
		Object.assign(veil.style, {
			position: 'fixed',
			zIndex: TOP,
			display: 'flex',
			alignItems: 'center',
			justifyContent: 'center',
			overflow: 'hidden',
			cursor: 'wait',
			background: 'rgba(128, 128, 128, 0.25)'
		});
		veil.append(spinnerOf(this.#document, `${LOCAL_CLASS}-spinner`));
		local.veil = veil;
		(this.#document.body ?? this.#document.documentElement).append(veil);
		this.#follow(key, local);
	}

	/** Keeps the veil over its element, found again by its id after an update, as the page scrolls and changes. */
	#follow(key: string | Element, local: Local): void {
		const veil = local.veil;
		if (!veil) {
			return;
		}
		if (!local.region.isConnected && typeof key === 'string') {
			local.region = this.#document.getElementById(key) ?? local.region;
		}
		const box = local.region.getBoundingClientRect();
		Object.assign(veil.style, {
			top: `${box.top}px`,
			left: `${box.left}px`,
			width: `${box.width}px`,
			height: `${box.height}px`
		});
		local.frame = this.#document.defaultView?.requestAnimationFrame?.(() => this.#follow(key, local));
	}
}

/** A ring that turns in the middle of a veil, of the class `name`. */
function spinnerOf(document: Document, name: string): HTMLElement {
	const spinner = document.createElement('div');
	spinner.className = name;
	Object.assign(spinner.style, {
		width: '2rem',
		height: '2rem',
		flex: 'none',
		boxSizing: 'border-box',
		borderRadius: '50%',
		border: '0.25rem solid rgba(128, 128, 128, 0.4)',
		borderTopColor: '#555'
	});
	spinner.animate?.([{ transform: 'rotate(0)' }, { transform: 'rotate(360deg)' }], { duration: 800, iterations: Infinity });
	return spinner;
}

/** The inputs whose Space types a character. */
const TYPED = new Set(['text', 'search', 'url', 'tel', 'email', 'password', 'number']);

/**
 * Whether a veil keeps `event` from the element it goes to (#736): Enter and Space, which press a button or a link,
 * unless they type there, Space in a text field and both in a text area or an editable element.
 */
export function veilDrops(event: KeyboardEvent, covered: (element: Element) => boolean): boolean {
	const space = event.key === ' ' || event.key === 'Spacebar';
	if (!space && event.key !== 'Enter') {
		return false;
	}
	const target = event.target as HTMLElement | null;
	if (target?.nodeType !== 1 || !covered(target)) {
		return false;
	}
	if (target.localName === 'textarea' || target.isContentEditable) {
		return false;
	}
	return !(space && target.localName === 'input' && TYPED.has((target as HTMLInputElement).type));
}
