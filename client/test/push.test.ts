import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, REFUSED_KEY, REFUSED_WAIT, type Environment } from '../src/client.ts';
import { WAITING_PUSHES_LIMIT } from '../src/protocol.ts';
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

	/** The page's push mark it was opened with (#139). */
	get mark(): string | null {
		return this.url.searchParams.get('mark');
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

	/** Asks the page to say when it is left (#1881). */
	leave(): void {
		this.#emit(new MessageEvent('leave', { data: '1' }));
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
let environment: Environment;
let client: Client;
let stop: () => void;

/** The connection the client opened last. */
function events(): Events {
	return opened[opened.length - 1];
}

async function settle(): Promise<void> {
	await vi.advanceTimersByTimeAsync(0);
}

/** Shows a page of `body`, with `head` too, and starts its client, which connects once the page has loaded. */
function page(body: string, head = ''): void {
	document.head.innerHTML =
		'<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">' +
		'<meta name="bails-push-mark" content="1f.2a.~mk">' +
		head;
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
	sessionStorage.clear();
	environment = {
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

test('a push waits for the promise a call before its updates returns (#1604)', async () => {
	page(BOARD);
	client.register('fade', () => new Promise<void>((resolve) => setTimeout(resolve, 200)));
	await settle();
	events().open();
	events().push({ v: 1, prepend: [{ name: 'fade' }], updates: [{ id: 'bails-badge', html: '<p id="bails-badge">Old</p>' }] });

	await vi.advanceTimersByTimeAsync(199);
	expect(document.getElementById('bails-badge')!.textContent).toBe('New');
	await vi.advanceTimersByTimeAsync(1);
	expect(document.getElementById('bails-badge')!.textContent).toBe('Old');
});

describe('the connection', () => {
	test('opens once the page has loaded, with the tokens of its subscriptions, each once', async () => {
		page(BOARD);
		expect(opened).toHaveLength(0);

		await settle();

		expect(opened).toHaveLength(1);
		expect(events().url.pathname).toBe('/_bails/push');
		expect(events().tokens).toEqual(['notes~0a~m1', 'news~m2']);
		expect(events().mark).toBe('1f.2a.~mk');
		expect(events().last).toBeNull();
	});

	test('is below the base path of the page (#199)', async () => {
		page(BOARD, '<meta name="bails-base" content="/shop/admin">');

		await settle();

		expect(opened).toHaveLength(1);
		expect(events().url.pathname).toBe('/shop/admin/_bails/push');
		expect(events().tokens).toEqual(['notes~0a~m1', 'news~m2']);
	});

	test('is not opened when the page names no base path that is right, which the console hears once (#199)', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		for (const base of ['/shop/', '//evil.test', '/shop/../x', '/shop%2Fx', '/_bails', '/sh op', 'shop']) {
			page(BOARD, `<meta name="bails-base" content="${base}">`);
			await settle();
			stop();
		}

		expect(opened).toHaveLength(0);
		expect(error).toHaveBeenCalledTimes(1);
		expect(String(error.mock.calls[0][0])).toContain('bails-base');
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
		expect(events().mark, 'the page\'s mark goes with every connection').toBe('1f.2a.~mk');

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

	test("writes the page's part of the tokens once for each set of parameters (#1013)", async () => {
		page('<p data-bails-push="a~0a~0b~n~m1 b~0a~0b~pX~m2">A</p><p data-bails-push="c~0a~0b~n~m3 d~0a~0b~pX~m4">C</p>');
		await settle();

		expect(events().tokens).toEqual(['a~0a~0b~n~m1', 'c~m3', 'b~0a~0b~pX~m2', 'd~m4']);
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
		expect(events().tokens).toEqual(['notes~0a~m1', 'news~m2', 'user:1~m3']);
		expect(events().last).toBe('a1');
	});

	test('of a page that subscribes only once an answer showed a component brings the answer\'s mark (#139)', async () => {
		page('<p id="bails-badge">New</p><a id="bails-post" href="#" data-bails-on-click="/board?e=post.click">Post</a>');
		document.querySelector('meta[name="bails-push-mark"]')!.remove();
		await settle();
		expect(opened).toHaveLength(0);

		document.getElementById('bails-post')!.click();
		const badge = '<p id="bails-badge" data-bails-push="news~0a~m2">New</p>';
		server.requests[0].answer(json({ v: 1, mark: '1f.2b.~new', updates: [{ id: 'bails-badge', html: badge }] }));
		await settle();
		expect(events().mark).toBe('1f.2b.~new');

		// A page that has a mark keeps it, and a push brings none.
		document.getElementById('bails-post')!.click();
		server.requests[1].answer(json({ v: 1, mark: '1f.2c.~newer' }));
		await settle();
		events().push({ v: 1, mark: '1f.2d.~pushed' });
		await settle();
		expect(document.querySelector('meta[name="bails-push-mark"]')!.getAttribute('content')).toBe('1f.2b.~new');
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

		events().push({ v: 2, append: [{ name: 'x' }] });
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

	test('says that the page is left, once for each connection, where the server asked for it (#1881)', async () => {
		page(BOARD);
		await settle();
		const hide = (): boolean => window.dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
		const show = (): boolean => window.dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
		events().open();
		hide();
		expect(server.requests, 'nobody asked').toEqual([]);

		show();
		events().open();
		events().leave();
		hide();
		expect(events().closed).toBe(true);
		expect(server.requests).toHaveLength(1);
		expect(server.requests[0].url).toBe('/_bails/push?t=notes%7E0a%7Em1');
		expect(server.requests[0].init).toMatchObject({ method: 'POST', keepalive: true });
		hide();
		expect(server.requests).toHaveLength(1);

		show();
		events().open();
		events().leave();
		events().push({ v: 1, end: true });
		hide();
		expect(server.requests, 'one the server ended is gone').toHaveLength(1);
	});

	test('one refused as it opened loads the page again, once in a minute, and else tries later (#1882)', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const refused = { v: 1, reload: true, end: true, refused: true };
		sessionStorage.setItem(REFUSED_KEY, String(Date.now()));
		page(BOARD);
		await settle();
		events().open();
		events().push(refused);
		await settle();
		expect(environment.reload).not.toHaveBeenCalled();
		expect(error).toHaveBeenCalledWith('Bails: the server refused the connection for pushes, so the page gets none');
		expect(events().closed).toBe(true);
		await vi.advanceTimersByTimeAsync(LONGEST_WAIT - 1);
		expect(opened).toHaveLength(1);
		await vi.advanceTimersByTimeAsync(1);
		expect(opened).toHaveLength(2);

		vi.setSystemTime(Date.now() + REFUSED_WAIT);
		events().open();
		events().push(refused);
		await settle();
		expect(environment.reload).toHaveBeenCalledTimes(1);
		expect(server.requests, 'nothing is asked, as the answer is known').toEqual([]);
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

	test('a push that sends the browser to another site leaves it no Referer, and one to a script goes nowhere (#372)', async () => {
		page(BOARD);
		await settle();
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);

		events().push({ v: 1, redirect: 'javascript:alert(1)' });
		await settle();
		expect(environment.assign).not.toHaveBeenCalled();
		expect(error).toHaveBeenCalledWith(
			'Bails: the answer sends the browser to "javascript:alert(1)", which is not the URL of a page, so the page stays',
		);
		expect(document.querySelector('meta[name="referrer"]')).toBeNull();

		events().push({ v: 1, redirect: 'https://pay.example/checkout' });
		await settle();
		expect(environment.assign).toHaveBeenCalledWith('https://pay.example/checkout');
		expect(document.querySelector<HTMLMetaElement>('meta[name="referrer"]')?.content).toBe('no-referrer');
	});

	test('the end of the session is followed by a guarded page alone (#793)', async () => {
		page(BOARD);
		await settle();
		events().push({ v: 1, redirect: '/logged-out', sessionEnd: true });
		await settle();
		expect(environment.assign).not.toHaveBeenCalled();

		document.head.append(Object.assign(document.createElement('meta'), { name: 'bails-session-expiry', content: '600' }));
		events().push({ v: 1, redirect: '/logged-out', sessionEnd: true });
		await settle();
		expect(environment.assign).toHaveBeenCalledWith('/logged-out');
	});

	test('is closed by a push that leaves the page', async () => {
		page(BOARD);
		await settle();

		events().push({ v: 1, redirect: '/elsewhere' });
		await settle();

		expect(events().closed).toBe(true);
	});
});

describe('a connection that fails before it opens (#139)', () => {
	/** Breaks the connection before it opened, and answers the request that asks why with `status`. */
	async function refuse(status: number): Promise<void> {
		page(BOARD);
		await settle();
		events().break();
		expect(server.requests).toHaveLength(1);
		const asked = server.requests[0];
		expect(asked.url).toBe(`${events().url.pathname}${events().url.search}`);
		expect(new Headers(asked.init.headers).get('Accept')).toBe('text/event-stream');
		asked.answer(new Response(null, { status }));
		await settle();
	}

	test('loads the page again when the server refused it, as it refuses tokens of a session that ended', async () => {
		await refuse(403);

		expect(environment.reload).toHaveBeenCalledTimes(1);
		expect(server.requests[0].init.signal!.aborted, 'nothing more of it is read').toBe(true);
		expect(vi.getTimerCount(), 'it does not try again').toBe(0);
		expect(Number(sessionStorage.getItem(REFUSED_KEY))).toBe(Date.now());
	});

	test('does not load the page again a minute after a page of the tab did, so a page never loops', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		sessionStorage.setItem(REFUSED_KEY, String(Date.now() - REFUSED_WAIT + 1));

		await refuse(403);

		expect(environment.reload).not.toHaveBeenCalled();
		expect(error).toHaveBeenCalledWith('Bails: the server refused the connection for pushes, so the page gets none');
		expect(vi.getTimerCount(), 'it keeps trying').toBe(1);
	});

	test('keeps trying when the server did not refuse it, and asks once until one opens', async () => {
		await refuse(503);

		expect(environment.reload).not.toHaveBeenCalled();
		await vi.advanceTimersByTimeAsync(FIRST_WAIT);
		expect(opened).toHaveLength(2);
		events().break();
		expect(server.requests).toHaveLength(1);
		await vi.advanceTimersByTimeAsync(2 * FIRST_WAIT);
		events().open();
		events().break();
		expect(server.requests, 'one that opened and broke is no refusal').toHaveLength(1);
	});

	test('asks again when it fails to open again after it opened, as the server closes it to ask the rule anew (#297)', async () => {
		await refuse(503);
		await vi.advanceTimersByTimeAsync(FIRST_WAIT);
		events().open();
		events().break();
		await vi.advanceTimersByTimeAsync(FIRST_WAIT);
		expect(opened).toHaveLength(3);

		events().break();
		expect(server.requests).toHaveLength(2);
		server.requests[1].answer(new Response(null, { status: 403 }));
		await settle();

		expect(environment.reload).toHaveBeenCalledTimes(1);
	});

	test('asks nothing more once the client stopped', async () => {
		page(BOARD);
		await settle();
		events().break();

		stop();

		expect(server.requests[0].init.signal!.aborted).toBe(true);
		await settle();
		expect(environment.reload).not.toHaveBeenCalled();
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
				append: [{ name: 'notify', args: ['Ana posted'] }],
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

	test('of a topic fired again with other data while its event waits goes after it', async () => {
		page(BOARD);
		await settle();

		document.getElementById('bails-post')!.click();
		events().push({ v: 1, fire: [{ topic: 'notes', data: { order: [2, 1] } }] });
		events().push({ v: 1, fire: [{ topic: 'notes', data: { changed: [7] } }] });
		events().push({ v: 1, fire: [{ topic: 'notes' }] });
		server.requests[0].answer(json({ v: 1 }));
		await settle();
		for (const [index, data] of ['{"order":[2,1]}', '{"changed":[7]}', null].entries()) {
			expect(server.fields(index + 1)).toEqual([['topic', 'notes'], ...(data ? [['data', data]] : [])]);
			server.requests[index + 1].answer(json({ v: 1 }));
			await settle();
		}
		expect(server.requests).toHaveLength(4);
	});

	test('of a topic fired while too many of its events wait drops the oldest', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(BOARD);
		await settle();

		document.getElementById('bails-post')!.click();
		events().push({
			v: 1,
			fire: Array.from({ length: WAITING_PUSHES_LIMIT + 1 }, (_, data) => ({ topic: 'notes', data }))
		});
		server.requests[0].answer(json({ v: 1 }));
		await settle();
		for (let index = 1; index <= WAITING_PUSHES_LIMIT; index++) {
			expect(server.fields(index)).toEqual([
				['topic', 'notes'],
				['data', String(index)]
			]);
			server.requests[index].answer(json({ v: 1 }));
			await settle();
		}
		expect(server.requests).toHaveLength(WAITING_PUSHES_LIMIT + 1);
		expect(error).toHaveBeenCalledOnce();
	});

	test('of a topic fired again with the same data while its event waits gives way to the newer', async () => {
		page(BOARD);
		await settle();

		document.getElementById('bails-post')!.click();
		events().push({ v: 1, fire: [{ topic: 'notes', data: 2 }] });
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

describe('the topics of the connection (#152)', () => {
	test('tell its scripts when it opens, what its pushes bring and when it closes', async () => {
		page(BOARD);
		const heard: string[] = [];
		window.Bails!.Event.subscribe('*', (event, value?: unknown) =>
			heard.push(value === undefined ? event.type : `${event.type} ${JSON.stringify(value)}`)
		);
		const messages: unknown[] = [];
		window.Bails!.onMessage((message) => messages.push(message));
		await settle();

		events().open();
		events().push({ v: 1, messages: ['one', { two: 2 }] }, 'a1');
		await settle();
		events().break();
		await vi.advanceTimersByTimeAsync(FIRST_WAIT);
		events().open();
		events().push({ v: 1, end: true }, 'a2');
		await settle();

		expect(heard).toEqual([
			'/push/open',
			'/push/message "one"',
			'/push/message {"two":2}',
			'/push/closed',
			'/push/open',
			'/push/closed'
		]);
		expect(messages).toEqual(['one', { two: 2 }]);
	});

	test('do not tell a connection closed that never opened, nor anything once the client stopped', async () => {
		page(BOARD);
		const heard: string[] = [];
		window.Bails!.Event.subscribe('*', (event) => void heard.push(event.type));
		await settle();

		events().break();
		await vi.advanceTimersByTimeAsync(FIRST_WAIT);
		events().open();
		stop();

		expect(heard).toEqual(['/push/open']);
	});

	test('mark the root element of the page while the connection is open (#413)', async () => {
		page(BOARD);
		await settle();
		const root = document.documentElement;
		expect(root.hasAttribute('data-bails-connected')).toBe(false);

		events().open();
		expect(root.hasAttribute('data-bails-connected')).toBe(true);
		events().break();
		expect(root.hasAttribute('data-bails-connected')).toBe(false);
		await vi.advanceTimersByTimeAsync(FIRST_WAIT);
		events().open();
		expect(root.hasAttribute('data-bails-connected')).toBe(true);
		events().push({ v: 1, end: true }, 'a1');
		await settle();
		expect(root.hasAttribute('data-bails-connected')).toBe(false);
	});
});
