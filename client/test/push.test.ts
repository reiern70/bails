import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, type Environment } from '../src/client.ts';
import { FIRST_WAIT, LONGEST_WAIT } from '../src/push.ts';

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

	/** The fields of the body of request `n`, without the tokens. */
	fields(n: number): Array<[string, string]> {
		return Array.from(new URLSearchParams(String(this.requests[n].init.body))).filter(
			([name]) => name !== 'bails-state' && name !== 'bails-token'
		);
	}
}

/** A connection the client opened, which the test makes open, push, break. */
class Events {
	readonly url: URL;
	closed = false;
	readonly #listeners = new Map<string, Array<(event: Event) => void>>();

	constructor(url: string) {
		this.url = new URL(url, 'https://bails.test');
	}

	addEventListener(type: string, listener: (event: Event) => void): void {
		this.#listeners.set(type, [...(this.#listeners.get(type) ?? []), listener]);
	}

	close(): void {
		this.closed = true;
	}

	/** The tokens it was opened with. */
	get tokens(): string[] {
		return this.url.searchParams.getAll('t');
	}

	/** The id of the last push it was opened after. */
	get last(): string | null {
		return this.url.searchParams.get('last');
	}

	open(): void {
		this.#emit(new Event('open'));
	}

	push(push: unknown, id = ''): void {
		this.send(JSON.stringify(push), id);
	}

	/** Sends `data` as it is. */
	send(data: string, id = ''): void {
		this.#emit(new MessageEvent('message', { data, lastEventId: id }));
	}

	break(): void {
		this.#emit(new Event('error'));
	}

	#emit(event: Event): void {
		if (!this.closed) {
			for (const listener of this.#listeners.get(event.type) ?? []) {
				listener(event);
			}
		}
	}
}

let server: Server;
let opened: Events[];
let client: Client;
let stop: () => void;

/** The connection the client opened last. */
function events(): Events {
	return opened[opened.length - 1];
}

async function settle(): Promise<void> {
	await vi.advanceTimersByTimeAsync(0);
}

/** Shows a page of `body`, and starts its client, which connects once the page has loaded. */
function page(body: string): void {
	document.head.innerHTML = '<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">';
	document.body.innerHTML = body;
	stop = client.listen();
}

const BOARD =
	'<div id="bails-notes" data-bails-push="notes~0a~m1 news~0a~m2" data-bails-on-push="/board?e=notes.push">' +
	'<span id="bails-count">0</span></div>' +
	'<p id="bails-badge" data-bails-push="news~0a~m2">New</p>' +
	'<a id="bails-post" href="#" data-bails-on-click="/board?e=post.click">Post</a>';

beforeEach(() => {
	// Every timer is the test's (#72): one the client left running cannot fire in a later test.
	vi.useFakeTimers();
	// The wait before trying again is all of its span.
	vi.spyOn(Math, 'random').mockReturnValue(1);
	server = new Server();
	opened = [];
	const environment: Environment = {
		window,
		fetch: server.fetch,
		assign: vi.fn(),
		reload: vi.fn(),
		events: (url) => {
			const events = new Events(url);
			opened.push(events);
			return events as unknown as EventSource;
		}
	};
	client = new Client(environment);
	stop = () => undefined;
	window.Bails = client.api();
	history.replaceState(null, '', '/board');
});

afterEach(() => {
	// The client stops with its connection open or about to open again, and leaves no timer behind (#72).
	stop();
	expect(opened.every((events) => events.closed)).toBe(true);
	expect(vi.getTimerCount()).toBe(0);
	vi.useRealTimers();
	vi.restoreAllMocks();
	delete window.Bails;
	document.body.innerHTML = '';
	document.documentElement.className = '';
});

describe('the connection', () => {
	test('opens once the page has loaded, with the tokens of its subscriptions, each once', async () => {
		page(BOARD);
		expect(opened).toHaveLength(0);

		await settle();

		expect(opened).toHaveLength(1);
		expect(events().url.pathname).toBe('/_bails/push');
		expect(events().tokens).toEqual(['notes~0a~m1', 'news~0a~m2']);
		expect(events().last).toBeNull();
	});

	test('is not opened by a page that subscribes to nothing', async () => {
		page('<a id="bails-post" href="#" data-bails-on-click="/board?e=post.click">Post</a>');

		await settle();

		expect(opened).toHaveLength(0);
	});

	test('opens again after a while that doubles with each failure, from the last push', async () => {
		page(BOARD);
		await settle();
		events().open();
		events().push({ v: 1 }, 'a1');

		events().break();
		expect(opened[0].closed).toBe(true);
		await vi.advanceTimersByTimeAsync(FIRST_WAIT - 1);
		expect(opened).toHaveLength(1);
		await vi.advanceTimersByTimeAsync(1);
		expect(opened).toHaveLength(2);
		expect(events().last).toBe('a1');

		events().break();
		await vi.advanceTimersByTimeAsync(2 * FIRST_WAIT);
		expect(opened).toHaveLength(3);
		for (let i = 0; i < 8; i++) {
			events().break();
			await vi.advanceTimersByTimeAsync(LONGEST_WAIT);
		}
		expect(opened).toHaveLength(11);

		// Once open, the next failure waits the first while again.
		events().open();
		events().break();
		await vi.advanceTimersByTimeAsync(FIRST_WAIT);
		expect(opened).toHaveLength(12);
		expect(events().last).toBe('a1');
	});

	test('waits half its while at least, so that pages that lost their server come back apart', async () => {
		vi.spyOn(Math, 'random').mockReturnValue(0);
		page(BOARD);
		await settle();

		events().break();
		await vi.advanceTimersByTimeAsync(FIRST_WAIT / 2);

		expect(opened).toHaveLength(2);
	});

	test('opens anew when an answer changes the subscriptions of the page', async () => {
		page(BOARD);
		await settle();
		events().push({ v: 1 }, 'a1');
		await settle();

		document.getElementById('bails-post')!.click();
		server.requests[0].answer(
			json({ v: 1, updates: [{ id: 'bails-badge', html: '<p id="bails-badge" data-bails-push="user:1~0a~m3">Hi</p>' }] })
		);
		await settle();

		expect(opened).toHaveLength(2);
		expect(opened[0].closed).toBe(true);
		expect(events().tokens).toEqual(['notes~0a~m1', 'news~0a~m2', 'user:1~0a~m3']);
		expect(events().last).toBe('a1');
	});

	test('stays as it is when an answer leaves the subscriptions as they were', async () => {
		page(BOARD);
		await settle();

		document.getElementById('bails-post')!.click();
		server.requests[0].answer(json({ v: 1, updates: [{ id: 'bails-count', html: '<span id="bails-count">1</span>' }] }));
		await settle();

		expect(opened).toHaveLength(1);
		expect(events().closed).toBe(false);
	});

	test('closes when the answer takes the last subscription away', async () => {
		page('<p id="bails-badge" data-bails-push="news~0a~m2">New</p><a id="bails-post" href="#" data-bails-on-click="/p">P</a>');
		await settle();

		document.getElementById('bails-post')!.click();
		server.requests[0].answer(json({ v: 1, updates: [{ id: 'bails-badge', html: '<p id="bails-badge">Old</p>' }] }));
		await settle();

		expect(opened).toHaveLength(1);
		expect(events().closed).toBe(true);
	});

	test('ended by the server is not opened again until the subscriptions change', async () => {
		page(BOARD);
		await settle();

		events().push({ v: 1, end: true });
		events().break();
		await vi.advanceTimersByTimeAsync(LONGEST_WAIT);

		expect(opened).toHaveLength(1);
		expect(events().closed).toBe(true);
		expect(vi.getTimerCount()).toBe(0);
	});

	test('of another version of the protocol is ended', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(BOARD);
		await settle();

		events().push({ v: 2, calls: [{ name: 'x' }] });
		await settle();

		expect(events().closed).toBe(true);
		expect(error).toHaveBeenCalledOnce();
	});

	test('closes when the page goes, and opens again when the browser shows it from its cache', async () => {
		page(BOARD);
		await settle();
		events().push({ v: 1 }, 'a1');

		window.dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
		expect(events().closed).toBe(true);
		expect(vi.getTimerCount()).toBe(0);

		window.dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
		expect(opened).toHaveLength(2);
		expect(events().last).toBe('a1');
	});

	test('closes when the client stops, and leaves no timer to open it again (#72)', async () => {
		page(BOARD);
		await settle();
		events().break();
		expect(vi.getTimerCount()).toBe(1);

		stop();

		expect(vi.getTimerCount()).toBe(0);
		await vi.advanceTimersByTimeAsync(LONGEST_WAIT);
		expect(opened).toHaveLength(1);
	});

	test('is closed by a push that leaves the page', async () => {
		page(BOARD);
		await settle();

		events().push({ v: 1, redirect: '/elsewhere' });
		await settle();

		expect(events().closed).toBe(true);
	});
});

describe('a push', () => {
	test('is applied as an answer, with no veil, then gives its messages and fires its topics', async () => {
		page(BOARD);
		await settle();
		const calls: unknown[] = [];
		const messages: unknown[] = [];
		window.Bails!.register('notify', (text: string) => calls.push(text));
		window.Bails!.onMessage((message) => messages.push(message));

		events().push(
			{
				v: 1,
				updates: [{ id: 'bails-count', html: '<span id="bails-count">1</span>' }],
				calls: [{ name: 'notify', args: ['Ana posted'] }],
				messages: [{ reload: 'table' }],
				fire: [{ topic: 'news', data: { from: 'Ana' } }, { topic: 'other' }]
			},
			'a1'
		);
		await settle();

		expect(document.getElementById('bails-count')!.textContent).toBe('1');
		expect(calls).toEqual(['Ana posted']);
		expect(messages).toEqual([{ reload: 'table' }]);
		// Only the element subscribed to the topic with a handler sends its event.
		expect(server.requests.map((request) => request.url)).toEqual(['/board?e=notes.push']);
		expect(server.fields(0)).toEqual([
			['topic', 'news'],
			['data', '{"from":"Ana"}']
		]);
		await vi.advanceTimersByTimeAsync(1_000);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
		expect(document.querySelector('.bails-veil')).toBeNull();
	});

	test('waits for the answer to the request on its way, and those that wait', async () => {
		page(BOARD);
		await settle();

		document.getElementById('bails-post')!.click();
		events().push({ v: 1, updates: [{ id: 'bails-count', html: '<span id="bails-count">7</span>' }] });
		await settle();
		expect(document.getElementById('bails-count')!.textContent).toBe('0');

		server.requests[0].answer(json({ v: 1, updates: [{ id: 'bails-count', html: '<span id="bails-count">1</span>' }] }));
		await settle();

		expect(document.getElementById('bails-count')!.textContent).toBe('7');
	});

	test('of a topic fired again while its event waits gives way to the newer', async () => {
		page(BOARD);
		await settle();

		document.getElementById('bails-post')!.click();
		events().push({ v: 1, fire: [{ topic: 'notes', data: 1 }] });
		events().push({ v: 1, fire: [{ topic: 'notes', data: 2 }] });
		server.requests[0].answer(json({ v: 1 }));
		await settle();

		expect(server.requests).toHaveLength(2);
		expect(server.fields(1)).toEqual([
			['topic', 'notes'],
			['data', '2']
		]);
		server.requests[1].answer(json({ v: 1 }));
		await settle();
		expect(server.requests).toHaveLength(2);
	});

	test('that cannot be applied is logged and dropped, and the next is applied', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(BOARD);
		await settle();

		window.Bails!.onMessage(() => {
			throw new Error('broken');
		});
		events().push({ v: 1, messages: ['x'] });
		events().push({ v: 1, updates: [{ id: 'bails-count', html: '<span id="bails-count">3</span>' }] });
		await settle();

		expect(error).toHaveBeenCalled();
		expect(document.getElementById('bails-count')!.textContent).toBe('3');
		expect(document.querySelector('.bails-error')).toBeNull();
	});

	test('that is not JSON is logged and dropped', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(BOARD);
		await settle();

		events().send('{"v":1,');
		await settle();

		expect(error).toHaveBeenCalledOnce();
		expect(events().closed).toBe(false);
	});
});
