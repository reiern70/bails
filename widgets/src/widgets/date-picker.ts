/*
 * The date picker: @antilia/core's DatePicker drawn over the <input> the server writes inside its wrapper,
 * <div class="antilia-datepicker">, which is the widget's element. The input stays in the form, out of sight, and
 * holds the value as ISO text, 2026-12-31 or 2026-12-31T14:30, as <input type="date"> and type="datetime-local" do;
 * its change, which the picker fires, reaches the wrapper.
 */

import { DatePicker, type DatePickerOptions } from '@antilia/core/date-picker';

import { define, type Started } from '../mount.ts';

/**
 * Draws the date picker of the input inside a wrapper.
 *
 * @param wrapper the wrapper, the widget's element
 * @param options the locale, the dates taken and the texts, as bails_widgets::DatePickerOptions writes them
 * @returns what takes the picker away again, or nothing when the wrapper holds no input
 */
export function startDatePicker(wrapper: HTMLElement, options: DatePickerOptions | null): Started | undefined {
	const input = wrapper.querySelector<HTMLInputElement>(':scope > input');
	if (!input) {
		return undefined;
	}
	const picker = new DatePicker(input, options ?? {});
	return { destroy: () => picker.destroy() };
}

define('date-picker', startDatePicker);
