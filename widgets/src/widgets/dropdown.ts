/*
 * The drop-down: @antilia/core's Dropdown drawn over the <select> the server writes inside its wrapper,
 * <div class="antilia-dropdown">, which is the widget's element. The select stays in the form, out of sight, and holds
 * the choice; its change, which the drop-down fires, reaches the wrapper, so an Ajax update of the field happens as
 * with the browser's own select.
 */

import { Dropdown, type DropdownOptions } from '@antilia/core/dropdown';

import { define, type Started } from '../mount.ts';

/**
 * Draws the drop-down of the select inside a wrapper.
 *
 * @param wrapper the wrapper, the widget's element
 * @param options the texts and when to show the filter, as bails_widgets::DropdownOptions writes them
 * @returns what takes the drop-down away again, or nothing when the wrapper holds no select
 */
export function startDropdown(wrapper: HTMLElement, options: DropdownOptions | null): Started | undefined {
	const select = wrapper.querySelector<HTMLSelectElement>(':scope > select');
	if (!select) {
		return undefined;
	}
	const dropdown = new Dropdown(select, options ?? {});
	return { destroy: () => dropdown.destroy() };
}

define('dropdown', startDropdown);
