/*
 * The data table (#62): @antilia/core's DynamicDataTable on the element bails_widgets::table::AntiliaTable writes,
 * whose rows come as JSON from the table's resource. The options are the table's DataTableConfig, with the URL of the
 * rows without the token of the page's state: each load adds the token the page has then, so the rows are those of
 * the state as the last event left it, and the next ones of an infinite table start after those it shows. A clicked
 * action is the table's event "action", sent by the Bails client with the action and the row's key. The navigation
 * of a table shown a page at a time tells what the rows' JSON says of it. An Ajax answer's call
 * antilia.data-table.reload loads the rows again.
 */

import { DynamicDataTable, type DataTableConfig, type DataTableData } from '@antilia/core/data-table';

import { define, registerFor, type Started } from '../mount.ts';

/** The table's event that its actions send, with the fields action and key. */
const ACTION_EVENT = 'action';

/** The actions of a table whose event tells how many rows the browser shows. */
const PAGE_ACTIONS = ['_antilia-select-page', '_antilia-deselect-page'];

/** The buttons of the navigation, by the action each sends. */
const FIRST = '_bails-first';
const PREVIOUS = '_bails-previous';
const NEXT = '_bails-next';
const LAST = '_bails-last';

/** The options of a table, as bails_widgets::table::DataTableConfig writes them. */
export interface TableOptions extends DataTableConfig {
	/** The URL of the table's rows, without the token of the page's state. */
	dataUrl: string;
}

/** What the navigation of a table shown a page at a time tells, as bails_widgets::table::Navigation writes it. */
export interface Navigation {
	label: string;
	page: number;
	pages: number;
}

/** The rows of a table, with what its navigation tells. */
export type Rows = DataTableData & { navigation?: Navigation | null };

/** What the table uses of the Bails client besides what the widgets do: Bails.fire. */
interface Firing {
	fire(element: Element, event: string, fields?: Record<string, unknown>): boolean;
}

/**
 * @param document the page
 * @returns the token of the page's state, as its last answer left it
 */
function stateToken(document: Document): string {
	return document.querySelector<HTMLMetaElement>('meta[name="bails-state"]')?.content ?? '';
}

/**
 * @param table a table
 * @returns how many rows it shows
 */
function shown(table: DynamicDataTable | undefined): number {
	return table ? table.rowsBody().querySelectorAll('tr[data-key]').length : 0;
}

/**
 * Writes what the rows tell of the navigation into the table's: the label, and the buttons enabled where there is a
 * page to go to.
 *
 * @param element the table's element
 * @param navigation what the rows tell
 */
export function navigate(element: HTMLElement, navigation: Navigation | null | undefined): void {
	if (!navigation) {
		return;
	}
	const label = element.querySelector('[data-bails-navigation="label"]');
	if (label) {
		label.textContent = navigation.label;
	}
	const last = Math.max(navigation.pages - 1, 0);
	const enabled: Record<string, boolean> = {
		[FIRST]: navigation.page > 0,
		[PREVIOUS]: navigation.page > 0,
		[NEXT]: navigation.page < last,
		[LAST]: navigation.page < last
	};
	for (const [action, on] of Object.entries(enabled)) {
		const button = element.querySelector(`thead [data-dt-action="${action}"]`);
		if (!button) {
			continue;
		}
		if (on) {
			button.setAttribute('href', '#');
			button.removeAttribute('aria-disabled');
		} else {
			button.removeAttribute('href');
			button.setAttribute('aria-disabled', 'true');
		}
	}
}

/**
 * Starts a table on its element.
 *
 * @param element the table's element
 * @param options its options
 * @returns the table, which destroy() stops
 */
export function startTable(element: HTMLElement, options: TableOptions): DynamicDataTable & Started {
	const document = element.ownerDocument;
	const view = document.defaultView ?? window;
	let table: DynamicDataTable | undefined = undefined;

	const load = async (more: boolean): Promise<DataTableData> => {
		const url = new URL(options.dataUrl, document.baseURI);
		url.searchParams.set('s', stateToken(document));
		if (more) {
			url.searchParams.set('more', 'true');
			url.searchParams.set('first', String(shown(table)));
		}
		const response = await view.fetch(url.href, {
			credentials: 'same-origin',
			headers: { Accept: 'application/json' }
		});
		if (!response.ok) {
			throw new Error(`HTTP ${response.status}`);
		}
		const rows = (await response.json()) as Rows;
		navigate(element, rows.navigation);
		return rows;
	};

	const action = (name: string, key: string | null): void => {
		const fields: Record<string, unknown> = { action: name, key: key ?? '' };
		if (PAGE_ACTIONS.includes(name)) {
			fields.shown = shown(table);
		}
		const bails = view.Bails as (typeof view.Bails & Partial<Firing>) | undefined;
		bails?.fire?.(element, ACTION_EVENT, fields);
	};

	table = new DynamicDataTable({ ...options, load }, action);
	// What the functions registered for the table get, and what destroys it.
	return table;
}

registerFor<DynamicDataTable>('data-table', 'reload', (table, _element, state?: { top?: boolean }) =>
	table.reload({ top: state?.top })
);

define('data-table', startTable);
