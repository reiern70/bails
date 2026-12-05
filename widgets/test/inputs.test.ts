import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import type { BailsApi } from '../src/host.ts';
import type { Started } from '../src/mount.ts';

// jsdom has no CSS.escape, which the auto-complete takes the selector of its labels with
if (!globalThis.CSS?.escape) {
	globalThis.CSS = { ...globalThis.CSS, escape: (text: string) => text.replace(/["\\]/g, '\\$&') } as typeof CSS;
}

beforeEach(() => {
	const bails: BailsApi = {
		register: vi.fn(),
		fire: vi.fn(() => true),
		onNodeAdded: () => () => undefined,
		onNodeRemoving: () => () => undefined,
		onMessage: () => () => undefined
	};
	window.Bails = bails;
	document.body.innerHTML = '';
});

afterEach(() => {
	delete window.Bails;
});

/** Puts html into the page and gives its element of id `id`. */
function page(html: string, id: string): HTMLElement {
	document.body.innerHTML = html;
	return document.getElementById(id)!;
}

describe('the drop-down', () => {
	test('starts on the page over the select inside its wrapper, which tells its change', async () => {
		const wrapper = page(
			'<form><div class="antilia-dropdown" id="country" data-antilia="dropdown" data-antilia-options=\'{"placeholder":"Elija…"}\'>' +
				'<select id="country-control" name="country"><option value="" selected></option>' +
				'<optgroup label="America"><option value="PA">Panamá</option></optgroup></select></div></form>',
			'country'
		);
		const changes: string[] = [];
		wrapper.addEventListener('change', (event) => changes.push((event.target as HTMLSelectElement).value));

		await import('../src/widgets/dropdown.ts');

		const select = document.getElementById('country-control') as HTMLSelectElement;
		expect(select.classList.contains('antilia-dropdown-native')).toBe(true);
		expect(select.parentElement).toBe(wrapper);
		const toggle = wrapper.querySelector('button')!;
		expect(toggle.textContent).toContain('Elija…');

		toggle.click();
		const option = Array.from(wrapper.querySelectorAll('li[role="option"]')).find((item) =>
			item.textContent?.includes('Panamá')
		) as HTMLElement;
		option.click();
		expect(select.value).toBe('PA');
		expect(changes).toEqual(['PA']);
	});

	test('is taken away by destroy, which leaves the select and the wrapper', async () => {
		const { startDropdown } = await import('../src/widgets/dropdown.ts');
		const wrapper = page(
			'<div class="antilia-dropdown" id="extras"><select multiple name="extras"><option>Car</option></select></div>',
			'extras'
		);

		const started = startDropdown(wrapper, null) as Started;
		expect(wrapper.querySelector('button')).not.toBeNull();
		started.destroy();

		expect(wrapper.querySelector('button')).toBeNull();
		expect(wrapper.querySelector('select')!.classList.contains('antilia-dropdown-native')).toBe(false);
	});

	test('starts on nothing in a wrapper without a select', async () => {
		const { startDropdown } = await import('../src/widgets/dropdown.ts');

		expect(startDropdown(page('<div id="empty"></div>', 'empty'), null)).toBeUndefined();
	});
});

describe('the date picker', () => {
	test('starts over the input inside its wrapper, in the locale and with the texts the server gave', async () => {
		const wrapper = page(
			'<div class="antilia-datepicker" id="leaves" data-antilia="date-picker" data-antilia-options=\'{"locale":"es","time":false,"open":"Elegir fecha"}\'>' +
				'<input type="date" id="leaves-control" name="leaves" value="2027-03-14"></div>',
			'leaves'
		);

		await import('../src/widgets/date-picker.ts');

		const input = document.getElementById('leaves-control') as HTMLInputElement;
		expect(input.classList.contains('antilia-datepicker-native')).toBe(true);
		expect(input.parentElement).toBe(wrapper);
		expect(input.value).toBe('2027-03-14');
		const field = wrapper.querySelector<HTMLInputElement>('input:not(#leaves-control)')!;
		expect(field.value).toBe('14/03/2027');
		expect(wrapper.querySelector('button')!.getAttribute('aria-label')).toBe('Elegir fecha');
	});

	test('is taken away by destroy, which shows the input again', async () => {
		const { startDatePicker } = await import('../src/widgets/date-picker.ts');
		const wrapper = page('<div class="antilia-datepicker" id="d"><input type="date" name="d"></div>', 'd');

		const started = startDatePicker(wrapper, null) as Started;
		started.destroy();

		expect(wrapper.querySelector('button')).toBeNull();
		expect(wrapper.querySelector('input')!.classList.contains('antilia-datepicker-native')).toBe(false);
	});
});

describe('the chips', () => {
	test('suggest the values that have the words typed, regardless of case and accents, and the text typed', async () => {
		const { suggest } = await import('../src/widgets/chips.ts');
		const options = { suggestions: ['Old town', 'Ciudad de Panamá', 'beach'], free: true };

		expect(suggest('PANAMA', options, [])).toEqual([
			{ id: 'PANAMA', label: 'PANAMA' },
			{ id: 'Ciudad de Panamá', label: 'Ciudad de Panamá' }
		]);
		expect(suggest('town old', options, []).map((s) => s.id)).toEqual(['town old', 'Old town']);
		expect(suggest('old town', options, []).map((s) => s.id)).toEqual(['Old town']);
		expect(suggest('', options, ['beach']).map((s) => s.id)).toEqual(['Old town', 'Ciudad de Panamá']);
		expect(suggest('Beach', options, ['beach'])).toEqual([]);
		expect(suggest('lake', { ...options, free: false }, [])).toEqual([]);
	});

	test('start next to the input inside their wrapper, which they hide and fill with the values as JSON', async () => {
		const wrapper = page(
			'<div class="antilia-autocomplete" id="tags" data-antilia="chips" data-antilia-options=\'{"chosen":["beach","Old town"],"suggestions":["city"],"free":true,"remove":"Quitar {0}"}\'>' +
				'<input type="text" id="tags-control" name="tags" value="beach, Old town"></div>',
			'tags'
		);

		await import('../src/widgets/chips.ts');
		// the module is loaded already, by the test before: it starts on what the page has once an update adds it
		const { mounter } = await import('../src/mount.ts');
		mounter.start(document.body);

		const input = document.getElementById('tags-control') as HTMLInputElement;
		expect(input.hidden).toBe(true);
		expect(input.value).toBe('["beach","Old town"]');
		const chips = Array.from(wrapper.querySelectorAll('[data-id]')).map((chip) => chip.getAttribute('data-id'));
		expect(chips).toEqual(['beach', 'Old town']);
		expect(wrapper.querySelector('[aria-label="Quitar beach"]')).not.toBeNull();
	});

	test('are taken away by destroy, which shows the input again', async () => {
		const { startChips } = await import('../src/widgets/chips.ts');
		const wrapper = page('<div class="antilia-autocomplete" id="c"><input type="text" name="c"></div>', 'c');

		const started = startChips(wrapper, { chosen: ['red'] }) as Started;
		started.destroy();

		expect(wrapper.querySelector('input')!.hidden).toBe(false);
		expect(wrapper.querySelector('[data-id]')).toBeNull();
	});
});
