/*
 * The copy buttons of antilia-widgets in the browser (#229): Bails' own module, with no code of Advanced Widgets.
 *
 * The server writes each copy button as the template's element, usually a <button>, with:
 *
 * - `data-antilia-copy`, the text to copy, read as the element is clicked, never before;
 * - `data-antilia-copy-on="dblclick"` when a double click copies it, else a click does;
 * - `data-antilia-copied`, what screen readers read once the text is copied, in the page's language;
 * - `data-antilia-host-class`, the look's classes the element takes while it shows its check mark;
 * - as its last child, a <template> of the check mark, hidden from screen readers, and of the status, a
 *   `role="status"` that reads the text copied, each with the look's classes.
 *
 * This module listens to the document's clicks and double clicks, so an element an Ajax answer brings copies with
 * nothing started for it. It copies with `navigator.clipboard`, or, where the page is not served securely or the
 * browser refuses, through a hidden <textarea> and `document.execCommand('copy')`; then it shows a copy of the check
 * mark in the element for a second and a half, where Bails' style sheet draws it in place of the label, and puts the
 * text of `data-antilia-copied` into the page's one status, which it adds to the <body> from the first button's
 * template as it starts, so that the first copy is heard too. It writes no markup and no text as markup: it clones
 * the server's template and sets texts with `textContent`.
 */

/** The attribute of a copy button, whose value is the text to copy. */
const COPY = 'data-antilia-copy';

/** The attribute that names the event that copies, when it is not a click. */
const ON = 'data-antilia-copy-on';

/** The attribute of what screen readers read once the text is copied. */
const COPIED = 'data-antilia-copied';

/** The attribute of the classes the button takes while it shows its check mark. */
const HOST_CLASS = 'data-antilia-host-class';

/** The class of the check mark, Advanced Widgets' own. */
const MARK = 'antilia-clipboard-copied';

/** The class of the <textarea> the text is copied from where `navigator.clipboard` cannot write it. */
const BUFFER = 'antilia-clipboard-buffer';

/** The id of the page's one status. */
const STATUS = 'antilia-clipboard-status';

/** How long the check mark shows, in milliseconds. */
const SHOWN = 1500;

/** What a button shows: its check mark, the classes it took for it, and the timer that takes them away. */
interface Shown {
	mark: Element;
	added: string[];
	timer: number;
}

const shown = new WeakMap<HTMLElement, Shown>();

/** The part of `button`'s template that `selector` finds, copied; `null` when it has none. */
function copyOf(button: Element, selector: string): Element | null {
	const template = button.querySelector<HTMLTemplateElement>(':scope > template');
	const part = template?.content.querySelector(selector)?.cloneNode(true);
	return part instanceof Element ? part : null;
}

/** The page's status, added from `button`'s template when the page has none yet. */
function status(button: Element): HTMLElement | null {
	const found = document.getElementById(STATUS);
	if (found) {
		return found;
	}
	const made = copyOf(button, '[role="status"]');
	if (!(made instanceof HTMLElement) || !document.body) {
		return null;
	}
	made.id = STATUS;
	document.body.append(made);
	return made;
}

/** Adds the page's status from the first copy button in `root`, if any. */
function start(root: ParentNode | Element): void {
	const button = root instanceof Element && root.matches(`[${COPY}]`) ? root : root.querySelector(`[${COPY}]`);
	if (button) {
		status(button);
	}
}

/** Puts `text` into a hidden <textarea> and copies it from there; gives the focus back to `button`. */
function copyThroughBuffer(text: string, button: HTMLElement): void {
	const before = document.activeElement;
	const buffer = document.createElement('textarea');
	buffer.className = BUFFER;
	buffer.value = text;
	buffer.readOnly = true;
	buffer.tabIndex = -1;
	buffer.setAttribute('aria-hidden', 'true');
	document.body.append(buffer);
	try {
		buffer.select();
		if (!document.execCommand('copy')) {
			throw new Error('the browser copies nothing');
		}
	} finally {
		buffer.remove();
		button.focus({ preventScroll: true });
		if (document.activeElement !== button && before instanceof HTMLElement) {
			before.focus({ preventScroll: true });
		}
	}
}

/** Copies `text`: with `navigator.clipboard` where the browser has it and lets it write, else through a buffer. */
async function write(text: string, button: HTMLElement): Promise<void> {
	const clipboard: Clipboard | undefined = navigator.clipboard;
	if (clipboard && typeof clipboard.writeText === 'function') {
		try {
			await clipboard.writeText(text);
			return;
		} catch {
			// Refused, as a page that is not in focus is: the buffer may still copy it.
		}
	}
	copyThroughBuffer(text, button);
}

/** Shows the check mark in `button` for a while, with the look's classes; a second copy starts the while again. */
function showMark(button: HTMLElement): void {
	const before = shown.get(button);
	if (before) {
		window.clearTimeout(before.timer);
		before.mark.remove();
		button.classList.remove(...before.added);
	}
	const mark = copyOf(button, `.${MARK}`);
	if (!mark) {
		return;
	}
	const classes = (button.getAttribute(HOST_CLASS) ?? '').split(/\s+/).filter((name) => name !== '');
	const added = classes.filter((name) => !button.classList.contains(name));
	button.classList.add(...added);
	button.append(mark);
	const timer = window.setTimeout(() => {
		mark.remove();
		button.classList.remove(...added);
		shown.delete(button);
	}, SHOWN);
	shown.set(button, { mark, added, timer });
}

/** Copies the text of `button`, then shows its mark and tells screen readers. */
async function copy(button: HTMLElement): Promise<void> {
	const text = button.getAttribute(COPY) ?? '';
	try {
		await write(text, button);
	} catch (problem) {
		console.error('antilia-widgets: the text could not be copied', problem);
		return;
	}
	showMark(button);
	const region = status(button);
	if (region) {
		region.textContent = button.getAttribute(COPIED) ?? '';
	}
}

/** A click or a double click: copies when it is the event of the copy button it is in. */
function onEvent(event: MouseEvent): void {
	const target = event.target;
	const button = target instanceof Element ? target.closest<HTMLElement>(`[${COPY}]`) : null;
	if (!button || (button.getAttribute(ON) ?? 'click') !== event.type) {
		return;
	}
	if (event.type === 'dblclick') {
		window.getSelection()?.removeAllRanges();
	}
	void copy(button);
}

document.addEventListener('click', onEvent);
document.addEventListener('dblclick', onEvent);

// The client is loaded before the widgets' modules; a page without it still copies.
window.Bails?.onNodeAdded(start);
start(document);
