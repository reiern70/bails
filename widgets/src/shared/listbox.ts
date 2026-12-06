/*
 * What the widgets' own modules that open a list share (#229): the drop-down's, and the auto-complete's after it. It is
 * no module of its own: the build puts what a module imports of it into that module, which stands alone still, so the
 * page loads no other file. Each module that imports it has its own copy, with its own state.
 *
 * It writes no markup: it sets attributes, classes and the CSSOM, text with textContent, and copies the parts of a
 * template the server wrote.
 */

/** The attribute of the wrapper that holds the classes the look gives the active option. */
const ACTIVE_CLASS = 'data-active-class';

/** The pixels kept between the list and the window's edges. */
const MARGIN = 8;

/** The pixels between the field and its list. */
const GAP = 4;

/** The class of a chip. */
export const CHIP = 'antilia-chip';

/** The class of the text of a chip. */
export const CHIP_TEXT = 'antilia-chip-text';

/** The class of a chip's x. */
export const CHIP_REMOVE = 'antilia-chip-remove';

/** The class of the chip of the chosen ones the field shows no chip of. */
export const CHIP_MORE = 'antilia-chip-more';

/** The options PageUp and PageDown move by. */
export const PAGE = 10;

/** Sets `name` to `value`, or removes it for null, unless it is so already. */
export function set(element: Element, name: string, value: string | null): void {
	if (value === null) {
		if (element.hasAttribute(name)) {
			element.removeAttribute(name);
		}
	} else if (element.getAttribute(name) !== value) {
		element.setAttribute(name, value);
	}
}

/** Sets or removes the CSSOM property `name` of `element`, unless it is so already. */
export function style(element: HTMLElement, name: string, value: string | null): void {
	if (value === null) {
		if (element.style.getPropertyValue(name) !== '') {
			element.style.removeProperty(name);
		}
	} else if (element.style.getPropertyValue(name) !== value) {
		element.style.setProperty(name, value);
	}
	if (element.style.length === 0 && element.hasAttribute('style')) {
		element.removeAttribute('style');
	}
}

function toggleClasses(element: Element, classes: string[], on: boolean): void {
	for (const name of classes) {
		if (element.classList.contains(name) !== on) {
			element.classList.toggle(name, on);
		}
	}
}

/** Text folded for a search: no case, no accents. */
export function fold(text: string): string {
	return text.normalize('NFD').replace(/\p{M}/gu, '').toLocaleLowerCase();
}

/** `text` with `{0}` in it standing for `value`. */
export function fill(text: string, value: string): string {
	return text.replace('{0}', () => value);
}

/** A copy of the part at `at` of `template`. */
export function copied(template: HTMLTemplateElement | null, at: number): HTMLElement | null {
	const part = template?.content.children[at];
	return part instanceof HTMLElement ? (document.importNode(part, true) as HTMLElement) : null;
}

/** Writes `label` into the copy of a chip, and the label of its x, `remove` with `{0}` standing for it. */
export function chipped(chip: HTMLElement, label: string, remove: string): void {
	const text = chip.querySelector(`.${CHIP_TEXT}`);
	if (text) {
		text.textContent = label;
	}
	const x = chip.querySelector(`.${CHIP_REMOVE}`);
	if (x) {
		x.setAttribute('aria-label', fill(remove, label));
		x.setAttribute('title', fill(remove, label));
	}
}

/**
 * Gives `elements` the name of `labels`, the labels of the field in `host`: by their ids when they all have one and
 * none holds the field, else by their own text, without the field's.
 */
export function named(labels: HTMLLabelElement[], host: HTMLElement, elements: Element[]): void {
	if (labels.length === 0) {
		return;
	}
	if (labels.every((label) => label.id !== '' && !label.contains(host))) {
		const ids = labels.map((label) => label.id).join(' ');
		for (const element of elements) {
			set(element, 'aria-labelledby', ids);
			set(element, 'aria-label', null);
		}
		return;
	}
	const text = labels
		.map((label) => ownText(label, host))
		.filter((text) => text !== '')
		.join(' ');
	for (const element of elements) {
		if (!element.hasAttribute('aria-labelledby') && text !== '') {
			set(element, 'aria-label', text);
		}
	}
}

/** The text of `label` outside `host`, its spaces folded. */
function ownText(label: HTMLLabelElement, host: HTMLElement): string {
	const walker = document.createTreeWalker(label, NodeFilter.SHOW_TEXT);
	const texts: string[] = [];
	for (let node = walker.nextNode(); node; node = walker.nextNode()) {
		if (!host.contains(node)) {
			texts.push(node.textContent ?? '');
		}
	}
	return texts.join('').replace(/\s+/g, ' ').trim();
}

/** Places the open `menu` under `field`, or above it where there is more room, inside the window; `list` scrolls. */
export function place(field: Element, menu: HTMLElement, list: HTMLElement): void {
	const button = field.getBoundingClientRect();
	style(menu, 'min-width', `${button.width}px`);
	style(list, 'max-height', null);
	let box = menu.getBoundingClientRect();
	const below = window.innerHeight - button.bottom - GAP - MARGIN;
	const above = button.top - GAP - MARGIN;
	const up = box.height > below && above > below;
	const room = up ? above : below;
	if (box.height > room && list.clientHeight > 0) {
		style(list, 'max-height', `${Math.max(list.clientHeight - (box.height - room), 0)}px`);
		box = menu.getBoundingClientRect();
	}
	const top = up ? button.top - GAP - box.height : button.bottom + GAP;
	const left = Math.max(MARGIN, Math.min(button.left, window.innerWidth - MARGIN - box.width));
	style(menu, 'left', `${left}px`);
	style(menu, 'top', `${top}px`);
}

/**
 * Shows `menu` in the top layer and places it at `field`, or hides it and takes away its place: `menu` is the list's
 * box, hidden and a popover as the server writes it, and `list` the part of it that scrolls.
 */
export function shown(field: Element, menu: HTMLElement, list: HTMLElement, open: boolean): void {
	if (open) {
		if (menu.hidden) {
			menu.hidden = false;
		}
		if (menu.hasAttribute('popover') && !menu.matches(':popover-open')) {
			menu.showPopover();
		}
		place(field, menu, list);
		return;
	}
	if (menu.hasAttribute('popover') && menu.matches(':popover-open')) {
		menu.hidePopover();
	}
	if (!menu.hidden) {
		menu.hidden = true;
	}
	for (const name of ['min-width', 'left', 'top']) {
		style(menu, name, null);
	}
	style(list, 'max-height', null);
}

/** Gives the active option of `items`, if any, the classes the look of the widget in `host` gives it. */
export function marked(host: HTMLElement, items: HTMLElement[], active: HTMLElement | null): void {
	const classes = (host.getAttribute(ACTIVE_CLASS) ?? '').split(/\s+/).filter((name) => name !== '');
	for (const each of items) {
		toggleClasses(each, classes, each === active);
	}
}

/**
 * Where the active one of `count` options goes from `at`, -1 for none, by `by` options, or to the first or the last:
 * -1 when there are none.
 */
export function stepped(count: number, at: number, by: number | 'first' | 'last'): number {
	if (count === 0) {
		return -1;
	}
	if (by === 'first') {
		return 0;
	}
	if (by === 'last') {
		return count - 1;
	}
	if (at < 0) {
		return by > 0 ? 0 : count - 1;
	}
	return Math.max(0, Math.min(count - 1, at + by));
}

/** Whether the key types a character, with no key that makes it a shortcut. */
export function printable(event: KeyboardEvent): boolean {
	return event.key.length === 1 && event.key !== ' ' && !event.ctrlKey && !event.metaKey && !event.altKey;
}

/** Sends the input and change events of `field`, as the browser does when the user changes it. */
export function changed(field: Element): void {
	field.dispatchEvent(new Event('input', { bubbles: true }));
	field.dispatchEvent(new Event('change', { bubbles: true }));
}

/** What a module keeps of the changes of a widget: the values the server last took, and those on their way. */
export interface Changes {
	/** The values the server last took. */
	accepted: string[];
	/** The calls of its changes on their way. */
	pending: number;
	/** Whether one of them was refused. */
	refused: boolean;
}

/** What a module tells of its widgets, so that this file starts and follows them. */
export interface Kind {
	/** The attribute of a widget's wrapper. */
	host: string;
	/** The attributes an update may change that the module sets or reads. */
	watched: string[];
	/** Shows the widget as the module keeps it. */
	restore(host: HTMLElement): void;
	/** An update changed the widget where `records` say, before it is shown again. */
	updated(host: HTMLElement, records: MutationRecord[]): void;
	/** The key the module keeps the widget by: its id, or itself without one. */
	keyOf(host: HTMLElement): string | HTMLElement;
	/** Whether the module keeps the widget of `key` open. */
	isOpen(key: string | HTMLElement): boolean;
	/** The module forgets the widget of `key`. */
	forget(key: string | HTMLElement): void;
	/** The widget whose list is open, if any: one at a time. */
	current(): HTMLElement | null;
	/** Makes `host` the widget whose list is open, or none. */
	setCurrent(host: HTMLElement | null): void;
	/** Closes the list of the widget, giving the focus back to its field if `focus`. */
	close(host: HTMLElement, focus: boolean): void;
	/** Places the open list of the widget again. */
	place(host: HTMLElement): void;
	/** What the module keeps of the changes of the widget. */
	changes(host: HTMLElement): Changes;
	/** The values a change of the widget sends, or null when it is none of this module. */
	values(host: HTMLElement): string[] | null;
	/** The server refused a change: the widget shows `accepted`, what it took. */
	refused(host: HTMLElement, accepted: string[]): void;
}

/** The watchers of the widgets' elements. */
const observers = new WeakMap<HTMLElement, MutationObserver>();

/** Drops what the watcher of `host` saw of the changes just made to it, as the module made them itself. */
export function settled(host: HTMLElement): void {
	observers.get(host)?.takeRecords();
}

/** What the client says of an Ajax call. */
interface Call {
	e: string;
	element: Element;
}

/**
 * Starts the widgets of `kind` in the page and those an update puts into it, and follows them: an update restores what
 * it took away; a press outside the open list closes it, and scrolling or a resize places it again; a change the server
 * refuses leaves the widget as the server last took it.
 */
export function follow(kind: Kind): void {
	const sent = new WeakMap<object, string[]>();
	const taken = new WeakSet<object>();

	const hostOf = (element: Element | null): HTMLElement | null =>
		element?.closest<HTMLElement>(`[${kind.host}]`) ?? null;

	const start = (host: HTMLElement): void => {
		if (!observers.has(host)) {
			const observer = new MutationObserver((records) => {
				kind.updated(host, records);
				kind.restore(host);
			});
			observer.observe(host, {
				subtree: true,
				childList: true,
				characterData: true,
				attributes: true,
				attributeFilter: kind.watched
			});
			observers.set(host, observer);
		}
		kind.changes(host);
		kind.restore(host);
	};

	// A press outside the open list's widget closes it.
	document.addEventListener(
		'pointerdown',
		(event) => {
			const current = kind.current();
			if (current && !(event.target instanceof Node && current.contains(event.target))) {
				kind.close(current, false);
			}
		},
		true
	);

	for (const type of ['scroll', 'resize']) {
		window.addEventListener(
			type,
			() => {
				const current = kind.current();
				if (current && kind.isOpen(kind.keyOf(current))) {
					kind.place(current);
				}
			},
			{ capture: true, passive: true }
		);
	}

	/** The widget whose change the call sends, if any. */
	const changing = (call: Call): HTMLElement | null => {
		if (call?.e !== 'change' || !(call.element instanceof Element)) {
			return null;
		}
		return call.element.hasAttribute(kind.host) ? (call.element as HTMLElement) : hostOf(call.element);
	};

	// The client is loaded before the widgets' modules; without it, the widgets still open and choose, and a form sends
	// their fields.
	const client = window.Bails;
	if (client) {
		const { Topic } = client.Event;
		// A change is sent: what it sends is kept, to be what the server took.
		client.Event.subscribe(Topic.AJAX_CALL_INIT, (_event: unknown, call: Call) => {
			const host = changing(call);
			const values = host && kind.values(host);
			if (host && values) {
				sent.set(call, values);
				kind.changes(host).pending += 1;
			}
		});
		client.Event.subscribe(Topic.AJAX_CALL_SUCCESS, (_event: unknown, call: Call) => {
			if (sent.has(call)) {
				taken.add(call);
			}
		});
		// A change is over: when none other is on its way and one was refused, the widget shows what the server took.
		client.Event.subscribe(Topic.AJAX_CALL_DONE, (_event: unknown, call: Call) => {
			const host = changing(call);
			const kept = sent.get(call);
			if (!host || !kept) {
				return;
			}
			const changes = kind.changes(host);
			changes.pending = Math.max(0, changes.pending - 1);
			if (taken.has(call)) {
				changes.accepted = kept;
			} else {
				changes.refused = true;
			}
			if (changes.pending > 0 || !changes.refused) {
				return;
			}
			changes.refused = false;
			kind.refused(host, changes.accepted);
		});
		// Starts the widgets an update put into the page.
		client.onNodeAdded((element) => {
			const around = hostOf(element);
			if (around) {
				start(around);
			}
			for (const host of element.querySelectorAll<HTMLElement>(`[${kind.host}]`)) {
				start(host);
			}
		});
		// Stops the widgets an update takes out of the page; one written again with its id keeps what the module kept.
		client.onNodeRemoving((element) => {
			const hosts = element.hasAttribute(kind.host)
				? [element as HTMLElement]
				: Array.from(element.querySelectorAll<HTMLElement>(`[${kind.host}]`));
			for (const host of hosts) {
				observers.get(host)?.disconnect();
				observers.delete(host);
				if (kind.current() === host) {
					kind.setCurrent(null);
				}
				queueMicrotask(() => {
					const key = kind.keyOf(host);
					const again = typeof key === 'string' ? document.getElementById(key) : null;
					if (again?.hasAttribute(kind.host)) {
						if (kind.isOpen(key)) {
							kind.setCurrent(again);
						}
					} else {
						kind.forget(key);
					}
				});
			}
		});
	}
	for (const host of document.querySelectorAll<HTMLElement>(`[${kind.host}]`)) {
		start(host);
	}
}
