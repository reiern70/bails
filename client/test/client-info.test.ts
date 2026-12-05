/*
 * What the browser tells of itself (#186): an element with `data-bails-on-client-info` sends its event `client-info`
 * once the page shows it, with the browser's time zone, languages and screen, without the veil; once while the page is
 * shown, so an answer that renders it again does not make it send again, and one an answer adds sends its own.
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

/** The fields of the `n`th request, each a name and a value. */
function fields(n: number): Array<[string, string]> {
	return [...new URLSearchParams(String(server.requests[n].init.body))];
}

const ZONE = '<p id="zone" data-bails-on-client-info="/p?e=zone.client-info">UTC</p>';

beforeEach(() => {
	vi.useFakeTimers();
	server = new Server();
	const environment: Environment = { window, fetch: server.fetch, assign: vi.fn(), reload: vi.fn() };
	client = new Client(environment);
	stop = () => undefined;
});

afterEach(() => {
	stop();
	vi.useRealTimers();
	vi.restoreAllMocks();
	vi.unstubAllGlobals();
	document.body.innerHTML = '';
	document.documentElement.className = '';
});

describe('the client information', () => {
	test('goes once the page loads, with what the browser tells, without the veil', async () => {
		vi.stubGlobal('matchMedia', (query: string) => ({ matches: query.includes('dark') }));
		vi.spyOn(navigator, 'languages', 'get').mockReturnValue(['es-AR', 'en']);
		vi.stubGlobal('Intl', {
			...Intl,
			DateTimeFormat: () => ({ resolvedOptions: () => ({ timeZone: 'America/Argentina/Buenos_Aires' }) }),
		});
		vi.spyOn(Date.prototype, 'getTimezoneOffset').mockReturnValue(180);
		page(ZONE);

		stop = client.listen();
		await vi.advanceTimersByTimeAsync(0);

		expect(server.urls).toEqual(['/p?e=zone.client-info']);
		expect(fields(0)).toEqual([
			['bails-state', '7f3a.3'],
			['bails-token', 'tok'],
			['time-zone', 'America/Argentina/Buenos_Aires'],
			['utc-offset', '-180'],
			['language', 'es-AR'],
			['language', 'en'],
			['screen-width', String(screen.width)],
			['screen-height', String(screen.height)],
			['window-width', String(innerWidth)],
			['window-height', String(innerHeight)],
			['pixel-ratio', String(devicePixelRatio)],
			['dark', 'true'],
			['reduced-motion', 'false'],
			['touch', 'false'],
		]);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
		await vi.advanceTimersByTimeAsync(1000);
		expect(document.querySelector('.bails-veil')).toBeNull();
		await server.answer();
	});

	test('goes once while the page is shown, and an element an answer adds sends its own', async () => {
		page(`${ZONE}<a id="more" href="#" data-bails-on-click="/p?e=more.click">More</a><div id="list"></div>`);
		stop = client.listen();
		await vi.advanceTimersByTimeAsync(0);
		expect(server.urls).toEqual(['/p?e=zone.client-info']);

		// The answer renders the element again, as its handler adds it: it does not send again.
		await server.answer({ v: 1, updates: [{ id: 'zone', html: ZONE.replace('UTC', 'Europe/Madrid') }] });
		expect(document.getElementById('zone')!.textContent).toBe('Europe/Madrid');
		await vi.advanceTimersByTimeAsync(0);
		expect(server.urls).toEqual(['/p?e=zone.client-info']);

		(document.getElementById('more') as HTMLElement).click();
		await vi.advanceTimersByTimeAsync(0);
		expect(server.urls.length).toBe(2);
		await server.answer({
			v: 1,
			updates: [
				{
					id: 'list',
					html: '<div id="list"><p id="size" data-bails-on-client-info="/p?e=size.client-info"></p></div>',
				},
				{ id: 'zone', html: '<p id="zone" data-bails-on-client-info="/p?e=zone.client-info">Asia/Tokyo</p>' },
			],
		});
		expect(server.urls).toEqual(['/p?e=zone.client-info', '/p?e=more.click', '/p?e=size.client-info']);
		await server.answer();
	});

	test('an element without the attribute sends nothing, nor one once the client stopped', async () => {
		page('<p id="plain">UTC</p>');
		stop = client.listen();
		await vi.advanceTimersByTimeAsync(0);
		stop();
		stop = () => undefined;
		document.body.innerHTML = ZONE;
		await vi.advanceTimersByTimeAsync(0);

		expect(server.urls).toEqual([]);
	});
});
