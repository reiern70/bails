/*
 * The check boxes that check every one of a group (#1004), as Wicket's `CheckGroupSelector`: each names its group, and
 * follows what is checked in it. The server writes them disabled, so without the client they do nothing.
 */

/** The path of the group a selector checks, as {@link GROUP_ATTRIBUTE} has it; written with `disabled`. */
export const SELECTOR_ATTRIBUTE = 'data-bails-selects';

/** A group's path, which tells its element from the others. */
export const GROUP_ATTRIBUTE = 'data-bails-check-group';

/** The `name` of a group's check boxes: others inside it are not its own. */
export const GROUP_NAME_ATTRIBUTE = 'data-bails-check-name';

/** The selectors of a page. */
export class Selectors {
	readonly #document: Document;
	/** Told each check box a selector changes, as the user's edits. */
	readonly #edited: (box: Element) => void;

	constructor(document: Document, edited: (box: Element) => void) {
		this.#document = document;
		this.#edited = edited;
	}

	/** Starts following the check boxes; the function returned stops it. */
	start(): () => void {
		const change = (event: Event): void => this.#changed(event);
		// A form has its first values once the event is over.
		const reset = (): void => void setTimeout(() => this.sync(), 0);
		const document = this.#document;
		document.addEventListener('input', change, true);
		document.addEventListener('change', change, true);
		document.addEventListener('reset', reset);
		return () => {
			document.removeEventListener('input', change, true);
			document.removeEventListener('change', change, true);
			document.removeEventListener('reset', reset);
		};
	}

	/** Shows in each selector whether all, some or none of its group's enabled check boxes are checked. */
	sync(): void {
		const selectors = this.#document.querySelectorAll<HTMLInputElement>(`input[${SELECTOR_ATTRIBUTE}]`);
		if (selectors.length === 0) {
			return;
		}
		for (const selector of selectors) {
			const boxes = this.#boxesOf(selector);
			const checked = boxes.filter((box) => box.checked).length;
			selector.disabled = boxes.length === 0;
			selector.checked = boxes.length > 0 && checked === boxes.length;
			selector.indeterminate = checked > 0 && checked < boxes.length;
		}
	}

	/** The enabled check boxes of `selector`'s group. */
	#boxesOf(selector: HTMLInputElement): HTMLInputElement[] {
		const path = selector.getAttribute(SELECTOR_ATTRIBUTE);
		const group = Array.from(this.#document.querySelectorAll(`[${GROUP_ATTRIBUTE}]`)).find(
			(element) => element.getAttribute(GROUP_ATTRIBUTE) === path
		);
		const name = group?.getAttribute(GROUP_NAME_ATTRIBUTE);
		return Array.from(group?.querySelectorAll<HTMLInputElement>('input[type="checkbox"]') ?? []).filter(
			(box) => box.name === name && !box.matches(':disabled')
		);
	}

	/**
	 * A selector's own events go no further: in their place one of the check boxes it changed has them, once for them
	 * all, so the group's Ajax behavior answers once.
	 */
	#changed(event: Event): void {
		const target = event.target as Element;
		if (!target.matches?.(`input[${SELECTOR_ATTRIBUTE}]`)) {
			this.sync();
			return;
		}
		event.stopImmediatePropagation();
		if (event.type !== 'change') {
			return;
		}
		const selector = target as HTMLInputElement;
		const changed = this.#boxesOf(selector).filter((box) => box.checked !== selector.checked);
		for (const box of changed) {
			box.checked = selector.checked;
			this.#edited(box);
		}
		for (const type of changed.length > 0 ? ['input', 'change'] : []) {
			changed[0].dispatchEvent(new Event(type, { bubbles: true }));
		}
		this.sync();
	}
}
