/*
 * The breadcrumb of antilia-widgets (#117), Bails' own module: the button «…» of a collapsed trail, which the server
 * writes with the crumbs it hides, shows them in place, goes away and gives the first of them the focus.
 */

/** The button showing the crumbs hidden. */
const MORE_BUTTON = '.antilia-breadcrumb-more-button';

/** The item of that button. */
const MORE = '.antilia-breadcrumb-more';

/** A crumb the trail hides. */
const COLLAPSED = 'data-antilia-collapsed';

function click(event: MouseEvent): void {
	const target = event.target;
	const button = target instanceof Element ? target.closest(MORE_BUTTON) : null;
	const more = button?.closest(MORE);
	const list = more?.parentElement;
	if (!(more instanceof HTMLElement) || !list) {
		return;
	}
	event.preventDefault();
	let first: HTMLElement | null = null;
	for (const crumb of Array.from(list.children)) {
		if (crumb instanceof HTMLElement && crumb.hasAttribute(COLLAPSED)) {
			crumb.removeAttribute(COLLAPSED);
			crumb.hidden = false;
			first ??= crumb;
		}
	}
	more.hidden = true;
	const focusable = first?.querySelector<HTMLElement>('a[href], button');
	if (focusable) {
		focusable.focus();
	} else if (first) {
		first.tabIndex = -1;
		first.focus();
	}
}

document.addEventListener('click', click);
