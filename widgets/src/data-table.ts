/*
 * The data tables of antilia-widgets in the browser (#229): the module of widgets/src/rendered/ (#400),
 * which sends their actions as the table's event and which the server calls as `antilia-table-top({ id })`. A table's
 * question that opens takes the focus to its cancel button, so that Escape reaches it (#594). The recount of a table
 * of JSON rows tells the server how many rows it shows, and whether it still loads more, so that an infinite one's
 * state follows the rows its module loaded (#660). The rows an answer adds to an infinite table (#1010) go after those
 * it shows.
 */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startDataTable } from './rendered/data-table.js';

const MORE = '_antilia-more';
const MORE_ROW = 'tr.ant-data-table-more';
const ADDED_CALL = 'antilia-table-added';
const MOST_SENT = 1024;
const RECOUNT = '_antilia-recount';
const CANCEL = 'caption.ant-data-table-overlay [data-dt-action="_antilia-close-overlay"]';

function focusQuestion(element: Element | Document): void {
	const cancel = element.querySelector<HTMLElement>(CANCEL);
	// After the update, once the client gave the focus back to what had it.
	if (cancel) {
		queueMicrotask(() => cancel.focus());
	}
}

// The rows of the table `table` shows, and whether it has the last row that loads more of them.
function shown(table: Element): { shown: string; more: string } {
	return { shown: String(rowsOf(table, 'tr[data-key]').length), more: rowsOf(table, MORE_ROW).length > 0 ? '1' : '0' };
}

// The rows of the table `table` that match `selector`, not those of a table in it.
function rowsOf(table: Element, selector: string): Element[] {
	return Array.from(table.querySelectorAll(selector)).filter((row) => row.closest('table[data-antilia-table]') === table);
}

// What has the server send the next rows alone, when the table shows the rows it thinks.
function showing(table: Element): Record<string, string> {
	const rows = rowsOf(table, 'tr[data-key]');
	const last = rows.at(-1)?.getAttribute('data-key') ?? '';
	return last.length > MOST_SENT ? {} : { shown: String(rows.length), last };
}

// Puts the rows of the answer, in an element of their own at the table's end, after those shown.
function added(target: { id?: unknown }): void {
	const table = typeof target?.id === 'string' ? document.getElementById(target.id) : null;
	const box = table && document.getElementById(`${table.id}:rows`);
	if (!table || !box || box.parentElement !== table) {
		return;
	}
	const own = (row: Element): boolean => !box.contains(row);
	const last = rowsOf(table, MORE_ROW).find(own);
	const keys = new Set(rowsOf(table, 'tr[data-key]').filter(own).map((row) => row.getAttribute('data-key')));
	for (const row of rowsOf(table, 'tr[data-key]')) {
		// One that moved since is shown already.
		if (!own(row) && !keys.has(row.getAttribute('data-key'))) {
			last?.before(row);
		}
	}
	if (!box.querySelector(MORE_ROW)) {
		last?.remove();
	}
	box.remove();
}

// A row's own call, or the next rows', veils the rows alone, when the table gave them a veil (#601).
function rowsVeiled(adapter: ReturnType<typeof bailsAdapter>): ReturnType<typeof bailsAdapter> {
	return {
		...adapter,
		fire(table, event, fields) {
			if (fields?.action === RECOUNT) {
				return adapter.fire(table, event, { ...fields, ...shown(table) });
			}
			const sent = fields?.action === MORE ? { ...fields, ...showing(table) } : fields;
			const own = fields?.key !== undefined || fields?.action === MORE;
			const rows = own && table.id ? document.getElementById(`${table.id}-rows`) : null;
			return rows && window.Bails
				? window.Bails.fire(table, event, sent, rows)
				: adapter.fire(table, event, sent);
		}
	};
}

bailsAdapter().onNodeAdded(focusQuestion);
focusQuestion(document);
bailsAdapter().register(ADDED_CALL, (sent) => added(sent as { id?: unknown }));
// A header's link, which sorts, is not one to drag elsewhere (#1559).
document.addEventListener('dragstart', (event) => {
	const target = event.target instanceof Element ? event.target : (event.target as Node | null)?.parentElement;
	if (target?.closest('a.ant-data-table-sort, a.ant-data-table-sort-arrows')) {
		event.preventDefault();
	}
});
startDataTable(rowsVeiled(bailsAdapter()));
