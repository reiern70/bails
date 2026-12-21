/*
 * Timers (#186): an element with `data-bails-timer` sends its event `timer` at its interval, one tick at a time, the
 * next counted from the last one's answer, without the veil; it stops when the element leaves the page or loses the
 * attribute, when a tick fails and when the client stops, and waits while the page is hidden.
 */

import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, type Environment } from '../src/client.ts';

function json(answer: unknown): Response {
	return new Response(JSON.stringify(answer), { status: 200, headers: { 'Content-Type': 'application/json' } });
}

/** A fetch whose answers the test gives, one by one, when it wants. */
class Server {
	readonly requests: Array<{ url: string; init: RequestInit; answer(response: Response): void }> = [];
	readonly fetch = vi.fn(
		(url: string, init: RequestInit) =>
			new Promise<Response>((resolve, reject) => {
				this.requests.push({ url, init, answer: resolve });
				init.signal?.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')));
			})
	);

	get urls(): string[] {
		return this.requests.map((request) => request.url);
	}

	/** Answers the last request with `answer`, and lets the client apply it. */
	async answer(answer: unknown = { v: 1 }): Promise<void> {
		this.requests[this.requests.length - 1].answer(json(answer));
		await vi.advanceTimersByTimeAsync(0);
	}
}

let server: Server;
let client: Client;
let stop: () => void;

function page(body: string): void {
	document.head.innerHTML = '<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">';
	document.body.innerHTML = body;
}

const CLOCK = '<p id="clock" data-bails-on-timer="/p?e=clock.timer" data-bails-timer="1000">12:00</p>';

/** Starts the client on the page, as when it loads. */
async function start(): Promise<void> {
	stop = client.listen();
	await vi.advanceTimersByTimeAsync(0);
}

function hide(hidden: boolean): void {
	Object.defineProperty(document, 'hidden', { value: hidden, configurable: true });
	document.dispatchEvent(new Event('visibilitychange'));
}

beforeEach(() => {
	vi.useFakeTimers();
	server = new Server();
	const environment: Environment = { window, fetch: server.fetch, assign: vi.fn(), reload: vi.fn() };
	client = new Client(environment);
	stop = () => undefined;
});

afterEach(() => {
	stop();
	expect(vi.getTimerCount()).toBe(0);
	hide(false);
	vi.useRealTimers();
	vi.restoreAllMocks();
	document.body.innerHTML = '';
	document.documentElement.className = '';
});

describe('a timer', () => {
	test('ticks at its interval, one tick at a time, the next counted from the answer, without the veil', async () => {
		page(CLOCK);
		await start();

		await vi.advanceTimersByTimeAsync(999);
		expect(server.urls).toEqual([]);
		await vi.advanceTimersByTimeAsync(1);
		expect(server.urls).toEqual(['/p?e=clock.timer']);
		expect(String(server.requests[0].init.body)).toBe('bails-state=7f3a.3&bails-token=tok');
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);

		// A slow answer: no tick piles up behind it.
		await vi.advanceTimersByTimeAsync(5000);
		expect(server.urls.length).toBe(1);
		expect(document.querySelector('.bails-veil')).toBeNull();
		await server.answer({ v: 1, updates: [{ id: 'clock', html: CLOCK.replace('12:00', '12:01') }] });
		expect(document.getElementById('clock')!.textContent).toBe('12:01');

		await vi.advanceTimersByTimeAsync(999);
		expect(server.urls.length).toBe(1);
		await vi.advanceTimersByTimeAsync(1);
		expect(server.urls.length).toBe(2);
		await server.answer();
	});

	test('stops when its element leaves the page or loses the attribute, and starts anew with another interval', async () => {
		page(`${CLOCK}<button id="b" data-bails-on-click="/p?e=b.click">Go</button><div id="box"><p id="other"></p></div>`);
		await start();

		document.getElementById('b')!.click();
		await server.answer({
			v: 1,
			updates: [{ id: 'clock', html: CLOCK.replace('1000', '400') }]
		});
		await vi.advanceTimersByTimeAsync(400);
		expect(server.urls).toEqual(['/p?e=b.click', '/p?e=clock.timer']);
		await server.answer({ v: 1, updates: [{ id: 'clock', html: '<p id="clock">stopped</p>' }] });

		await vi.advanceTimersByTimeAsync(5000);
		expect(server.urls.length).toBe(2);
	});

	test('a tick that waits when its element leaves the page is not sent', async () => {
		page(`${CLOCK}<button id="b" data-bails-on-click="/p?e=b.click">Go</button>`);
		await start();

		document.getElementById('b')!.click();
		await vi.advanceTimersByTimeAsync(1000);
		expect(server.urls).toEqual(['/p?e=b.click']);
		await server.answer({ v: 1, updates: [{ id: 'clock', html: '<p id="clock">gone</p>' }] });

		await vi.advanceTimersByTimeAsync(5000);
		expect(server.urls).toEqual(['/p?e=b.click']);
	});

	test('waits while the page is hidden, and the tick it missed goes once it shows', async () => {
		page(CLOCK);
		await start();

		await vi.advanceTimersByTimeAsync(500);
		hide(true);
		await vi.advanceTimersByTimeAsync(10_000);
		expect(server.urls).toEqual([]);

		hide(false);
		await vi.advanceTimersByTimeAsync(0);
		expect(server.urls).toEqual(['/p?e=clock.timer']);
		await server.answer();
	});

	test('stops when a tick fails', async () => {
		page(CLOCK);
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		await start();

		await vi.advanceTimersByTimeAsync(1000);
		server.requests[0].answer(new Response('no', { status: 500 }));
		await vi.advanceTimersByTimeAsync(10_000);

		expect(server.urls.length).toBe(1);
		document.querySelector<HTMLElement>('.bails-error')?.click();
	});

	test('ticks beside the others of its element, each at its interval, and stops alone', async () => {
		const both = (timers: string): string =>
			`<p id="clock" data-bails-on-timer="/p?e=clock.timer" data-bails-on-timer-2="/p?e=clock.timer-2" data-bails-timer="${timers}"></p>`;
		page(both('1000 timer-2:400 timer-3:200 click:200'));
		await start();

		await vi.advanceTimersByTimeAsync(400);
		expect(server.urls).toEqual(['/p?e=clock.timer-2']);
		await server.answer();
		await vi.advanceTimersByTimeAsync(400);
		expect(server.urls).toEqual(['/p?e=clock.timer-2', '/p?e=clock.timer-2']);

		// The first is due while the second's tick is on its way: it waits its turn, and the answer that stops the
		// second leaves it running.
		await vi.advanceTimersByTimeAsync(300);
		expect(server.urls.length).toBe(2);
		await server.answer({ v: 1, updates: [{ id: 'clock', html: both('1000') }] });
		expect(server.urls.slice(2)).toEqual(['/p?e=clock.timer']);
		await server.answer();
		await vi.advanceTimersByTimeAsync(1000);
		expect(server.urls.slice(2)).toEqual(['/p?e=clock.timer', '/p?e=clock.timer']);
		await server.answer();
	});

	test('that failed stops, and the others of its element go on', async () => {
		page(
			'<p id="clock" data-bails-on-timer="/p?e=clock.timer" data-bails-on-timer-2="/p?e=clock.timer-2" data-bails-timer="1000 timer-2:1500"></p>'
		);
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		await start();

		await vi.advanceTimersByTimeAsync(1000);
		server.requests[0].answer(new Response('no', { status: 500 }));
		await vi.advanceTimersByTimeAsync(5000);

		expect(server.urls).toEqual(['/p?e=clock.timer', '/p?e=clock.timer-2']);
		await server.answer();
		document.querySelector<HTMLElement>('.bails-error')?.click();
	});

	test('stops with the client, and starts none shorter than 100 ms', async () => {
		page(`${CLOCK}<p id="fast" data-bails-on-timer="/p?e=fast.timer" data-bails-timer="99"></p>`);
		await start();

		await vi.advanceTimersByTimeAsync(999);
		stop();
		stop = () => undefined;
		await vi.advanceTimersByTimeAsync(5000);

		expect(server.urls).toEqual([]);
	});
});
