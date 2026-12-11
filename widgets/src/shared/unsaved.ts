/*
 * Changes not saved in a part of the page (#685), with the rules of Advanced Widgets' `data-modified`: on the part, or
 * on an element in it, "" or "true" says there are changes and "false" none; what an element marked "false" holds,
 * its fields and its marks, does not count, but what is in an element marked "auto" in it. Else a part has changes
 * when a field in it holds another value than the one the page was written with. The page asks before it is left
 * while a part a module guards has changes.
 */

/** The attribute by which the page says whether a part, or an element in it, has changes. */
export const MODIFIED_ATTRIBUTE = 'data-modified';

/** The fields whose values the user changes. */
const FIELDS = 'input, textarea, select';

/** The inputs whose value is no field's value the user types. */
const UNVALUED = new Set(['button', 'submit', 'reset', 'image', 'hidden', 'file']);

/** How long after a form is sent the page may be left without a question, as the browser goes to the answer. */
const SENDING_MS = 1000;

/** Whether `element` says it has changes: its attribute empty or "true". */
function says(element: Element): boolean {
	const value = element.getAttribute(MODIFIED_ATTRIBUTE);
	return value === '' || value === 'true';
}

/** Whether what is at `node` counts in `part`: the nearest "false" or "auto" from it up to `part` decides; none counts. */
function counts(node: Element | null, part: Element): boolean {
	for (let at = node; at !== null; at = at.parentElement) {
		const value = at.getAttribute(MODIFIED_ATTRIBUTE);
		if (value === 'false' || value === 'auto') {
			return value === 'auto';
		}
		if (at === part) {
			break;
		}
	}
	return true;
}

/** Whether the user changed `field`: its value is not the one the page was written with. */
function edited(field: Element): boolean {
	if (field instanceof HTMLInputElement) {
		if (field.type === 'checkbox' || field.type === 'radio') {
			return field.checked !== field.defaultChecked;
		}
		return !UNVALUED.has(field.type) && field.value !== field.defaultValue;
	}
	if (field instanceof HTMLTextAreaElement) {
		return field.value !== field.defaultValue;
	}
	if (field instanceof HTMLSelectElement) {
		const options = Array.from(field.options);
		if (!field.multiple && !options.some((option) => option.defaultSelected)) {
			return field.selectedIndex > 0;
		}
		return options.some((option) => option.selected !== option.defaultSelected);
	}
	return false;
}

/** Whether `part` has changes not saved. */
export function modifiedIn(part: Element): boolean {
	if (says(part)) {
		return true;
	}
	for (const mark of Array.from(part.querySelectorAll(`[${MODIFIED_ATTRIBUTE}]`))) {
		if (says(mark) && counts(mark.parentElement, part)) {
			return true;
		}
	}
	return Array.from(part.querySelectorAll(FIELDS)).some((field) => counts(field, part) && edited(field));
}

/** Asks before the page is left while `modified` says so, but as a form the page sends by the browser leaves it. */
export function guardPage(modified: () => boolean): void {
	let sent: Event | null = null;
	let sentAt = 0;
	document.addEventListener(
		'submit',
		(event) => {
			sent = event;
			sentAt = performance.now();
		},
		true
	);
	window.addEventListener('beforeunload', (event) => {
		const sending = sent !== null && !sent.defaultPrevented && performance.now() - sentAt < SENDING_MS;
		if (!sending && modified()) {
			event.preventDefault();
			event.returnValue = '';
		}
	});
}
