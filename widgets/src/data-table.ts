/*
 * The data tables of antilia-widgets in the browser (#229): Bails' own module, with no code of Advanced Widgets.
 *
 * The server writes each table whole, its rows too, with `data-antilia-table` on the <table> and the URL of its event
 * `action` in `data-bails-on-action`, unless the table is disabled. An element of the table with `data-dt-action`
 * sends that event when it is clicked, with the fields `action`, the attribute's value, and `key`, the `data-key` of
 * its row, when it is in one; a checkbox sends it when it changes: its `data-dt-action` when it is checked, its
 * `data-dt-action-unchecked` when it is not. An element with `aria-disabled="true"` sends nothing. The links of the
 * table, which follow their own URLs without the client, send the event instead. The server answers with the table
 * rendered again, which the client morphs into the page, keeping the nodes that stay.
 *
 * This module also:
 *
 * - sets the indeterminate state of the checkbox that selects the rows shown, which no attribute holds, from
 *   `data-dt-indeterminate`, as the page loads and after each update;
 * - loads the next rows of an infinite table when its last row, `tr.ant-data-table-more`, comes into sight, and again
 *   after the update while it is still in sight;
 * - gives the focus back after an update took the element that had it out of a table, or disabled it: to the element
 *   of the same action in the same row, else to an enabled one of the same action, else to the table;
 * - registers `antilia-table-top(id)`, which the server calls as it turns a page, and which scrolls a table whose top
 *   is above the window back into sight.
 *
 * It listens to the document's clicks, changes and focus, so a table an Ajax answer brings works with nothing started
 * for it. It writes no markup.
 */

/** The attribute of a table's <table>. */
const TABLE = 'data-antilia-table';

/** The attribute of an element that sends an action, whose value names it. */
const ACTION = 'data-dt-action';

/** The attribute of a checkbox that names the action it sends when it is unchecked. */
const UNCHECKED = 'data-dt-action-unchecked';

/** The attribute of a checkbox shown in its indeterminate state. */
const INDETERMINATE = 'data-dt-indeterminate';

/** The attribute of the URL of a table's event. */
const ON_ACTION = 'data-bails-on-action';

/** The class of the last row of an infinite table that has more rows. */
const MORE = 'ant-data-table-more';

/** The table's event. */
const EVENT = 'action';

/** The function the server calls to scroll a table back into sight. */
const TOP = 'antilia-table-top';

/** The table `element` is in, if it is in one. */
function tableOf(element: Element): HTMLElement | null {
	return element.closest<HTMLElement>(`table[${TABLE}]`);
}

/** The key of the row of `table` that `element` is in; `null` outside its rows. */
function keyOf(element: Element, table: Element): string | null {
	const row = element.closest('tr[data-key]');
	return row && tableOf(row) === table ? row.getAttribute('data-key') : null;
}

/** Sends `action` of the row `element` is in to its table: whether the client took it. */
function send(element: Element, action: string | null): boolean {
	const table = tableOf(element);
	if (!table || !action || !table.hasAttribute(ON_ACTION)) {
		return false;
	}
	const fields: Record<string, string> = { action };
	const key = keyOf(element, table);
	if (key !== null) {
		fields.key = key;
	}
	return window.Bails?.fire(table, EVENT, fields) ?? false;
}

/** Whether `element` is disabled as an action: it sends nothing, and the focus does not go to it. */
function disabled(element: Element): boolean {
	return element.getAttribute('aria-disabled') === 'true';
}

document.addEventListener('click', (event) => {
	const target = event.target;
	const element = target instanceof Element ? target.closest(`[${ACTION}]`) : null;
	if (!element || element instanceof HTMLInputElement || !tableOf(element)) {
		return;
	}
	if (disabled(element)) {
		event.preventDefault();
		return;
	}
	if (send(element, element.getAttribute(ACTION))) {
		event.preventDefault();
	}
});

document.addEventListener('change', (event) => {
	const input = event.target;
	if (!(input instanceof HTMLInputElement) || input.type !== 'checkbox' || !input.hasAttribute(ACTION)) {
		return;
	}
	const action = input.checked ? input.getAttribute(ACTION) : (input.getAttribute(UNCHECKED) ?? input.getAttribute(ACTION));
	send(input, action);
});

/** Sets the indeterminate state of the checkboxes of the tables in `root`. */
function mark(root: ParentNode): void {
	for (const box of root.querySelectorAll<HTMLInputElement>(`table[${TABLE}] input[type="checkbox"][${ACTION}]`)) {
		box.indeterminate = box.hasAttribute(INDETERMINATE);
	}
}

/** The tables that sent their `more` and wait for its answer. */
const loading = new WeakSet<Element>();

/** Watches the last rows of the infinite tables, which load the next rows as they come into sight. */
const observer =
	typeof IntersectionObserver === 'function'
		? new IntersectionObserver((entries) => {
				for (const entry of entries) {
					const table = tableOf(entry.target);
					if (!entry.isIntersecting || !table || loading.has(table) || !entry.target.isConnected) {
						continue;
					}
					const link = entry.target.querySelector(`[${ACTION}]`);
					if (link && send(link, link.getAttribute(ACTION))) {
						loading.add(table);
					}
				}
			})
		: null;

/** Watches the last rows of the infinite tables in `root` anew, which tells at once those already in sight. */
function watch(root: ParentNode): void {
	if (!observer) {
		return;
	}
	for (const row of root.querySelectorAll(`table[${TABLE}] tr.${MORE}`)) {
		observer.unobserve(row);
		observer.observe(row);
	}
}

/** Stops watching the last rows in `element`, which an update takes out of the page. */
function unwatch(element: Element): void {
	if (!observer) {
		return;
	}
	const rows = element.matches(`tr.${MORE}`) ? [element] : Array.from(element.querySelectorAll(`tr.${MORE}`));
	for (const row of rows) {
		observer.unobserve(row);
	}
}

/** The element of a table that had the focus last, with what finds its like after an update. */
interface Focused {
	element: Element;
	table: string;
	key: string | null;
	action: string | null;
}

let focused: Focused | null = null;

document.addEventListener('focusin', (event) => {
	const target = event.target;
	const table = target instanceof Element ? tableOf(target) : null;
	focused =
		target instanceof Element && table && table.id !== ''
			? { element: target, table: table.id, key: keyOf(target, table), action: target.getAttribute(ACTION) }
			: null;
});

/** Gives the focus back to a table whose update took away the element that had it, or disabled it. */
function refocus(): void {
	const last = focused;
	if (!last || (last.element.isConnected && !disabled(last.element))) {
		return;
	}
	const active = document.activeElement;
	if (active && active !== document.body && active !== last.element && active.isConnected) {
		return;
	}
	const table = document.getElementById(last.table);
	if (!table || tableOf(table) !== table) {
		return;
	}
	let target: HTMLElement | null = null;
	if (last.action !== null) {
		const like = Array.from(table.querySelectorAll<HTMLElement>(`[${ACTION}]`)).filter(
			(element) => element.getAttribute(ACTION) === last.action && tableOf(element) === table && !disabled(element)
		);
		target = like.find((element) => last.key !== null && keyOf(element, table) === last.key) ?? like[0] ?? null;
	}
	if (!target) {
		target = table;
		if (!table.hasAttribute('tabindex')) {
			table.tabIndex = -1;
		}
	}
	target.focus({ preventScroll: true });
}

/** Scrolls the table with the id `id` back into sight when its top is above the window. */
function top(id: unknown): void {
	const table = typeof id === 'string' ? document.getElementById(id) : null;
	if (table && table.getBoundingClientRect().top < 0) {
		table.scrollIntoView({ block: 'start' });
	}
}

/** After each update: the checkboxes' states, the tables' focus, and their last rows watched anew. */
function updated(): void {
	mark(document);
	refocus();
	watch(document);
}

// The client is loaded before the widgets' modules; without it, the tables' links follow their URLs.
const client = window.Bails;
if (client) {
	client.register(TOP, top);
	client.Event.subscribe(client.Event.Topic.AJAX_CALL_DONE ?? '/ajax/call/done', (_event, call: { element?: unknown }) => {
		if (call?.element instanceof Element) {
			const table = tableOf(call.element);
			if (table) {
				loading.delete(table);
			}
		}
		updated();
	});
	client.onNodeRemoving(unwatch);
}
mark(document);
watch(document);
