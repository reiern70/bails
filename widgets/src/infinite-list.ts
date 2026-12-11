/*
 * The infinite lists of antilia-widgets (#116), Bails' own module: asks for the next entries as a list's «Show more»
 * link comes into sight, saying «Loading…» meanwhile; sends the actions of the entries' elements with their keys; Enter
 * on an entry sends its action, Page Down and Page Up move between the entries of a feed; scrolls a list back to its
 * first entry for the server's call. It writes no markup, only the status' text and the list's aria-busy.
 */

/** An infinite list, the component's element. */
const LIST = '[data-antilia-infinite-list]';

/** An entry of a list. */
const ENTRY = 'article[data-key]';

/** The link that asks for the next entries. */
const MORE = 'a.json-infinite-list-more';

/** The status below the entries. */
const STATUS = '[role="status"]';

/** The element of an action. */
const ACTION = '[data-dt-action]';

/** What a click on an entry leaves to itself, unless it is the action's own element. */
const OWN_CLICK = 'a[href], button, input, select, textarea, label, summary, [contenteditable]';

/** The class of a list that scrolls itself. */
const SCROLLING = 'json-infinite-list--scrolling';

/** The class of the status while the next entries load. */
const LOADING = 'json-infinite-list-loading';

/** The action that asks for the next entries, the table's. */
const MORE_ACTION = '_antilia-more';

/** The server's call that scrolls a list back to its first entry. */
const TOP_CALL = 'antilia-infinite-list-top';

/** The most characters of a key or an action sent. */
const MOST_SENT = 1024;

/** The lists waiting for their next entries. */
const loading = new Set<HTMLElement>();

/** The lists whose last call for more failed, which wait for a click on their link. */
const failed = new WeakSet<HTMLElement>();

/** Whether the lists' links are to be watched anew once the current task ends. */
let scanning = false;

/** The observer of each list's «Show more» link, by the list's scrolling root. */
const observers = new Map<HTMLElement | null, IntersectionObserver>();

function listOf(element: Element): HTMLElement | null {
	return element.closest<HTMLElement>(LIST);
}

/** The entries of a list, not those of a list in it. */
function entriesOf(list: HTMLElement): HTMLElement[] {
	return Array.from(list.querySelectorAll<HTMLElement>(ENTRY)).filter((entry) => listOf(entry) === list);
}

function send(list: HTMLElement, action: string, key: string | null): boolean {
	if (action.length > MOST_SENT || (key !== null && key.length > MOST_SENT)) {
		return false;
	}
	const fields: Record<string, string> = { action };
	if (key !== null) {
		fields.key = key;
	}
	return window.Bails?.fire(list, 'action', fields) ?? false;
}

function more(list: HTMLElement, clicked: boolean): void {
	if (clicked) {
		failed.delete(list);
	}
	if (loading.has(list) || failed.has(list) || !list.hasAttribute('data-bails-on-action')) {
		return;
	}
	loading.add(list);
	const status = list.querySelector<HTMLElement>(`:scope > ${STATUS}`);
	if (status) {
		status.textContent = list.getAttribute('data-antilia-loading') ?? '';
		status.classList.add(LOADING);
		status.hidden = false;
	}
	list.setAttribute('aria-busy', 'true');
	if (!send(list, MORE_ACTION, null)) {
		done(list);
	}
}

function done(list: HTMLElement): void {
	loading.delete(list);
	list.setAttribute('aria-busy', 'false');
	const status = list.querySelector<HTMLElement>(`:scope > ${STATUS}`);
	if (status?.classList.contains(LOADING)) {
		status.classList.remove(LOADING);
		status.textContent = '';
		status.hidden = true;
	}
}

function seen(entries: IntersectionObserverEntry[]): void {
	for (const entry of entries) {
		const list = entry.isIntersecting ? listOf(entry.target) : null;
		if (list) {
			more(list, false);
		}
	}
}

function observer(root: HTMLElement | null): IntersectionObserver {
	let found = observers.get(root);
	if (!found) {
		found = new IntersectionObserver(seen, { root, rootMargin: '0px 0px 80px 0px' });
		observers.set(root, found);
	}
	return found;
}

/** Watches the «Show more» link of each list anew. */
function scan(): void {
	scanning = false;
	if (typeof IntersectionObserver !== 'function') {
		return;
	}
	for (const each of observers.values()) {
		each.disconnect();
	}
	observers.clear();
	for (const list of document.querySelectorAll<HTMLElement>(LIST)) {
		const link = list.querySelector<HTMLElement>(`:scope > ${MORE}`);
		if (link) {
			observer(list.classList.contains(SCROLLING) ? list : null).observe(link);
		}
	}
}

function rescan(): void {
	if (!scanning) {
		scanning = true;
		queueMicrotask(scan);
	}
}

function click(event: MouseEvent): void {
	if (event.defaultPrevented || event.button !== 0 || !(event.target instanceof Element)) {
		return;
	}
	const element = event.target.closest<HTMLElement>(ACTION);
	const list = element && listOf(element);
	if (!element || !list) {
		return;
	}
	const own = event.target.closest(OWN_CLICK);
	if (own && own !== element && element.contains(own)) {
		return;
	}
	const action = element.getAttribute('data-dt-action') ?? '';
	if (action === MORE_ACTION) {
		event.preventDefault();
		more(list, true);
		return;
	}
	const entry = element.closest<HTMLElement>(ENTRY);
	if (!entry || listOf(entry) !== list || !action) {
		return;
	}
	if (send(list, action, entry.getAttribute('data-key'))) {
		event.preventDefault();
	}
}

function keydown(event: KeyboardEvent): void {
	if (event.defaultPrevented || !(event.target instanceof Element)) {
		return;
	}
	const entry = event.target.closest<HTMLElement>(ENTRY);
	const list = entry && listOf(entry);
	if (!entry || !list) {
		return;
	}
	if (event.key === 'Enter' && event.target === entry) {
		const action = entry.getAttribute('data-dt-action');
		if (action && send(list, action, entry.getAttribute('data-key'))) {
			event.preventDefault();
		}
	} else if (event.key === 'PageDown' || event.key === 'PageUp') {
		const entries = entriesOf(list);
		const at = entries.indexOf(entry);
		const next = entries[event.key === 'PageDown' ? at + 1 : at - 1];
		if (next) {
			event.preventDefault();
			next.focus();
		}
	}
}

function top(target: { id?: unknown }): void {
	const element = typeof target?.id === 'string' ? document.getElementById(target.id) : null;
	if (!element?.matches(LIST)) {
		return;
	}
	if (element.classList.contains(SCROLLING)) {
		element.scrollTop = 0;
	} else if (element.getBoundingClientRect().top < 0) {
		element.scrollIntoView();
	}
}

function start(): void {
	document.addEventListener('click', click);
	document.addEventListener('keydown', keydown);
	const bails = window.Bails;
	bails?.register(TOP_CALL, top as (...args: never[]) => unknown);
	bails?.onNodeAdded(rescan);
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_FAILURE ?? '/ajax/call/failure', () => {
		for (const list of loading) {
			failed.add(list);
		}
	});
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE ?? '/ajax/call/done', () => {
		for (const list of Array.from(loading)) {
			done(list);
		}
		rescan();
	});
	scan();
}

if (document.readyState === 'loading') {
	document.addEventListener('DOMContentLoaded', start, { once: true });
} else {
	start();
}
