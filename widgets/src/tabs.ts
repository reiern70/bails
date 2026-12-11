/*
 * The tabs of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400), which
 * sends the tabs' select and hears of the server's answer, and of the elements an update brings and takes out, through
 * Bails' adapter. The page asks before it is left while a tab that asks before it closes has changes (#685).
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startTabs } from '@antilia/rendered/tabs';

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

guardPage(unsaved);
startTabs(bailsAdapter());
