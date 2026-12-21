/*
 * Elements an answer takes out of the page (#1393), with the focus moved on when one of them held it.
 */

const FOCUSABLE = 'a[href], button, input, select, textarea, summary, [tabindex], [contenteditable]';

/** Where the focus goes once the element that held it left: to what was around it. */
interface Around {
	siblings: Element[];
	parent: Element | null;
}

/**
 * Takes the elements with `ids` out of the page; an id the page lacks is skipped.
 *
 * @param document the page
 * @param ids the markup ids
 * @param removing hears of each element before it leaves
 * @param refocus whether the focus moves on when it was in one of them
 */
export function removeElements(document: Document, ids: unknown[], removing: (element: Element) => void, refocus: boolean): void {
	const leaving: Element[] = [];
	for (const id of ids) {
		const element = typeof id === 'string' && id !== '' ? document.getElementById(id) : null;
		if (element && element !== document.body && element !== document.documentElement && !leaving.includes(element)) {
			leaving.push(element);
		}
	}
	const focused = document.activeElement;
	const holders = leaving.filter((element) => element.contains(focused));
	const outermost = holders.find((element) => holders.every((other) => element.contains(other)));
	const around = outermost && refocus ? aroundOf(outermost) : null;
	for (const element of leaving) {
		if (element.isConnected) {
			removing(element);
			element.remove();
		}
	}
	if (around && (document.activeElement === null || document.activeElement === document.body)) {
		focusAround(document, around);
	}
}

/** The siblings of `element`, those after it first, each way the nearest first, and its parent. */
function aroundOf(element: Element): Around {
	const siblings: Element[] = [];
	for (let next = element.nextElementSibling; next; next = next.nextElementSibling) {
		siblings.push(next);
	}
	for (let previous = element.previousElementSibling; previous; previous = previous.previousElementSibling) {
		siblings.push(previous);
	}
	return { siblings, parent: element.parentElement };
}

/** Focuses the first element that takes the focus in the nearest sibling with one, else the closest one around. */
function focusAround(document: Document, around: Around): void {
	for (const sibling of around.siblings) {
		if (sibling.isConnected && [sibling, ...sibling.querySelectorAll(FOCUSABLE)].some((element) => focuses(document, element))) {
			return;
		}
	}
	for (let parent = around.parent; parent?.isConnected && parent !== document.body; parent = parent.parentElement) {
		if (focuses(document, parent)) {
			return;
		}
	}
	const parent = around.parent;
	if (parent?.isConnected && parent !== document.body) {
		parent.setAttribute('tabindex', '-1');
		focuses(document, parent);
	}
}

/** Whether `element`, one of those that can, took the focus: a disabled or a hidden one does not. */
function focuses(document: Document, element: Element): boolean {
	if (!element.matches(FOCUSABLE)) {
		return false;
	}
	(element as HTMLElement).focus({ preventScroll: true });
	return document.activeElement === element;
}
