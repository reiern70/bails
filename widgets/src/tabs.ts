/*
 * The tabs of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400), which
 * sends the tabs' select and closing and hears of the server's answer, and of the elements an update brings and takes
 * out, through Bails' adapter; and Bails' own function antilia.tabs.insert (#409), which an answer calls before its
 * updates to make the empty placeholder, a <template>, that the panel of a tab the server inserts takes.
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startTabs } from '@antilia/rendered/tabs';

/** The function that makes the placeholder of an inserted tab's panel. */
const INSERT = 'antilia.tabs.insert';

/** The attribute of the tabs' element. */
const HOST = 'data-antilia-tabs';

/** The panels of the tabs, and each panel. */
const PANELS = 'antilia-tabs-panels';
const PANEL = 'antilia-tabs-panel';

/** The attribute of a placeholder, as Bails writes them. */
const PLACEHOLDER = 'data-bails-placeholder';

/** An element's id, as the server writes those of the tabs' parts. */
const ID = /^[A-Za-z][A-Za-z0-9_:.-]{0,999}$/;

/** The most tabs a place counts. */
const MOST = 9999;

/** What the server sends: the id of the list of tabs, that of the inserted tab's panel, and its place from 0. */
interface Insert {
	list: string;
	panel: string;
	at: number;
}

function isInsert(args: unknown): args is Insert {
	if (typeof args !== 'object' || args === null) {
		return false;
	}
	const { list, panel, at } = args as Record<string, unknown>;
	return (
		typeof list === 'string' &&
		ID.test(list) &&
		typeof panel === 'string' &&
		ID.test(panel) &&
		typeof at === 'number' &&
		Number.isInteger(at) &&
		at >= 0 &&
		at <= MOST
	);
}

/** Puts the placeholder of the panel at its place among the panels of the tabs of the list, unless it is there. */
function insert(args: unknown): void {
	if (!isInsert(args) || document.getElementById(args.panel)) {
		return;
	}
	const root = document.getElementById(args.list)?.parentElement;
	const panels = root?.hasAttribute(HOST) ? root.querySelector(`:scope > .${PANELS}`) : null;
	if (!panels) {
		return;
	}
	const placeholder = document.createElement('template');
	placeholder.id = args.panel;
	placeholder.setAttribute(PLACEHOLDER, '');
	const shown = panels.querySelectorAll(`:scope > .${PANEL}`);
	panels.insertBefore(placeholder, shown[args.at] ?? null);
}

const adapter = bailsAdapter();
startTabs(adapter);
adapter.register(INSERT, insert);
