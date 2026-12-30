import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, type Environment } from '../src/client.ts';
import { FIRST_WAIT } from '../src/push.ts';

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
}

/** A connection of server-sent events the client opened. */
class Events {
	readonly url: URL;
	closed = false;

	constructor(url: string) {
		this.url = new URL(url, 'https://bails.test');
	}

	addEventListener(): void {}

	close(): void {
		this.closed = true;
	}
}

/** A WebSocket the client opened, which the test makes greet, send frames, break. */
class Socket {
	readonly url: URL;
	closed = false;
	/** The frames the client sent, as JSON. */
	readonly sent: Array<Record<string, unknown>> = [];
	readonly #listeners = new Map<string, Array<(event: Event) => void>>();

	constructor(url: string) {
		this.url = new URL(url);
	}

	addEventListener(type: string, listener: (event: Event) => void): void {
		this.#listeners.set(type, [...(this.#listeners.get(type) ?? []), listener]);
	}

	send(data: string): void {
		if (this.closed) {
			throw new Error('closed');
		}
		this.sent.push(JSON.parse(data));
	}

	close(): void {
		this.closed = true;
	}

	get tokens(): string[] {
		return this.url.searchParams.getAll('t');
	}

	get last(): string | null {
		return this.url.searchParams.get('last');
	}

	/** Its first frame. */
	greet(events = true, v = 1): void {
		this.frame({ v, events });
	}

	frame(frame: unknown): void {
		this.#emit(new MessageEvent('message', { data: JSON.stringify(frame) }));
	}

	/** Closes from the server's side, or the network's. */
	break(): void {
		this.#emit(new Event('error'));
		this.#emit(new Event('close'));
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
let sources: Events[];
let sockets: Socket[];
let environment: Environment;
let client: Client;
let stop: () => void;

/** The socket the client opened last. */
function socket(): Socket {
	return sockets[sockets.length - 1];
}

async function settle(): Promise<void> {
	await vi.advanceTimersByTimeAsync(0);
}

const BOARD =
	'<div id="bails-notes" data-bails-push="notes~0a~m1" data-bails-on-push="/board?e=notes.push">' +
	'<span id="bails-count">0</span></div>' +
	'<a id="bails-post" href="#" data-bails-on-click="/board?e=post.click">Post</a>';

/** Shows a page of an application that takes sockets, and starts its client, which connects once the page loaded. */
function page(body = BOARD, socketMeta = true, base = ''): void {
	document.head.innerHTML =
		'<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">' +
		'<meta name="bails-push-mark" content="1f.2a.~mk">' +
		(base ? `<meta name="bails-base" content="${base}">` : '') +
		(socketMeta ? `<meta name="bails-socket" content="${base}/_bails/socket">` : '');
	document.body.innerHTML = body;
	stop = client.listen();
}

function post(): void {
	document.getElementById('bails-post')!.click();
}

const UPDATED = (count: number, state = '7f3a.4') => ({
	v: 1,
	state,
	updates: [{ id: 'bails-count', html: `<span id="bails-count">${count}</span>` }]
});

beforeEach(() => {
	vi.useFakeTimers();
	vi.spyOn(Math, 'random').mockReturnValue(1);
	server = new Server();
	sources = [];
	sockets = [];
	environment = {
		window,
		fetch: server.fetch,
		assign: vi.fn(),
		reload: vi.fn(),
		events: (url) => {
			const events = new Events(url);
			sources.push(events);
			return events as unknown as EventSource;
		},
		socket: (url) => {
			const socket = new Socket(url);
			sockets.push(socket);
			return socket as unknown as WebSocket;
		}
	};
	client = new Client(environment);
	stop = () => undefined;
	window.Bails = client.api();
	history.replaceState(null, '', '/board');
});

afterEach(() => {
	// The client stops with its socket open or about to open again, and leaves no timer behind (#72).
	stop();
	expect(sockets.every((socket) => socket.closed)).toBe(true);
	expect(sources.every((events) => events.closed)).toBe(true);
	expect(vi.getTimerCount()).toBe(0);
	vi.useRealTimers();
	vi.restoreAllMocks();
	delete window.Bails;
	document.body.innerHTML = '';
	document.head.innerHTML = '';
	document.documentElement.className = '';
});

describe('the socket', () => {
	test('is opened by a page of an application that takes sockets, with the tokens of its subscriptions', async () => {
		page();
		await settle();

		expect(sources).toHaveLength(0);
		expect(sockets).toHaveLength(1);
		expect(socket().url.href).toBe(`ws://${location.host}/_bails/socket?t=notes%7E0a%7Em1&mark=1f.2a.%7Emk`);
		expect(socket().tokens).toEqual(['notes~0a~m1']);
	});

	test('is not opened without the meta element, or when the page\'s scripts keep to server-sent events', async () => {
		page(BOARD, false);
		await settle();
		expect(sockets).toHaveLength(0);
		expect(sources).toHaveLength(1);
		stop();

		document.head.innerHTML = '';
		client = new Client(environment);
		client.configure({ websocket: false });
		page();
		await settle();
		expect(sockets).toHaveLength(0);
		expect(sources).toHaveLength(2);
	});

	test('brings the pushes, applied as those of server-sent events', async () => {
		page();
		await settle();
		socket().greet();

		socket().frame({ id: 'p1', push: { v: 1, updates: [{ id: 'bails-count', html: '<span id="bails-count">5</span>' }] } });
		await settle();

		expect(document.getElementById('bails-count')!.textContent).toBe('5');
	});

	test('takes the page\'s events once it greeted, and its answers are applied as Ajax answers', async () => {
		page();
		await settle();
		socket().greet();

		post();
		await settle();

		expect(server.requests).toHaveLength(0);
		expect(socket().sent).toEqual([{ event: 1, url: '/board?e=post.click', body: 'bails-state=7f3a.3&bails-token=tok' }]);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(true);

		socket().frame({ re: 1, answer: UPDATED(1) });
		await settle();
		expect(document.getElementById('bails-count')!.textContent).toBe('1');
		expect(document.querySelector('meta[name="bails-state"]')!.getAttribute('content')).toBe('7f3a.4');
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);

		post();
		await settle();
		expect(socket().sent[1]).toEqual({ event: 2, url: '/board?e=post.click', body: 'bails-state=7f3a.4&bails-token=tok' });
		socket().frame({ re: 2, answer: UPDATED(2, '7f3a.5') });
		await settle();
		expect(document.getElementById('bails-count')!.textContent).toBe('2');
	});

	test('applies a push that comes while an event is on its way after its answer', async () => {
		page();
		await settle();
		socket().greet();

		post();
		socket().frame({ push: { v: 1, updates: [{ id: 'bails-count', html: '<span id="bails-count">9</span>' }] } });
		await settle();
		expect(document.getElementById('bails-count')!.textContent).toBe('0');

		socket().frame({ re: 1, answer: UPDATED(1) });
		await settle();
		expect(document.getElementById('bails-count')!.textContent).toBe('9');
	});

	test('takes no events before it greets, nor when it says it takes none: they go by Ajax', async () => {
		page();
		await settle();
		post();
		expect(server.requests).toHaveLength(1);
		server.requests[0].answer(json({ v: 1 }));
		await settle();

		socket().greet(false);
		post();
		expect(server.requests).toHaveLength(2);
		server.requests[1].answer(json({ v: 1 }));
		await settle();
		expect(socket().sent).toHaveLength(0);
		stop();

		page();
		await settle();
		socket().greet();
		socket().frame({ events: false });
		post();
		expect(server.requests).toHaveLength(3);
		expect(socket().sent).toHaveLength(0);
	});

	test('takes no event of a form with limits of its own, which may be larger than a frame (#1584)', async () => {
		page(BOARD.replace('post.click', 'post.click&amp;bails-limits=1.v1-9-0-0.mac'));
		await settle();
		socket().greet();
		post();
		expect(server.requests).toHaveLength(1);
		expect(socket().sent).toHaveLength(0);
	});

	test('is told to the server with the events sent by Ajax while it is open (#1118)', async () => {
		page();
		await settle();
		post();
		expect(server.requests[0].init.headers).not.toHaveProperty('Bails-Socket');
		server.requests[0].answer(json({ v: 1 }));
		await settle();

		socket().greet(false);
		post();
		expect(server.requests[1].init.headers).toMatchObject({ 'Bails-Ajax': '1', 'Bails-Socket': '1' });
		server.requests[1].answer(json({ v: 1 }));
		await settle();

		socket().break();
		post();
		expect(server.requests[2].init.headers).not.toHaveProperty('Bails-Socket');
	});

	test('goes to the error page an event that failed names (#1138)', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page();
		await settle();
		socket().greet();
		post();
		socket().frame({ re: 1, error: 500, text: 'Internal Server Error', page: '/_bails/error?e=sealed' });
		await settle();
		expect(environment.assign).toHaveBeenCalledWith('/_bails/error?e=sealed');
		expect(document.querySelector('.bails-error')).toBeNull();
	});

	test('answers an event that failed with its status, which is an error as an Ajax status', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const statuses: number[] = [];
		document.addEventListener('bails:error', (event) => statuses.push((event as CustomEvent).detail.status), { once: true });
		page();
		await settle();
		socket().greet();

		post();
		socket().frame({ re: 1, error: 403, text: 'Forbidden' });
		await settle();

		expect(statuses).toEqual([403]);
		expect(document.querySelector('.bails-error')).not.toBeNull();
		expect(socket().closed).toBe(false);
	});

	test('sets the cookies an answer brought before it applies it', async () => {
		page();
		await settle();
		socket().greet();

		post();
		socket().frame({ re: 1, answer: { v: 1, redirect: '/home' }, cookie: 'sealed+/=' });
		await settle();

		expect(server.requests).toHaveLength(1);
		const { url, init } = server.requests[0];
		expect(url).toBe('/_bails/cookie');
		expect(init.method).toBe('POST');
		expect(init.credentials).toBe('same-origin');
		expect(Array.from(new URLSearchParams(String(init.body)))).toEqual([
			['c', 'sealed+/='],
			['bails-token', 'tok']
		]);
		expect(environment.assign).not.toHaveBeenCalled();

		server.requests[0].answer(new Response(null, { status: 204 }));
		await settle();
		expect(environment.assign).toHaveBeenCalledWith('/home');
	});

	test('is opened, and sets the cookies an answer brought, below the base path of the page (#199)', async () => {
		page(BOARD, true, '/shop');
		await settle();

		expect(socket().url.href).toBe(`ws://${location.host}/shop/_bails/socket?t=notes%7E0a%7Em1&mark=1f.2a.%7Emk`);
		socket().greet();
		post();
		socket().frame({ re: 1, answer: { v: 1, redirect: '/shop/home' }, cookie: 'sealed' });
		await settle();

		expect(server.requests).toHaveLength(1);
		expect(server.requests[0].url).toBe('/shop/_bails/cookie');
		server.requests[0].answer(new Response(null, { status: 204 }));
		await settle();
		expect(environment.assign).toHaveBeenCalledWith('/shop/home');
	});

	test('fails an answer whose cookies were not set', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page();
		await settle();
		socket().greet();

		post();
		socket().frame({ re: 1, answer: UPDATED(1), cookie: 'sealed' });
		await settle();
		server.requests[0].answer(new Response('Forbidden', { status: 403 }));
		await settle();

		expect(document.getElementById('bails-count')!.textContent).toBe('0');
		expect(document.querySelector('.bails-error')).not.toBeNull();
	});

	test('that breaks fails the event on its way, sends the next by Ajax, and opens again after the last push', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page();
		await settle();
		socket().greet();
		socket().frame({ id: 'p1', push: { v: 1 } });
		post();
		await settle();

		socket().break();
		await settle();
		expect(document.querySelector('.bails-error')).not.toBeNull();

		document.querySelector<HTMLElement>('.bails-error')!.click();
		post();
		expect(server.requests).toHaveLength(1);
		server.requests[0].answer(json({ v: 1 }));
		await settle();

		await vi.advanceTimersByTimeAsync(FIRST_WAIT);
		expect(sockets).toHaveLength(2);
		expect(socket().last).toBe('p1');
		expect(socket().url.searchParams.get('mark'), 'the page\'s mark, as over server-sent events (#139)').toBe(
			'1f.2a.~mk'
		);
		expect(sources).toHaveLength(0);
	});

	test('that does not open leaves the page to server-sent events until it is loaded again', async () => {
		page();
		await settle();

		socket().break();
		await settle();

		expect(sources).toHaveLength(1);
		expect(sources[0].url.pathname).toBe('/_bails/push');
		expect(sources[0].url.searchParams.getAll('t')).toEqual(['notes~0a~m1']);

		// Subscriptions that change open server-sent events again, not a socket.
		post();
		server.requests[0].answer(
			json({ v: 1, updates: [{ id: 'bails-notes', html: '<div id="bails-notes" data-bails-push="user:1~0a~m3"></div>' }] })
		);
		await settle();
		expect(sockets).toHaveLength(1);
		expect(sources).toHaveLength(2);
	});

	test('of another version of the protocol leaves the page to server-sent events', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page();
		await settle();

		socket().greet(true, 2);

		expect(socket().closed).toBe(true);
		expect(sources).toHaveLength(1);
	});

	test('ended by the server is not opened again', async () => {
		page();
		await settle();
		socket().greet();

		socket().frame({ push: { v: 1, end: true } });
		await vi.advanceTimersByTimeAsync(60_000);

		expect(sockets).toHaveLength(1);
		expect(socket().closed).toBe(true);
		expect(sources).toHaveLength(0);
	});

	test('fails an event that gets no answer in time, and drops its late answer', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page();
		await settle();
		client.configure({ timeout: 1_000 });
		socket().greet();

		post();
		await vi.advanceTimersByTimeAsync(1_000);
		expect(document.querySelector('.bails-error')).not.toBeNull();

		socket().frame({ re: 1, answer: UPDATED(1) });
		await settle();
		expect(document.getElementById('bails-count')!.textContent).toBe('0');
	});

	test("keeps to an element's Ajax attributes (#186): its channel, its throttle and its timeout", async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const calls = JSON.stringify({ click: { ch: 'post|active', tr: { d: 100 }, rt: 500 } }).replaceAll('"', '&quot;');
		page(BOARD.replace('data-bails-on-click', `data-bails-ajax="${calls}" data-bails-on-click`));
		await settle();
		socket().greet();

		post();
		post();
		await vi.advanceTimersByTimeAsync(100);
		expect(socket().sent).toHaveLength(1);
		post();
		await vi.advanceTimersByTimeAsync(100);
		expect(socket().sent).toHaveLength(1);
		await vi.advanceTimersByTimeAsync(400);

		expect(document.querySelector('.bails-error')).not.toBeNull();
	});
});

describe('the topics of the socket (#152)', () => {
	test('tell its scripts when it opens, what its pushes bring, when it fails and when it closes', async () => {
		page();
		const heard: string[] = [];
		window.Bails!.Event.subscribe('*', (event, value?: unknown) => {
			if (!event.type.startsWith('/ajax/')) {
				heard.push(value === undefined ? event.type : `${event.type} ${JSON.stringify(value)}`);
			}
		});
		const messages: unknown[] = [];
		window.Bails!.onMessage((message) => messages.push(message));
		await settle();

		socket().greet();
		socket().frame({ id: 'p1', push: { v: 1, messages: ['hello'] } });
		await settle();
		socket().break();

		expect(heard).toEqual(['/websocket/open', '/websocket/message "hello"', '/websocket/error', '/websocket/closed']);
		expect(messages).toEqual(['hello']);
		await vi.advanceTimersByTimeAsync(FIRST_WAIT);
	});

	test('tell an event sent over it as any Ajax call\'s, which knows it goes over the socket', async () => {
		page();
		const heard: string[] = [];
		window.Bails!.Event.subscribe('*', (event, attrs?: { socket?: boolean }) => {
			if (event.type.startsWith('/ajax/')) {
				heard.push(`${event.type} ${String(attrs?.socket)}`);
			}
		});
		await settle();
		socket().greet();

		post();
		await settle();
		expect(heard).toEqual([
			'/ajax/call/init undefined',
			'/ajax/call/before undefined',
			'/ajax/call/precondition undefined',
			'/ajax/call/beforeSend true',
			'/ajax/call/after true'
		]);
		socket().frame({ re: 1, answer: UPDATED(1) });
		await settle();

		expect(heard.slice(5)).toEqual(['/ajax/call/success true', '/ajax/call/complete true', '/ajax/call/done true']);
	});

	test('tell no socket closed that never opened: the page keeps to server-sent events', async () => {
		page();
		const heard: string[] = [];
		window.Bails!.Event.subscribe('*', (event) => void heard.push(event.type));
		await settle();

		socket().break();
		await settle();

		expect(heard).toEqual(['/websocket/error']);
		expect(sources).toHaveLength(1);
	});

	test('says that the page is left by a request of its own, where the socket asked for it (#1881)', async () => {
		page(BOARD);
		await settle();
		socket().frame({ v: 1, events: true, leave: true });
		window.dispatchEvent(new PageTransitionEvent('pagehide', { persisted: false }));
		expect(socket().closed).toBe(true);
		expect(server.requests).toHaveLength(1);
		expect(server.requests[0].url).toMatch(/^\/_bails\/push\?t=[^&]+$/);
		expect(server.requests[0].init).toMatchObject({ method: 'POST', keepalive: true });
	});
});
