/*
 * The tabs of antilia-widgets in the browser (#229): the module of widgets/src/rendered/ (#400), which
 * sends the tabs' select and hears of the server's answer, and of the elements an update brings and takes out, through
 * Bails' adapter. The page asks before it is left while a tab that asks before it closes has changes (#685).
 * The focus in a panel that leaves with its tab goes to the tab chosen then (#1525).
 */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startTabs } from './rendered/tabs.js';

import { guardPage, MODIFIED_ATTRIBUTE, modifiedIn } from './shared/unsaved.ts';

/** Whether a tab with a button that closes it has changes: as the tab says, else as its panel has. */
function unsaved(): boolean {
	return Array.from(document.querySelectorAll('[data-antilia-tabs] .antilia-tab')).some((tab) => {
		if (tab.querySelector(':scope > .antilia-tab-close') === null) {
			return false;
		}
		const said = tab.getAttribute(MODIFIED_ATTRIBUTE);
		if (said === 'true' || said === 'false') {
			return said === 'true';
		}
		const panel = document.getElementById(tab.querySelector(':scope > .antilia-tab-button')?.getAttribute('aria-controls') ?? '');
		return panel !== null && modifiedIn(panel);
	});
}

/** The link of the tab chosen in the tabs `root`. */
function chosenIn(root: Element): HTMLElement | null {
	return root.querySelector<HTMLElement>(':scope > .antilia-tabs-list > .antilia-tab > .antilia-tab-button[aria-selected="true"]');
}

/** Moves the focus out of a panel before it leaves, so the client does not move it on: the tab beside is chosen after. */
function leaving(element: Element): void {
	const root = element.matches('[data-antilia-tabs] > .antilia-tabs-panels > .antilia-tabs-panel') ? element.closest('[data-antilia-tabs]') : null;
	const link = root && element.contains(document.activeElement) ? chosenIn(root) : null;
	if (!root || !link) {
		return;
	}
	link.focus({ preventScroll: true });
	queueMicrotask(() => {
		if (document.activeElement === link) {
			chosenIn(root)?.focus({ preventScroll: true });
		}
	});
}

guardPage(unsaved);
bailsAdapter().onNodeRemoving(leaving);
startTabs(bailsAdapter());
