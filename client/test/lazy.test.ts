/*
 * Lazy panels (#771): each placeholder asks for its content at once, beside the queue of events, by a GET with the
 * page's version; the answer takes its place; one that comes after the version changed is asked for again; a failure
 * shows its text and a button that tries again.
 */

import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, type Environment } from '../src/client.ts';
import { contentUrl } from '../src/lazy.ts';

function json(answer: unknown): Response {
	return new Response(JSON.stringify(answer), { status: 200, headers: { 'Content-Type': 'application/json' } });
}

interface Sent {
	url: string;
	init: RequestInit;
	answer(response: Response): void;
}

/** A fetch whose answers the test gives when it wants. */
class Server {
	readonly requests: Sent[] = [];
	readonly fetch = vi.fn(
		(url: string, init: RequestInit) =>
			new Promise<Response>((resolve, reject) => {
				this.requests.push({ url, init, answer: resolve });
				init.signal?.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')));
			})
	);

	async answer(index: number, response: Response): Promise<void> {
		this.requests[index].answer(response);
		await vi.advanceTimersByTimeAsync(0);
	}
}

let server: Server;
let client: Client;
let stop: () => void;

function placeholder(id: string): string {
	return (
		`<p id="${id}" class="bails-lazy" aria-busy="true" data-bails-lazy="/p?s=7f3a.3&amp;r=${id}.bails-lazy" ` +
		'data-bails-lazy-failure="No luck." data-bails-lazy-retry="Again">' +
		'<span class="bails-lazy-veil" aria-hidden="true"><span class="bails-lazy-spinner"></span></span>' +
		'<span class="bails-lazy-status" role="status">Loading…</span></p>'
	);
}

function page(body: string, state = '7f3a.3~render'): void {
	document.head.innerHTML = `<meta name="bails-state" content="${state}"><meta name="bails-token" content="tok">`;
	document.body.innerHTML = body;
}

async function start(): Promise<void> {
	stop = client.listen();
	await vi.advanceTimersByTimeAsync(0);
}

function setState(state: string): void {
	document.querySelector('meta[name="bails-state"]')!.setAttribute('content', state);
}

beforeEach(() => {
	vi.useFakeTimers();
	server = new Server();
	const environment: Environment = { window, fetch: server.fetch, assign: vi.fn(), reload: vi.fn() };
	client = new Client(environment);
	stop = () => undefined;
	vi.spyOn(console, 'error').mockImplementation(() => undefined);
});

afterEach(() => {
	stop();
	vi.useRealTimers();
	vi.restoreAllMocks();
	document.body.innerHTML = '';
});

describe('lazy panels', () => {
	test('wait for the promise a call before the updates returns, and load once meanwhile (#1604)', async () => {
		page(`${placeholder('a')}<a id="go" href="#" data-bails-on-click="/p?e=go.click">Go</a>`);
		client.register('fade', () => new Promise<void>((resolve) => setTimeout(resolve, 200)));
		await start();
		await server.answer(0, json({ v: 1, prepend: [{ name: 'fade' }], updates: [{ id: 'a', html: '<p id="a">A</p>' }] }));

		// The answer of an event looks for placeholders, and this one's content is there already.
		document.getElementById('go')!.click();
		await server.answer(1, json({ v: 1 }));
		expect(server.requests).toHaveLength(2);
		expect(document.getElementById('a')!.textContent).toContain('Loading');

		await vi.advanceTimersByTimeAsync(200);
		expect(document.getElementById('a')!.textContent).toBe('A');
		expect(server.requests).toHaveLength(2);
	});

	test('load at once, by GET with the version of the page, and take the placeholders’ place', async () => {
		page(placeholder('a') + placeholder('b'));
		await start();
		expect(server.requests).toHaveLength(2);
		for (const [index, id] of ['a', 'b'].entries()) {
			const { url, init } = server.requests[index];
			expect(init.method).toBe('GET');
			expect((init.headers as Record<string, string>)['Bails-Ajax']).toBe('1');
			const sent = new URL(url);
			expect(sent.searchParams.get('s')).toBe('7f3a.3');
			expect(sent.searchParams.get('r')).toBe(`${id}.bails-lazy`);
		}
		const a = document.getElementById('a')!;
		expect(a.querySelector<HTMLElement>('.bails-lazy-veil')!.style.position).toBe('absolute');

		await server.answer(1, json({ v: 1, updates: [{ id: 'b', html: '<p id="b">B</p>' }] }));
		expect(document.getElementById('b')!.textContent).toBe('B');
		expect(document.getElementById('b')!.hasAttribute('aria-busy')).toBe(false);
		await server.answer(0, json({ v: 1, updates: [{ id: 'a', html: '<p id="a">A</p>' }] }));
		expect(a.textContent).toBe('A');
		expect(a.getAttribute('style')).toBeNull();
		expect(server.requests).toHaveLength(2);
	});

	test('show the veil and its spinner once the delay is over, 300 ms unless the placeholder says (#800)', async () => {
		page(placeholder('a') + placeholder('b').replace('<p id="b"', '<p id="b" data-bails-lazy-delay="1000"'));
		await start();
		const veil = (id: string): HTMLElement => document.querySelector<HTMLElement>(`#${id} > .bails-lazy-veil`)!;
		expect(veil('a').style.visibility).toBe('hidden');
		await vi.advanceTimersByTimeAsync(299);
		expect(veil('a').style.visibility).toBe('hidden');
		await vi.advanceTimersByTimeAsync(1);
		expect(veil('a').style.visibility).toBe('');
		expect(veil('b').style.visibility).toBe('hidden');
		await vi.advanceTimersByTimeAsync(700);
		expect(veil('b').style.visibility).toBe('');
	});

	test('a placeholder whose delay is no number of milliseconds takes 300 ms (#800)', async () => {
		page(placeholder('a').replace('<p id="a"', '<p id="a" data-bails-lazy-delay="-5"'));
		await start();
		const veil = document.querySelector<HTMLElement>('#a > .bails-lazy-veil')!;
		await vi.advanceTimersByTimeAsync(299);
		expect(veil.style.visibility).toBe('hidden');
		await vi.advanceTimersByTimeAsync(1);
		expect(veil.style.visibility).toBe('');
	});

	test('ask again when the page’s version changed meanwhile', async () => {
		page(placeholder('a'));
		await start();
		setState('7f3a.4~other');
		await server.answer(0, json({ v: 1, updates: [{ id: 'a', html: '<p id="a">old</p>' }] }));
		expect(server.requests).toHaveLength(2);
		expect(new URL(server.requests[1].url).searchParams.get('s')).toBe('7f3a.4');
		expect(document.getElementById('a')!.textContent).toBe('Loading…');
		await server.answer(1, json({ v: 1, updates: [{ id: 'a', html: '<p id="a">new</p>' }] }));
		expect(document.getElementById('a')!.textContent).toBe('new');
	});

	test('show a failure with a button that tries again', async () => {
		page(placeholder('a'));
		await start();
		await server.answer(0, new Response('oops', { status: 500 }));
		const a = document.getElementById('a')!;
		expect(a.querySelector('[role=alert]')!.textContent).toBe('No luck.');
		expect(a.getAttribute('aria-busy')).toBe('false');
		a.querySelector<HTMLButtonElement>('.bails-lazy-retry')!.click();
		expect(a.getAttribute('aria-busy')).toBe('true');
		expect(a.querySelector('.bails-lazy-veil')).not.toBeNull();
		expect(server.requests).toHaveLength(2);
		await server.answer(1, json({ v: 1, updates: [{ id: 'a', html: '<p id="a">A</p>' }] }));
		expect(a.textContent).toBe('A');
	});

	test('keep the panel named in its form while its content failed to load, until it loads', async () => {
		page(`<form>${placeholder('a').replace('</p>', '<input type="hidden" name="bails-lazy" value="a"></p>')}</form>`);
		await start();
		await server.answer(0, new Response('oops', { status: 500 }));
		const form = document.querySelector('form')!;
		expect(new FormData(form).getAll('bails-lazy')).toEqual(['a']);
		document.querySelector<HTMLButtonElement>('.bails-lazy-retry')!.click();
		expect(new FormData(form).getAll('bails-lazy')).toEqual(['a']);
		await server.answer(1, json({ v: 1, updates: [{ id: 'a', html: '<p id="a"><input name="a:name" value="x"></p>' }] }));
		expect(new FormData(form).getAll('bails-lazy')).toEqual([]);
	});

	test('load the placeholders a load brings', async () => {
		page(placeholder('a'));
		await start();
		await server.answer(0, json({ v: 1, updates: [{ id: 'a', html: `<div id="a">${placeholder('b')}</div>` }] }));
		expect(server.requests).toHaveLength(2);
		expect(new URL(server.requests[1].url).searchParams.get('r')).toBe('b.bails-lazy');
		await server.answer(1, json({ v: 1, updates: [{ id: 'b', html: '<p id="b">B</p>' }] }));
		expect(document.getElementById('a')!.textContent).toBe('B');
	});

	test('a placeholder rendered anew while its load is on its way is styled at once and loads again (#801)', async () => {
		page(placeholder('a') + placeholder('b'));
		await start();
		const a = document.getElementById('a')!;
		await server.answer(1, json({ v: 1, updates: [{ id: 'b', html: '<p id="b">B</p>' }, { id: 'a', html: placeholder('a') }] }));
		expect(document.getElementById('a')).toBe(a);
		expect(a.dataset.bailsLazyStyled).toBe('1');
		expect(a.querySelector<HTMLElement>('.bails-lazy-veil')!.style.position).toBe('absolute');
		expect((server.requests[0].init.signal as AbortSignal).aborted).toBe(true);
		expect(server.requests).toHaveLength(3);
		expect(new URL(server.requests[2].url).searchParams.get('r')).toBe('a.bails-lazy');
		await server.answer(2, json({ v: 1, updates: [{ id: 'a', html: '<p id="a">A</p>' }] }));
		expect(a.textContent).toBe('A');
		expect(server.requests).toHaveLength(3);
	});

	test('names only URLs of the page’s own origin', () => {
		expect(contentUrl(document, 'https://elsewhere.example/p?r=a.bails-lazy', '1.2')).toBeNull();
		expect(contentUrl(document, '', '1.2')).toBeNull();
		expect(contentUrl(document, '/p?s=1.1&r=a.bails-lazy', '1.2~x')).toContain('s=1.2&r=a.bails-lazy');
		expect(contentUrl(document, '/p?r=a.bails-lazy', '1.2~x')).toContain('/p?r=a.bails-lazy&s=1.2');
	});
});
