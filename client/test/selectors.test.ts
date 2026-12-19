/*
 * The check boxes that check every one of a group (#1004): they follow what is checked in it, and one change of them
 * all is one event.
 */

import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, type Environment } from '../src/client.ts';

let client: Client;
let stop: () => void;
let fetch: ReturnType<typeof vi.fn>;

const PAGE = `
	<input type="checkbox" id="outside" data-bails-selects="form:extras" disabled>
	<input type="checkbox" id="lost" data-bails-selects="form:none" disabled>
	<input type="checkbox" id="off" disabled>
	<form id="form">
		<div id="group" data-bails-check-group="form:extras" data-bails-check-name="extras"
			data-bails-on-change="/p?e=form:extras.change"
			data-bails-ajax='{"change":{"sel":"input[type=\\"checkbox\\"][name=\\"extras\\"]"}}'>
			<input type="checkbox" id="inside" data-bails-selects="form:extras" disabled>
			<input type="checkbox" id="a" name="extras" value="a">
			<input type="checkbox" id="b" name="extras" value="b">
			<input type="checkbox" id="c" name="extras" value="c" disabled>
			<input type="checkbox" id="other" name="extras:other" value="true">
		</div>
	</form>`;

function box(id: string): HTMLInputElement {
	return document.getElementById(id) as HTMLInputElement;
}

/** Each selector's look: `all`, `some`, `none` or `disabled`. */
function look(id: string): string {
	const { disabled, checked, indeterminate } = box(id);
	return disabled ? 'disabled' : indeterminate ? 'some' : checked ? 'all' : 'none';
}

beforeEach(async () => {
	vi.useFakeTimers();
	document.head.innerHTML = '<meta name="bails-state" content="7f3a.3~r"><meta name="bails-token" content="tok">';
	document.body.innerHTML = PAGE;
	fetch = vi.fn(() => new Promise<Response>(() => undefined));
	const environment = { window, fetch, assign: vi.fn(), reload: vi.fn() } as unknown as Environment;
	client = new Client(environment);
	stop = client.listen();
	await vi.advanceTimersByTimeAsync(0);
});

afterEach(() => {
	stop();
	vi.useRealTimers();
	document.body.innerHTML = '';
});

describe('a selector of a check group', () => {
	test('follows the enabled check boxes of its group', () => {
		expect(['outside', 'inside', 'lost', 'off'].map(look)).toEqual(['none', 'none', 'disabled', 'disabled']);
		box('a').click();
		expect(['outside', 'inside'].map(look)).toEqual(['some', 'some']);
		box('b').click();
		expect(['outside', 'inside'].map(look)).toEqual(['all', 'all']);
		box('b').click();
		expect(look('outside')).toBe('some');
	});

	test('checks and unchecks them all with one event of each type', async () => {
		const heard: string[] = [];
		const hear = (event: Event): void => void heard.push(`${event.type} ${(event.target as Element).id}`);
		document.body.addEventListener('input', hear);
		document.body.addEventListener('change', hear);
		box('b').checked = true;

		box('inside').click();

		expect(['a', 'b', 'c', 'other'].map((id) => box(id).checked)).toEqual([true, true, false, false]);
		expect(['outside', 'inside'].map(look)).toEqual(['all', 'all']);
		expect(heard).toEqual(['input a', 'change a']);
		await vi.advanceTimersByTimeAsync(0);
		expect(fetch).toHaveBeenCalledTimes(1);

		box('outside').click();
		expect(['a', 'b'].map((id) => box(id).checked)).toEqual([false, false]);
		expect(look('inside')).toBe('none');
		document.body.removeEventListener('input', hear);
		document.body.removeEventListener('change', hear);
	});

	test('follows a form that is reset', async () => {
		box('outside').click();
		(document.getElementById('form') as HTMLFormElement).reset();
		await vi.advanceTimersByTimeAsync(0);
		expect(look('outside')).toBe('none');
	});

	test('is left alone once the client stops', () => {
		stop();
		box('a').click();
		expect(look('outside')).toBe('none');
	});
});
