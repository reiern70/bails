/*
 * The end of the page's session (#577): the idle timeout after its last request, and a margin, the page asks the server,
 * waits again for the time the session has left, and goes where the server says once it ended, to a page of its own
 * site only.
 */

import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, type Environment } from '../src/client.ts';
import { EXPIRY_MARGIN, RETRY_WAIT } from '../src/expiry.ts';

function json(answer: unknown, status = 200): Response {
	return new Response(JSON.stringify(answer), { status, headers: { 'Content-Type': 'application/json' } });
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

	/** Answers the last request with `response`, and lets the client apply it. */
	async answer(response: Response): Promise<void> {
		this.requests[this.requests.length - 1].answer(response);
		await vi.advanceTimersByTimeAsync(0);
	}
}

let server: Server;
let assign: ReturnType<typeof vi.fn<(url: string) => void>>;
let client: Client;
let stop: () => void;

const LINK = '<a id="more" href="/p?e=more.click" data-bails-on-click="/p?e=more.click">More</a>';

function page(metas: string): void {
	document.head.innerHTML = `<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">${metas}`;
	document.body.innerHTML = LINK;
}

async function start(): Promise<void> {
	stop = client.listen();
	await vi.advanceTimersByTimeAsync(0);
}

async function pass(seconds: number): Promise<void> {
	await vi.advanceTimersByTimeAsync(seconds * 1_000);
}

beforeEach(() => {
	vi.useFakeTimers();
	server = new Server();
	assign = vi.fn<(url: string) => void>();
	const environment: Environment = { window, fetch: server.fetch, assign, reload: vi.fn() };
	client = new Client(environment);
	stop = () => undefined;
});

afterEach(() => {
	stop();
	expect(vi.getTimerCount()).toBe(0);
	vi.useRealTimers();
	vi.restoreAllMocks();
	document.head.innerHTML = '';
	document.body.innerHTML = '';
});

describe('the end of the session', () => {
	test('is asked about the idle timeout after the page loaded, then the time left, then goes where it is told', async () => {
		page('<meta name="bails-session-expiry" content="30">');
		await start();

		await vi.advanceTimersByTimeAsync(30_000 + EXPIRY_MARGIN - 1);
		expect(server.urls).toEqual([]);
		await vi.advanceTimersByTimeAsync(1);
		expect(server.urls).toEqual(['/_bails/session']);
		expect(server.requests[0].init.credentials).toBe('same-origin');
		expect(server.requests[0].init.method ?? 'GET').toBe('GET');

		await server.answer(json({ left: 10 }));
		await pass(11);
		expect(server.urls).toHaveLength(1);
		await pass(1);
		expect(server.urls).toHaveLength(2);

		await server.answer(json({ redirect: '/logged-out' }));
		expect(assign).toHaveBeenCalledWith('/logged-out');
	});

	test('waits again from the answer of each request of the page', async () => {
		page('<meta name="bails-session-expiry" content="30">');
		await start();
		await pass(20);
		document.getElementById('more')!.click();
		await vi.advanceTimersByTimeAsync(0);
		await server.answer(json({ v: 1 }));

		await pass(30);
		expect(server.urls).toEqual(['/p?e=more.click']);
		await pass(2);
		expect(server.urls).toEqual(['/p?e=more.click', '/_bails/session']);
		await server.answer(json({ left: 600 }));
	});

	test('is asked below the base path', async () => {
		page('<meta name="bails-base" content="/shop"><meta name="bails-session-expiry" content="5">');
		await start();
		await pass(7);
		expect(server.urls).toEqual(['/shop/_bails/session']);
		await server.answer(json({ left: 600 }));
	});

	test('never sends the page to another site', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		for (const redirect of ['//evil.example/', '/\\evil.example/', 'https://evil.example/', 'javascript:alert(1)']) {
			page('<meta name="bails-session-expiry" content="1">');
			await start();
			await pass(3);
			await server.answer(json({ redirect }));
			stop();
		}
		expect(assign).not.toHaveBeenCalled();
		expect(error).toHaveBeenCalledTimes(4);
	});

	test('asks again a minute after a failure, and no more once the server has no such path', async () => {
		page('<meta name="bails-session-expiry" content="1">');
		await start();
		await pass(3);
		await server.answer(json({ error: 'busy' }, 503));

		await pass(RETRY_WAIT / 1_000 - 1);
		expect(server.urls).toHaveLength(1);
		await pass(1);
		expect(server.urls).toHaveLength(2);
		await server.answer(new Response('Not Found', { status: 404 }));

		await pass(3_600);
		expect(server.urls).toHaveLength(2);
	});

	test('is not watched on a page without the meta, and no longer once the client stops', async () => {
		page('');
		await start();
		await pass(3_600);
		expect(server.urls).toEqual([]);
		stop();

		page('<meta name="bails-session-expiry" content="1">');
		await start();
		stop();
		await pass(3_600);
		expect(server.urls).toEqual([]);
	});
});
