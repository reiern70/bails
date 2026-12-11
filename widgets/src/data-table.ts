/*
 * The data tables of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400),
 * which sends their actions as the table's event and which the server calls as `antilia-table-top({ id })`. A table's
 * question that opens takes the focus to its cancel button, so that Escape reaches it (#594).
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startDataTable } from '@antilia/rendered/data-table';

const MORE = '_antilia-more';
const CANCEL = 'caption.ant-data-table-overlay [data-dt-action="_antilia-close-overlay"]';

function focusQuestion(element: Element | Document): void {
	const cancel = element.querySelector<HTMLElement>(CANCEL);
	// After the update, once the client gave the focus back to what had it.
	if (cancel) {
		queueMicrotask(() => cancel.focus());
	}
}

// A row's own call, or the next rows', veils the rows alone, when the table gave them a veil (#601).
function rowsVeiled(adapter: ReturnType<typeof bailsAdapter>): ReturnType<typeof bailsAdapter> {
	return {
		...adapter,
		fire(table, event, fields) {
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
