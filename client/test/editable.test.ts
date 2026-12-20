import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { Client } from '../src/client.ts';

let requests: Array<{ url: string; body: string; answer(html: string): Promise<void> }>;
let stop: () => void;

const EDITOR =
	'data-bails-editor data-bails-on-save="/p?e=name.save" data-bails-on-cancel="/p?e=name.cancel"';

function page(control: string): HTMLInputElement {
	document.head.innerHTML = '<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">';
	document.body.innerHTML = `<form data-bails-on-submit="/p?e=form.submit">${control}<input id="other"></form>`;
	const element = document.querySelector<HTMLInputElement>('#bails-name')!;
	element.focus();
	return element;
}

function key(element: Element, name: string, more: KeyboardEventInit = {}): boolean {
	return element.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...more }));
}

beforeEach(() => {
	vi.useFakeTimers();
	requests = [];
	const fetch = (url: string, init: RequestInit) =>
		new Promise<Response>((resolve) => {
			const answer = async (html: string): Promise<void> => {
				const updates = html ? [{ id: 'bails-name', html }] : [];
				const body = JSON.stringify({ v: 1, state: '7f3a.4~R2', updates });
				resolve(new Response(body, { headers: { 'Content-Type': 'application/json' } }));
				await vi.advanceTimersByTimeAsync(0);
			};
			requests.push({ url, body: String(init.body), answer });
		});
	stop = new Client({ window, fetch, assign: vi.fn(), reload: vi.fn() }).listen();
});

afterEach(() => {
	stop();
	vi.useRealTimers();
	document.body.innerHTML = '';
});

test('Enter saves the value once, though the field then leaves, and the label gets the focus', async () => {
	const input = page(`<input id="bails-name" name="name" value="Ana" ${EDITOR}>`);
	expect(key(input, 'Enter')).toBe(false);
	input.blur();
	input.focus();

	expect(requests).toHaveLength(1);
	expect(requests[0].url).toBe('/p?e=name.save');
	expect(new URLSearchParams(requests[0].body).get('name')).toBe('Ana');

	await requests[0].answer('<button id="bails-name" type="button">Ana</button>');
	expect(document.activeElement?.localName).toBe('button');
	expect(requests).toHaveLength(1);
});

test('leaving the field saves it, and again after a refusal', async () => {
	const input = page(`<input id="bails-name" name="name" value="" ${EDITOR}>`);
	document.querySelector<HTMLElement>('#other')!.focus();
	expect(requests.map(({ url }) => url)).toEqual(['/p?e=name.save']);

	await requests[0].answer('');
	input.focus();
	input.blur();
	expect(requests).toHaveLength(2);
});

test('Escape gives up the change, and goes no further', () => {
	const input = page(`<input id="bails-name" name="name" value="Eva" ${EDITOR}>`);
	const around = vi.fn();
	document.body.addEventListener('keydown', around);
	expect(key(input, 'Escape', { isComposing: true })).toBe(true);
	expect(requests).toHaveLength(0);
	around.mockClear();

	expect(key(input, 'Escape')).toBe(false);
	input.blur();
	document.body.removeEventListener('keydown', around);
	expect(around).not.toHaveBeenCalled();
	expect(requests.map(({ url }) => url)).toEqual(['/p?e=name.cancel']);
	expect(new URLSearchParams(requests[0].body).has('name')).toBe(false);
});

test('Enter starts a line in a text area, and Ctrl+Enter saves it', () => {
	const area = page(`<textarea id="bails-name" name="name" ${EDITOR}>one</textarea>`);
	expect(key(area, 'Enter')).toBe(true);
	expect(requests).toHaveLength(0);
	expect(key(area, 'Enter', { ctrlKey: true })).toBe(false);
	expect(requests).toHaveLength(1);
});
