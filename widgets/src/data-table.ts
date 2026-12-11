/*
 * The data tables of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400),
 * which sends their actions as the table's event and which the server calls as `antilia-table-top({ id })`. A table's
 * question that opens takes the focus to its cancel button, so that Escape reaches it (#594). The recount of a table
 * of JSON rows tells the server how many rows it shows, and whether it still loads more, so that an infinite one's
 * state follows the rows its module loaded (#660).
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startDataTable } from '@antilia/rendered/data-table';

const MORE = '_antilia-more';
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
	const mine = (row: Element): boolean => row.closest('table[data-antilia-table]') === table;
	const rows = Array.from(table.querySelectorAll('tr[data-key]')).filter(mine).length;
	const more = Array.from(table.querySelectorAll('tr.ant-data-table-more')).some(mine);
	return { shown: String(rows), more: more ? '1' : '0' };
}

// A row's own call, or the next rows', veils the rows alone, when the table gave them a veil (#601).
function rowsVeiled(adapter: ReturnType<typeof bailsAdapter>): ReturnType<typeof bailsAdapter> {
	return {
		...adapter,
		fire(table, event, fields) {
			if (fields?.action === RECOUNT) {
				return adapter.fire(table, event, { ...fields, ...shown(table) });
			}
			const own = fields?.key !== undefined || fields?.action === MORE;
			const rows = own && table.id ? document.getElementById(`${table.id}-rows`) : null;
			return rows && window.Bails
				? window.Bails.fire(table, event, fields, rows)
				: adapter.fire(table, event, fields);
		}
	};
}

bailsAdapter().onNodeAdded(focusQuestion);
focusQuestion(document);
startDataTable(rowsVeiled(bailsAdapter()));
