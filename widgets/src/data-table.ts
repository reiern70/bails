/*
 * The data tables of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400),
 * which sends their actions as the table's event and which the server calls as `antilia-table-top({ id })`. A table's
 * question that opens takes the focus to its cancel button, so that Escape reaches it (#594).
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startDataTable } from '@antilia/rendered/data-table';

startDataTable(bailsAdapter());

const CANCEL = 'caption.ant-data-table-overlay [data-dt-action="_antilia-cancel"]';

function focusQuestion(element: Element | Document): void {
	const cancel = element.querySelector<HTMLElement>(CANCEL);
	// After the update, once the client gave the focus back to what had it.
	if (cancel) {
		queueMicrotask(() => cancel.focus());
	}
}

window.Bails?.onNodeAdded(focusQuestion);
focusQuestion(document);
