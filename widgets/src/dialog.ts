/*
 * The dialog of antilia-widgets in the browser (#229): Bails' own module, with no code of Advanced Widgets.
 *
 * The server writes the dialog's element, `[data-antilia-dialog]`, whose value counts its openings, and, while it is
 * open, inside it the markup Advanced Widgets' style sheets draw: the backdrop, `.modal-dialog-overlay`; the dialog,
 * `.modal-dialog`, a `dialog` that is `aria-modal`, with the classes of its size and of what its header does; and its
 * content, the template's body. Its attributes say what the browser does: `data-close-on-escape`,
 * `data-close-on-click`, `data-trap-focus`, `data-width` and `data-close-label`; and `data-bails-on-close` is the URL
 * of the event `close`, whose answer writes it closed. Without this module the dialog shows as the server rendered it,
 * and its forms and links work as anywhere.
 *
 * This module does what only the browser can:
 *
 * - a dialog that opens takes the focus, on its first field, when it keeps it; the dialog on top keeps it: Tab and
 *   Shift+Tab go round its elements, and the focus that leaves it comes back. As it closes, by the user or by the
 *   server, the focus goes back to the element that had it when the dialog opened;
 * - Escape, the dialog's cross, `.modal-dialog-close`, an element of it with `data-modal-close`, and a click on the
 *   backdrop, when the dialog says so, close the dialog on top at once and send `close`. The server that refuses it
 *   leaves the dialog as it rendered it: it shows again, with the focus in it. Escape that an element in the dialog
 *   took, as a menu's to close its submenu, does not close it;
 * - dragging its header moves the dialog, inside the window, and a double click on it folds the dialog to its header;
 * - it sets the dialog's width, a length checked against a strict pattern, titles a cross without one with the text of
 *   `data-close-label`, and names the dialog by its title, `.modal-dialog-title`, when the server named it by nothing;
 * - an update of the dialog, which writes it as the server renders it, keeps where it was moved, whether it is folded,
 *   and the focus; a new opening, which counts one more, starts it anew.
 *
 * It writes no markup and no text: it sets attributes and classes of the server's elements, and the dialog's position
 * and width through the CSSOM.
 */

/** The attribute of the dialog's element: how many times it was opened. */
const HOST = 'data-antilia-dialog';

/** The attributes of the dialog's element that say what the browser does. */
const ESCAPE = 'data-close-on-escape';
const BACKDROP = 'data-close-on-click';
const TRAP = 'data-trap-focus';
const WIDTH = 'data-width';
const CLOSE_LABEL = 'data-close-label';

/** The attribute of an element of the dialog that closes it, as its cross does. */
const CLOSER = 'data-modal-close';

/** The event the dialog's element sends to be closed. */
const CLOSE = 'close';

/** The classes of the parts this module reads and sets, Advanced Widgets' own. */
const OVERLAY = 'modal-dialog-overlay';
const DIALOG = 'modal-dialog';
const HEADER = 'modal-dialog-header';
const TITLE = 'modal-dialog-title';
const CROSS = 'modal-dialog-close';
const DRAGGABLE = 'modal-dialog-draggable';
const DRAGGING = 'modal-dialog-dragging';
const FOLDABLE = 'modal-dialog-foldable';
const FOLDED = 'modal-dialog-folded';
const TRAPPING = 'modal-dialog-trap';

/** The widths the dialog takes: a number and a unit of these, nothing else. */
const LENGTH = /^\d{1,5}(?:\.\d{1,4})?(?:px|%|rem|em|vw|ch)$/;

/** The elements that may take the focus, those disabled or out of the tab order left out after. */
const FOCUSABLE = [
	'a[href]',
	'area[href]',
	'button',
	'input:not([type="hidden"])',
	'select',
	'textarea',
	'iframe',
	'summary',
	'[tabindex]',
	'[contenteditable]:not([contenteditable="false"])'
].join(', ');

/** The elements a user types into or chooses in: the dialog's focus goes to its first. */
const FIELD = 'input, select, textarea, [contenteditable]';

/** The elements of a header a press on which neither drags the dialog nor folds it. */
const INTERACTIVE = 'a[href], button, input, select, textarea, label, summary, [contenteditable]';

/** What this module keeps of an open dialog, across the updates that write it again. */
interface Memory {
	/** The opening it is of: the value of the dialog's element. */
	opened: string;
	/** The element that had the focus when it opened, which gets it back as it closes. */
	opener: HTMLElement | null;
	/** Its id, to find it again when an update replaced it. */
	openerId: string;
	/** The last element of the dialog that had the focus, which gets it back after the focus left. */
	inside: HTMLElement | null;
	/** Where it was moved to, as the CSS of `left` and `top`; empty where it was not. */
	left: string;
	top: string;
	/** Whether it is folded; `null` until it was folded or unfolded. */
	folded: boolean | null;
	/** Whether it is being dragged. */
	dragging: boolean;
	/** The id it gave its title, when the server named the dialog by nothing. */
	titleId: string;
	/** Whether it was closed in the browser, and the server's answer is not in yet. */
	closing: boolean;
	/** The element of it that had the focus when it was closed, which gets it back when the server refuses that. */
	back: HTMLElement | null;
	/** The `close` events on their way, and whether one of them was refused. */
	pending: number;
	refused: boolean;
}

/** An Ajax call, as the client's topics give it: its event and its element. */
interface Call {
	e: string;
	element: Element;
}

/** What this module keeps of the open dialogs, by the id of their elements, or by the elements without one. */
const memories = new Map<string | HTMLElement, Memory>();

/** The watchers of the dialogs' elements. */
const observers = new WeakMap<HTMLElement, MutationObserver>();

/** The `close` events the server took. */
const taken = new WeakSet<object>();

/** How many titles were given an id. */
let titles = 0;

/** The element a press of the pointer began on, for a click on the backdrop. */
let pressed: EventTarget | null = null;

/** The drag on its way: its dialog's element, the pointer and where it is. */
let drag: { host: HTMLElement; pointer: number; x: number; y: number } | null = null;

/** The key of the memory of `host`. */
function keyOf(host: HTMLElement): string | HTMLElement {
	return host.id || host;
}

/** The dialog's element that holds `node`, the nearest. */
function hostOf(node: EventTarget | null): HTMLElement | null {
	return node instanceof Element ? node.closest<HTMLElement>(`[${HOST}]`) : null;
}

/** The backdrop and the dialog of `host`, while it is open. */
function partsOf(host: HTMLElement): { overlay: HTMLElement; dialog: HTMLElement } | null {
	const overlay = host.querySelector<HTMLElement>(`:scope > .${OVERLAY}`);
	const dialog = overlay?.querySelector<HTMLElement>(`:scope > .${DIALOG}`);
	return overlay && dialog ? { overlay, dialog } : null;
}

/** The dialog's element of `dialog`, a `.modal-dialog`. */
function hostOfDialog(dialog: Element | null): HTMLElement | null {
	const host = dialog?.parentElement?.parentElement;
	return host?.hasAttribute(HOST) && partsOf(host)?.dialog === dialog ? host : null;
}

/** The part `selector` of `dialog` that holds `node`: one of its own, not of a dialog inside it. */
function ownPart(dialog: HTMLElement, node: EventTarget | null, selector: string): HTMLElement | null {
	const part = node instanceof Element ? node.closest<HTMLElement>(selector) : null;
	return part && part.closest(`.${DIALOG}`) === dialog ? part : null;
}

/** The header of `dialog`. */
function headerOf(dialog: HTMLElement): HTMLElement | null {
	const headers = Array.from(dialog.querySelectorAll<HTMLElement>(`.${HEADER}`));
	return headers.find((header) => header.closest(`.${DIALOG}`) === dialog) ?? null;
}

/** Whether `host` is open and shown: not closed in the browser while its answer comes. */
function shown(host: HTMLElement): boolean {
	const parts = partsOf(host);
	return !!parts && !parts.overlay.hidden;
}

/** The dialog on top: the last shown in the page, which is over the others, those before it and those around it. */
function top(): HTMLElement | null {
	const hosts = Array.from(document.querySelectorAll<HTMLElement>(`[${HOST}]`)).filter(shown);
	return hosts.at(-1) ?? null;
}

/** The elements of `dialog` that take the focus with Tab, in their order. */
function focusables(dialog: HTMLElement): HTMLElement[] {
	return Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
		(element) =>
			element.tabIndex >= 0 &&
			!(element as HTMLElement & { disabled?: boolean }).disabled &&
			!element.closest('[hidden], [inert]') &&
			element.closest(`.${DIALOG}`) === dialog &&
			element.getClientRects().length > 0
	);
}

/** Focuses `dialog` itself, which can take the focus then. */
function focusDialog(dialog: HTMLElement): void {
	if (!dialog.hasAttribute('tabindex')) {
		dialog.setAttribute('tabindex', '-1');
	}
	dialog.focus();
}

/** Focuses the first field of `dialog`, else its first element but its cross, else its first, else the dialog. */
function focusFirst(dialog: HTMLElement): void {
	const elements = focusables(dialog);
	const first =
		elements.find((element) => element.matches(FIELD)) ??
		elements.find((element) => !element.classList.contains(CROSS)) ??
		elements[0];
	if (first) {
		first.focus();
	} else {
		focusDialog(dialog);
	}
}

/** Whether the focus is nowhere, or in `host`. */
function lost(host: HTMLElement): boolean {
	const active = document.activeElement;
	return !active || active === document.body || !active.isConnected || host.contains(active);
}

/** Gives the focus back to the element that had it when the dialog of `memory` opened, else to the dialog on top. */
function giveBack(memory: Memory): void {
	const opener = memory.opener?.isConnected
		? memory.opener
		: memory.openerId
			? document.getElementById(memory.openerId)
			: null;
	if (opener instanceof HTMLElement && opener.getClientRects().length > 0 && !opener.closest('[hidden], [inert]')) {
		opener.focus();
		return;
	}
	const host = top();
	const parts = host && partsOf(host);
	if (parts) {
		focusFirst(parts.dialog);
	}
}

/** Sets `name` of `element` to `value`, or takes it away for `null`, when it is not so already. */
function set(element: Element, name: string, value: string | null): void {
	if (value === null) {
		if (element.hasAttribute(name)) {
			element.removeAttribute(name);
		}
	} else if (element.getAttribute(name) !== value) {
		element.setAttribute(name, value);
	}
}

/** Sets the property `name` of `element`'s style to `value`, or takes it away for an empty one, through the CSSOM. */
function style(element: HTMLElement, name: string, value: string): void {
	if (element.style.getPropertyValue(name) === value) {
		return;
	}
	if (value) {
		element.style.setProperty(name, value);
	} else {
		element.style.removeProperty(name);
	}
}

/** Gives `element` the class `name` when `on`, and takes it away otherwise, when it is not so already. */
function toggle(element: Element, name: string, on: boolean): void {
	if (element.classList.contains(name) !== on) {
		element.classList.toggle(name, on);
	}
}

/** Marks the dialog on top that keeps the focus, and no other. */
function mark(): void {
	const above = top();
	for (const host of document.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
		const parts = partsOf(host);
		if (parts) {
			toggle(parts.dialog, TRAPPING, host === above && host.hasAttribute(TRAP));
			observers.get(host)?.takeRecords();
		}
	}
}

/**
 * Writes again on the open dialog `host` what this module set and an update wrote as the server renders it: whether
 * it is shown, where it was moved, its width, whether it is folded or dragged, its cross's title and its name. It
 * changes only what differs, so it may run after any change.
 */
function restore(host: HTMLElement): void {
	const memory = memories.get(keyOf(host));
	const parts = partsOf(host);
	if (!memory || !parts) {
		return;
	}
	const { overlay, dialog } = parts;
	set(overlay, 'hidden', memory.closing ? '' : null);
	style(dialog, 'left', memory.left);
	style(dialog, 'top', memory.top);
	const width = host.getAttribute(WIDTH) ?? '';
	style(dialog, 'width', LENGTH.test(width) ? width : '');
	toggle(dialog, DRAGGING, memory.dragging);
	toggle(dialog, FOLDED, memory.folded === true);
	if (memory.folded !== null) {
		const header = headerOf(dialog);
		if (header) {
			set(header, 'aria-expanded', String(!memory.folded));
		}
	}
	const label = host.getAttribute(CLOSE_LABEL);
	if (label) {
		for (const cross of dialog.querySelectorAll<HTMLElement>(`.${CROSS}`)) {
			if (cross.closest(`.${DIALOG}`) === dialog && !cross.hasAttribute('title')) {
				cross.setAttribute('title', label);
				if (!cross.hasAttribute('aria-label')) {
					cross.setAttribute('aria-label', label);
				}
			}
		}
	}
	if (!dialog.hasAttribute('aria-labelledby') && !dialog.hasAttribute('aria-label')) {
		const title = Array.from(dialog.querySelectorAll<HTMLElement>(`.${TITLE}`)).find(
			(element) => element.closest(`.${DIALOG}`) === dialog
		);
		if (title) {
			if (!title.id) {
				memory.titleId ||= `antilia-dialog-title-${++titles}`;
				title.id = memory.titleId;
			}
			dialog.setAttribute('aria-labelledby', title.id);
		}
	}
	// What it changed is its own.
	observers.get(host)?.takeRecords();
}

/**
 * Brings what this module keeps of `host` in line with what the page shows: a dialog that opened, or opened anew,
 * starts, with the focus; one open stays as the user left it; one that closed gives the focus back.
 */
function sync(host: HTMLElement): void {
	const key = keyOf(host);
	const memory = memories.get(key);
	const parts = partsOf(host);
	if (!parts) {
		if (memory) {
			memories.delete(key);
			if (lost(host)) {
				giveBack(memory);
			}
		}
		mark();
		return;
	}
	const opened = host.getAttribute(HOST) ?? '';
	if (memory && memory.opened === opened) {
		restore(host);
		mark();
		return;
	}
	// Opened, or opened anew: what had the focus outside it gets it back as it closes.
	const active = document.activeElement;
	const outside = active instanceof HTMLElement && active !== document.body && !host.contains(active);
	const opener = outside ? active : (memory?.opener ?? null);
	memories.set(key, {
		opened,
		opener,
		openerId: outside ? active.id : (memory?.openerId ?? ''),
		inside: null,
		left: '',
		top: '',
		folded: null,
		dragging: false,
		titleId: memory?.titleId ?? '',
		closing: false,
		back: null,
		pending: memory?.pending ?? 0,
		refused: false
	});
	restore(host);
	mark();
	if (host.hasAttribute(TRAP) && host === top()) {
		focusFirst(parts.dialog);
	}
}

/** The user asks to close the dialog `host`: it hides at once, gives the focus back, and sends `close`. */
function requestClose(host: HTMLElement): void {
	const memory = memories.get(keyOf(host));
	const parts = partsOf(host);
	if (!memory || !parts || memory.closing) {
		return;
	}
	// Its own event, never one of a dialog around it: a disabled dialog has none.
	if (!host.hasAttribute(`data-bails-on-${CLOSE}`) || !window.Bails?.fire(host, CLOSE)) {
		return;
	}
	const active = document.activeElement;
	memory.back = active instanceof HTMLElement && parts.dialog.contains(active) ? active : null;
	memory.closing = true;
	memory.pending += 1;
	endDrag();
	restore(host);
	mark();
	giveBack(memory);
}

/** A `close` the server took. */
function taking(_event: unknown, call: Call): void {
	if (call?.e === CLOSE && call.element instanceof HTMLElement && call.element.hasAttribute(HOST)) {
		taken.add(call);
	}
}

/** A `close` is over: when none other is on its way and one was refused, the dialog shows again, as it was. */
function done(_event: unknown, call: Call): void {
	if (call?.e !== CLOSE || !(call.element instanceof HTMLElement) || !call.element.hasAttribute(HOST)) {
		return;
	}
	const host = call.element;
	const memory = memories.get(keyOf(host));
	if (!memory) {
		return;
	}
	memory.pending = Math.max(0, memory.pending - 1);
	if (!taken.has(call)) {
		memory.refused = true;
	}
	if (memory.pending > 0 || !memory.refused) {
		return;
	}
	memory.refused = false;
	const parts = partsOf(host);
	if (!memory.closing || !parts || !host.isConnected) {
		return;
	}
	memory.closing = false;
	restore(host);
	mark();
	if (memory.back?.isConnected && parts.dialog.contains(memory.back)) {
		memory.back.focus();
	} else {
		focusFirst(parts.dialog);
	}
}

/** Moves the dialog of `host` by `x` and `y` pixels, so it stays in the window, its header at least. */
function moveBy(host: HTMLElement, x: number, y: number): void {
	const memory = memories.get(keyOf(host));
	const parts = partsOf(host);
	if (!memory || !parts) {
		return;
	}
	const { dialog } = parts;
	const box = dialog.getBoundingClientRect();
	const header = headerOf(dialog);
	const kept = header ? header.getBoundingClientRect().bottom - box.top : box.height;
	const view = document.documentElement;
	const within = (value: number, most: number): number => Math.min(Math.max(value, 0), Math.max(0, most));
	const left = within(box.left + x, view.clientWidth - box.width);
	const top = within(box.top + y, view.clientHeight - kept);
	// `left` and `top` are of the box the dialog is placed in, without its margins.
	const around = dialog.offsetParent?.getBoundingClientRect() ?? { left: 0, top: 0 };
	const computed = getComputedStyle(dialog);
	memory.left = `${left - around.left - (parseFloat(computed.marginLeft) || 0)}px`;
	memory.top = `${top - around.top - (parseFloat(computed.marginTop) || 0)}px`;
	restore(host);
}

/** Ends the drag on its way. */
function endDrag(): void {
	if (!drag) {
		return;
	}
	const { host } = drag;
	drag = null;
	const memory = memories.get(keyOf(host));
	if (memory) {
		memory.dragging = false;
		restore(host);
	}
}

/** Starts watching `host` for the updates that write it again. */
function start(host: HTMLElement): void {
	if (!observers.has(host)) {
		const observer = new MutationObserver(() => sync(host));
		observer.observe(host, {
			subtree: true,
			childList: true,
			attributes: true,
			attributeFilter: [
				'hidden',
				'class',
				'style',
				'title',
				'aria-label',
				'aria-labelledby',
				'aria-expanded',
				'id',
				HOST,
				WIDTH
			]
		});
		observers.set(host, observer);
	}
	sync(host);
}

/** Starts the dialogs in `element`, or around it, which an update put into the page. */
function added(element: Element): void {
	const around = hostOf(element);
	if (around) {
		start(around);
	}
	for (const host of element.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
		start(host);
	}
}

/** Stops the dialogs in `element`, which an update takes out of the page; their focus goes back once it is gone. */
function removing(element: Element): void {
	const hosts = element.hasAttribute(HOST)
		? [element as HTMLElement]
		: Array.from(element.querySelectorAll<HTMLElement>(`[${HOST}]`));
	for (const host of hosts) {
		observers.get(host)?.disconnect();
		observers.delete(host);
		// An element written in its place, with its id, starts again with what this module keeps of it.
		queueMicrotask(() => {
			const key = keyOf(host);
			const memory = memories.get(key);
			const again = typeof key === 'string' ? document.getElementById(key) : null;
			if (memory && !again?.hasAttribute(HOST)) {
				memories.delete(key);
				if (lost(host)) {
					giveBack(memory);
				}
				mark();
			}
		});
	}
}

// The keys go to the dialog on top after the elements in it took theirs: a menu's Escape closes its submenu first.
window.addEventListener('keydown', (event) => {
	if (event.defaultPrevented || event.isComposing) {
		return;
	}
	const host = top();
	const parts = host && partsOf(host);
	if (!host || !parts) {
		return;
	}
	const { dialog } = parts;
	const inside = event.target instanceof Node && dialog.contains(event.target);
	if (event.key === 'Escape') {
		if (inside && host.hasAttribute(ESCAPE)) {
			event.preventDefault();
			requestClose(host);
		}
		return;
	}
	if (event.key !== 'Tab' || !host.hasAttribute(TRAP) || event.altKey || event.ctrlKey || event.metaKey) {
		return;
	}
	const elements = focusables(dialog);
	if (elements.length === 0) {
		event.preventDefault();
		focusDialog(dialog);
		return;
	}
	const first = elements[0];
	const last = elements[elements.length - 1];
	const target = event.target;
	if (event.shiftKey ? !inside || target === first || target === dialog : !inside || target === last) {
		event.preventDefault();
		(event.shiftKey ? last : first).focus();
	}
});

// The focus that leaves the dialog on top that keeps it comes back to it.
document.addEventListener('focusin', (event) => {
	const host = top();
	const parts = host && partsOf(host);
	if (!host || !parts) {
		return;
	}
	const memory = memories.get(keyOf(host));
	const target = event.target;
	if (target instanceof HTMLElement && parts.dialog.contains(target)) {
		if (memory) {
			memory.inside = target;
		}
		return;
	}
	if (!host.hasAttribute(TRAP) || !(target instanceof Node) || target === document.body) {
		return;
	}
	if (memory?.inside?.isConnected && parts.dialog.contains(memory.inside) && memory.inside.getClientRects().length > 0) {
		memory.inside.focus();
	} else {
		focusFirst(parts.dialog);
	}
});

document.addEventListener(
	'pointerdown',
	(event) => {
		pressed = event.target;
	},
	true
);

document.addEventListener('click', (event) => {
	const target = event.target;
	// The backdrop of the dialog on top, pressed and released on it, closes it when the dialog says so.
	if (target instanceof HTMLElement && target.classList.contains(OVERLAY)) {
		const host = target.parentElement;
		if (host && host === top() && host.hasAttribute(BACKDROP) && pressed === target) {
			requestClose(host);
		}
		return;
	}
	const closer = target instanceof Element ? target.closest<HTMLElement>(`.${CROSS}, [${CLOSER}]`) : null;
	const host = closer && hostOfDialog(closer.closest(`.${DIALOG}`));
	if (!closer || !host) {
		return;
	}
	event.preventDefault();
	requestClose(host);
});

// Dragging the header of a dialog moves it.
document.addEventListener('pointerdown', (event) => {
	if (event.button !== 0 || drag) {
		return;
	}
	const dialog = event.target instanceof Element ? event.target.closest<HTMLElement>(`.${DIALOG}`) : null;
	const host = hostOfDialog(dialog);
	const header = dialog && ownPart(dialog, event.target, `.${HEADER}`);
	if (!dialog || !host || !header || !dialog.classList.contains(DRAGGABLE)) {
		return;
	}
	if (event.target instanceof Element && event.target.closest(INTERACTIVE)) {
		return;
	}
	const memory = memories.get(keyOf(host));
	if (!memory || memory.closing) {
		return;
	}
	header.setPointerCapture?.(event.pointerId);
	drag = { host, pointer: event.pointerId, x: event.clientX, y: event.clientY };
	memory.dragging = true;
	restore(host);
});

document.addEventListener('pointermove', (event) => {
	if (!drag || event.pointerId !== drag.pointer) {
		return;
	}
	const x = event.clientX - drag.x;
	const y = event.clientY - drag.y;
	drag.x = event.clientX;
	drag.y = event.clientY;
	if (x !== 0 || y !== 0) {
		moveBy(drag.host, x, y);
	}
});

for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) {
	document.addEventListener(type, (event) => {
		if (drag && (event as PointerEvent).pointerId === drag.pointer) {
			endDrag();
		}
	});
}

// A double click on the header of a dialog folds it to its header, and another unfolds it.
document.addEventListener('dblclick', (event) => {
	const dialog = event.target instanceof Element ? event.target.closest<HTMLElement>(`.${DIALOG}`) : null;
	const host = hostOfDialog(dialog);
	if (!dialog || !host || !dialog.classList.contains(FOLDABLE) || !ownPart(dialog, event.target, `.${HEADER}`)) {
		return;
	}
	if (event.target instanceof Element && event.target.closest(INTERACTIVE)) {
		return;
	}
	const memory = memories.get(keyOf(host));
	if (!memory || memory.closing) {
		return;
	}
	memory.folded = !(memory.folded ?? false);
	restore(host);
	// The focus in what folding hides goes to the dialog.
	const active = document.activeElement;
	const hidden = active instanceof HTMLElement && dialog.contains(active) && active.getClientRects().length === 0;
	if (memory.folded && hidden) {
		focusDialog(dialog);
	}
});

// The client is loaded before the widgets' modules; without it, the dialogs show as the server rendered them.
const client = window.Bails;
if (client) {
	const { Topic } = client.Event;
	client.Event.subscribe(Topic.AJAX_CALL_SUCCESS, taking);
	client.Event.subscribe(Topic.AJAX_CALL_DONE, done);
	client.onNodeAdded(added);
	client.onNodeRemoving(removing);
}
for (const host of document.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
	start(host);
}
