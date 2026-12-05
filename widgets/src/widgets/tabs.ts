/*
 * The tabs (#65): a list of tabs along the top of their panels, or down their side, with @antilia/core's Tabs, and the
 * menu of all tabs for more tabs than fit, its TabsOverflowMenu. The server writes the tabs and their panels, and keeps
 * the tab chosen in the page state: choosing one sends the tabs' event select, with the field tab, and the field from,
 * the tab shown before. For lazy tabs its answer brings the panel, marked data-load until then, and empties the one
 * left. Each tab is a link to the page at it, which the browser follows without the client; here a click chooses the
 * tab in place. A tab whose panel has changes not saved shows a mark, as @antilia/core's tabs do.
 */

import { Tabs, type TabsDesign, type TabsOrientation } from '@antilia/core/tabs';
import { TabsOverflowMenu } from '@antilia/core/tabs-overflow-menu';

import type { Fields } from '../host.ts';
import { define, type Started } from '../mount.ts';

/** The options of the tabs, as bails_widgets::tabs::TabsOptions writes them. */
export interface TabsOptions {
	/** The key of the tab chosen. */
	selected: string;
	/** Where the tabs are, by their panels. */
	orientation?: TabsOrientation;
	/** How they are drawn. */
	design?: TabsDesign;
	/** The name and title of the button that opens the menu of all tabs. */
	all?: string;
}

/** The tabs' event that chooses a tab. */
export const SELECT_EVENT = 'select';

/**
 * Starts the tabs on an element.
 *
 * @param element the tabs' element, with their list and their panels
 * @param options the tab chosen, the layout, the design and the menu's text
 * @returns what stops them
 */
export function startTabs(element: HTMLElement, options: TabsOptions): Started {
	/** The tab shown. */
	let shown = options.selected;
	const tabs = new Tabs(element, {
		selected: options.selected,
		orientation: options.orientation,
		design: options.design,
		// The panel of a lazy tab comes with the answer of its select, which the tabs mark busy meanwhile.
		onLoad: () => undefined,
		onSelect: (tab) => {
			const fields: Fields = { tab, from: shown };
			shown = tab;
			window.Bails?.fire(element, SELECT_EVENT, fields);
		}
	});
	const menu = new TabsOverflowMenu(element, { label: options.all });
	// A tab's link goes nowhere while the tabs run: they choose the tab in place. A click to open it elsewhere, with a
	// key held, goes to the browser alone, and the tabs stay as they are.
	const stay = (event: MouseEvent) => {
		const link = (event.target as Element | null)?.closest?.('a.antilia-tab-button');
		if (!link || !element.contains(link)) {
			return;
		}
		if (event.button === 0 && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey) {
			event.preventDefault();
		} else {
			event.stopPropagation();
		}
	};
	element.addEventListener('click', stay, { capture: true });
	// The tabs mark a tab whose panel has changes not saved as the user types, but not when the client's updates
	// change its fields, deep in it: then they tell it again by its fields, unless the panel itself says so.
	const updated = new MutationObserver((records) => {
		for (const name of new Set(records.map((record) => panelOf(element, record.target)))) {
			const said = name === null ? null : panel(element, name)?.getAttribute('data-modified');
			if (name !== null && (said === null || said === 'auto')) {
				tabs.setModified(name, null);
			}
		}
	});
	const panels = element.querySelector(':scope > .antilia-tabs-panels');
	if (panels) {
		updated.observe(panels, {
			subtree: true,
			childList: true,
			attributes: true,
			attributeFilter: ['value', 'checked', 'selected']
		});
	}
	return {
		destroy() {
			updated.disconnect();
			element.removeEventListener('click', stay, { capture: true });
			menu.destroy();
			tabs.destroy();
		}
	};
}

/** The name of the panel of the tabs on `element` that `node` is in, or null. */
function panelOf(element: HTMLElement, node: Node): string | null {
	for (let current: Node | null = node; current && current !== element; current = current.parentNode) {
		const parent = current.parentNode;
		if (parent instanceof Element && parent.parentNode === element && parent.matches('.antilia-tabs-panels')) {
			return current instanceof Element ? current.getAttribute('data-tab') : null;
		}
	}
	return null;
}

/** The panel of the tabs on `element` named `name`. */
function panel(element: HTMLElement, name: string): Element | undefined {
	const panels = element.querySelector(':scope > .antilia-tabs-panels');
	return Array.from(panels?.children ?? []).find((each) => each.getAttribute('data-tab') === name);
}

define('tabs', startTabs);
