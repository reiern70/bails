/*
 * The infinite lists of antilia-widgets (#116), Bails' own module: asks for the next entries as a list's «Show more»
 * link comes into sight, saying «Loading…» meanwhile; sends the actions of the entries' elements with their keys; Enter
 * on an entry sends its action, Page Down and Page Up move between the entries of a feed; scrolls a list back to its
 * first entry for the server's call, moves the entries an answer adds (#1010) after those shown, and numbers those left
 * once an answer took some out (#1523). It writes no markup, only the status' text and ARIA attributes.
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

/** A height, as the server writes them: `480px`, `100%` or `70vh`. */
const HEIGHT_PATTERN = /^\d{1,4}(px|%|vh)$/;

/** The class of the status while the next entries load. */
const LOADING = 'json-infinite-list-loading';

/** The action that asks for the next entries, the table's. */
const MORE_ACTION = '_antilia-more';

/** The server's call that scrolls a list back to its first entry. */
const TOP_CALL = 'antilia-infinite-list-top';

/** The server's call that moves the entries an answer added to a list to their place. */
const ADDED_CALL = 'antilia-infinite-list-added';

/** The server's call that puts a list right after an answer took entries out or added some at its end (#1523). */
const FIT_CALL = 'antilia-infinite-list-fit';

/** The attributes of a status rendered alone: the rows in all, the entries the server has the list show, the first's number. */
const COUNT = 'data-antilia-count';
const ROWS = 'data-antilia-rows';
const FIRST = 'data-antilia-first';

/** The attribute of a status rendered alone when the list has more to show. */
const HAS_MORE = 'data-antilia-more';

/** The event of the timer that asks for the entries shown again. */
const TIMER_EVENT = 'timer';

/** The most characters of a key or an action sent. */
const MOST_SENT = 1024;

/** The lists waiting for their next entries. */
const loading = new Set<HTMLElement>();

/** The lists whose last call for more failed, which wait for a click on their link. */
const failed = new WeakSet<HTMLElement>();

/** The lists that lack entries and have no link to ask for them, which ask once the current call is done. */
const short = new Set<HTMLElement>();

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
	if (action === MORE_ACTION) {
		// With these, the server sends the next entries alone when the list shows what it thinks.
		const entries = entriesOf(list);
		fields.shown = String(entries.length);
		const last = entries.at(-1)?.getAttribute('data-key') ?? '';
		if (last.length <= MOST_SENT) {
			fields.last = last;
		}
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

/** Sizes each list of a height and watches the «Show more» link of each list anew. */
function scan(): void {
	scanning = false;
	for (const list of document.querySelectorAll<HTMLElement>(`${LIST}[data-antilia-height]`)) {
		const height = list.getAttribute('data-antilia-height') ?? '';
		if (HEIGHT_PATTERN.test(height)) {
			list.style.height = height;
		}
	}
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

/** Puts the entries of the answer, at the list's end in an element of their own, after those shown, with the new end. */
function added(target: { id?: unknown }): void {
	const list = typeof target?.id === 'string' ? document.getElementById(target.id) : null;
	const box = list && document.getElementById(`${list.id}:entries`);
	if (!list?.matches(LIST) || !box || box.parentElement !== list) {
		return;
	}
	const status = list.querySelector<HTMLElement>(`:scope > ${STATUS}`);
	const shown = entriesOf(list).filter((entry) => !box.contains(entry));
	const keys = new Set(shown.map((entry) => entry.getAttribute('data-key')));
	const fresh = Array.from(box.querySelectorAll<HTMLElement>(`:scope > ${ENTRY}`));
	const count = fresh[0]?.getAttribute('aria-setsize');
	for (const entry of fresh) {
		// One whose row moved since is shown already.
		if (!keys.has(entry.getAttribute('data-key'))) {
			list.insertBefore(entry, status);
		}
	}
	for (const entry of shown) {
		if (count && entry.getAttribute('aria-setsize') !== count) {
			entry.setAttribute('aria-setsize', count);
		}
	}
	const end = box.querySelector<HTMLElement>(`:scope > ${STATUS}`);
	if (status && end) {
		status.className = end.className;
		status.textContent = end.textContent;
		status.hidden = end.hidden;
	}
	if (!box.querySelector(`:scope > ${MORE}`)) {
		list.querySelector(`:scope > ${MORE}`)?.remove();
	}
	box.remove();
}

/** Puts the entries an answer added at the list's end in their place, and numbers and counts all as its new status says. */
function fit(target: { id?: unknown; fill?: unknown }): void {
	const list = typeof target?.id === 'string' ? document.getElementById(target.id) : null;
	const status = list?.querySelector<HTMLElement>(`:scope > ${STATUS}`);
	if (!list?.matches(LIST) || !status?.hasAttribute(COUNT)) {
		return;
	}
	for (const entry of entriesOf(list)) {
		if (status.compareDocumentPosition(entry) & Node.DOCUMENT_POSITION_FOLLOWING) {
			list.insertBefore(entry, status);
		}
	}
	const entries = entriesOf(list);
	const first = Number(status.getAttribute(FIRST));
	const count = status.getAttribute(COUNT) ?? '';
	for (const [index, entry] of entries.entries()) {
		const place = String(first + index);
		if (entry.getAttribute('aria-posinset') !== place) {
			entry.setAttribute('aria-posinset', place);
		}
		if (entry.getAttribute('aria-setsize') !== count) {
			entry.setAttribute('aria-setsize', count);
		}
	}
	const link = list.querySelector(`:scope > ${MORE}`);
	const has = status.hasAttribute(HAS_MORE);
	if (!has) {
		link?.remove();
	}
	if (target.fill === true && (has ? !link : entries.length < Number(status.getAttribute(ROWS)))) {
		short.add(list);
	}
}

/** Whether a call is a timer's, which goes beside a call for more that waits its turn. */
function isTick(call: unknown): boolean {
	return (call as { e?: unknown } | undefined)?.e === TIMER_EVENT;
}

function start(): void {
	document.addEventListener('click', click);
	document.addEventListener('keydown', keydown);
	const bails = window.Bails;
	bails?.register(TOP_CALL, top as (...args: never[]) => unknown);
	bails?.register(ADDED_CALL, added as (...args: never[]) => unknown);
	bails?.register(FIT_CALL, fit as (...args: never[]) => unknown);
	bails?.onNodeAdded(rescan);
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_FAILURE ?? '/ajax/call/failure', (_, call: unknown) => {
		if (isTick(call)) {
			return;
		}
		for (const list of loading) {
			failed.add(list);
		}
	});
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE ?? '/ajax/call/done', (_, call: unknown) => {
		if (!isTick(call)) {
			for (const list of Array.from(loading)) {
				done(list);
			}
		}
		for (const list of Array.from(short)) {
			short.delete(list);
			if (list.isConnected) {
				more(list, true);
			}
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
