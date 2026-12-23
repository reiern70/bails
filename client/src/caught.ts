/*
 * The click a veil catches (#733): the mouse goes down on a control while a call is on its way, the veil comes up
 * before it goes up, and the browser clicks nothing, as the press and the release are not on the same element. Once
 * no veil covers the control, it gets the click, if it is still in the page, shown and enabled.
 *
 * And a press on a veil leaves the focus where it is (#1259): the browser would take it from the field the user types
 * in, and the keys that follow would go nowhere.
 */

/** The classes of the veils, the page's and a region's. */
const VEILS = '.bails-veil, .bails-local-veil';

/** Whether `target` is a veil, or in one. */
function veiled(target: EventTarget | null): boolean {
	return target instanceof Element && target.closest(VEILS) !== null;
}

/** Keeps the browser from moving the focus for a press on a veil. */
function keepFocus(event: MouseEvent): void {
	if (veiled(event.target)) {
		event.preventDefault();
	}
}

/** The press under way and the click a veil caught, to give back. */
export class CaughtClicks {
	readonly #document: Document;
	#pressed: Element | null = null;
	#caught: Element | null = null;

	constructor(document: Document) {
		this.#document = document;
	}

	/** Follows the presses of the page; returns what stops following them. */
	start(): () => void {
		const down = (event: PointerEvent): void => this.#down(event);
		const up = (event: PointerEvent): void => this.#up(event);
		this.#document.addEventListener('pointerdown', down, true);
		this.#document.addEventListener('pointerup', up, true);
		this.#document.addEventListener('mousedown', keepFocus, true);
		return () => {
			this.#document.removeEventListener('pointerdown', down, true);
			this.#document.removeEventListener('pointerup', up, true);
			this.#document.removeEventListener('mousedown', keepFocus, true);
			this.#pressed = null;
			this.#caught = null;
		};
	}

	/** A veil went down: the click it caught goes, once no other veil covers its element. */
	lowered(): void {
		if (this.#caught) {
			queueMicrotask(() => this.#giveBack());
		}
	}

	#down(event: PointerEvent): void {
		if (event.button !== 0) {
			return;
		}
		// A press on a veil leaves the click caught before alone; one elsewhere is what the user wants now.
		if (veiled(event.target)) {
			this.#pressed = null;
			return;
		}
		this.#caught = null;
		this.#pressed = event.target instanceof Element ? event.target : null;
	}

	#up(event: PointerEvent): void {
		const pressed = this.#pressed;
		this.#pressed = null;
		if (event.button === 0 && pressed && veiled(event.target)) {
			this.#caught = pressed;
		}
	}

	#giveBack(): void {
		const target = this.#caught;
		if (!target || this.#covered(target)) {
			return;
		}
		this.#caught = null;
		const shown = typeof target.checkVisibility !== 'function' || target.checkVisibility();
		if (!target.isConnected || !shown || target.closest(':disabled') !== null) {
			return;
		}
		const window = this.#document.defaultView;
		if (window && target instanceof window.HTMLElement) {
			target.click();
		} else {
			target.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, composed: true }));
		}
	}

	/** Whether a veil still covers the middle of `target`. */
	#covered(target: Element): boolean {
		const box = target.getBoundingClientRect();
		const top = typeof this.#document.elementFromPoint === 'function'
			? this.#document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)
			: null;
		return veiled(top);
	}
}
