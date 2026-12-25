import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client } from '../src/client.ts';

const KEY = '/assets/table.js';
const NONCE = 'r4nd0m';
const SRI = 'sha384-oqVuAfXRKap7fdgcCY5uykM6+R9GqQ8K/uxy9rx7HNQlGYl1kPzQho1wx4JwY8wC';

let stop: () => void;
let client: Client;
let error: ReturnType<typeof vi.spyOn>;

function script(): HTMLScriptElement {
	const found = document.querySelectorAll<HTMLScriptElement>('script[data-bails-head]');
	expect(found.length).toBe(1);
	return found[0];
}

/** Writes the page's script, as the server does. */
function write(src: string, attributes: Record<string, string> = {}, nonce = NONCE): HTMLScriptElement {
	const element = document.createElement('script');
	element.type = 'module';
	element.nonce = nonce;
	for (const [name, value] of Object.entries(attributes)) {
		element.setAttribute(name, value);
	}
	element.setAttribute('data-bails-head', KEY);
	element.src = src;
	document.head.append(element);
	return element;
}

async function fail(wait = 0): Promise<void> {
	script().dispatchEvent(new Event('error'));
	await vi.advanceTimersByTimeAsync(wait);
}

/** What the browser tells of the answer to a request for a script. */
function answered(status: number): void {
	vi.stubGlobal('performance', { ...performance, now: () => 0, getEntriesByName: () => [{ responseStatus: status }] });
}

beforeEach(() => {
	vi.useFakeTimers();
	document.head.replaceChildren();
	document.body.replaceChildren();
	error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
	client = new Client({ window, fetch: vi.fn(), assign: vi.fn(), reload: vi.fn(), nonce: NONCE });
	stop = client.listen();
});

afterEach(() => {
	stop();
	vi.unstubAllGlobals();
	vi.restoreAllMocks();
	vi.useRealTimers();
});

describe('a script of the head that the network lost', () => {
	test('is asked for again at its URL, then with a fragment of its own, until it loads', async () => {
		const first = write(KEY, { integrity: SRI, crossorigin: 'anonymous' });

		await fail();
		const second = script();
		expect(second).not.toBe(first);
		expect(second.getAttribute('src')).toBe(`${location.origin}${KEY}`);

		await fail(250);
		const third = script();
		expect(third.getAttribute('src')).toBe(`${location.origin}${KEY}#bails-1`);
		expect([third.type, third.nonce, third.async]).toEqual(['module', NONCE, false]);
		expect([third.getAttribute('integrity'), third.getAttribute('crossorigin')]).toEqual([SRI, 'anonymous']);

		third.dispatchEvent(new Event('load'));
		await vi.advanceTimersByTimeAsync(10_000);
		expect(script()).toBe(third);
		expect(error).not.toHaveBeenCalled();
	});

	test('is given up after four tries, and logged once', async () => {
		write(KEY);

		for (const wait of [0, 250, 1_000, 3_000]) {
			await fail(wait);
		}
		expect(script().src).toMatch(/#bails-3$/);
		await fail(10_000);

		expect(script().src).toMatch(/#bails-3$/);
		expect(error.mock.calls).toEqual([[`Bails: ${KEY} did not load`]]);
	});

	test("keeps the integrity of the page's import map, which names it without the fragment", async () => {
		const map = document.createElement('script');
		map.type = 'importmap';
		map.textContent = JSON.stringify({ integrity: { [KEY]: SRI } });
		document.head.append(map);
		write(KEY);

		await fail();
		await fail(250);

		expect(script().src).toMatch(/#bails-1$/);
		expect(script().getAttribute('integrity')).toBe(SRI);
	});

	test.each([
		['of another origin', 'https://cdn.example.com/a.js', NONCE],
		["without the page's nonce, which its policy refused", KEY, '']
	])('is not asked for again when it is %s', async (_, src, nonce) => {
		const first = write(src, {}, nonce);

		await fail(10_000);

		expect(script()).toBe(first);
	});

	test.each([404, 503])('is not asked for again when the server answered %i', async (status) => {
		const first = write(KEY);
		answered(status);

		await fail(10_000);

		expect(script()).toBe(first);
	});

	test.each([0, 200])('is asked for again when the browser tells of no whole answer, status %i', async (status) => {
		const first = write(KEY);
		answered(status);

		await fail();

		expect(script()).not.toBe(first);
	});

	test('is not asked for again once the client stopped', async () => {
		write(KEY);
		await fail();
		await fail();
		const last = script();

		stop();
		await vi.advanceTimersByTimeAsync(10_000);

		expect(script()).toBe(last);
	});
});

test("the page's calls wait for the scripts that are asked for again", async () => {
	stop();
	const calls = document.createElement('meta');
	calls.name = 'bails-calls';
	calls.content = JSON.stringify([{ name: 'draw', args: [] }]);
	document.head.append(calls);
	const state = vi.spyOn(document, 'readyState', 'get').mockReturnValue('loading');
	stop = client.listen();
	write(KEY);
	await fail();
	state.mockReturnValue('interactive');
	document.dispatchEvent(new Event('DOMContentLoaded'));
	await vi.advanceTimersByTimeAsync(0);
	expect(error).not.toHaveBeenCalled();

	const draw = vi.fn();
	client.register('draw', draw);
	script().dispatchEvent(new Event('load'));
	await vi.advanceTimersByTimeAsync(0);

	expect(draw).toHaveBeenCalledTimes(1);
});
