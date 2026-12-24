import { afterEach, beforeEach, describe, expect, type Mock, test, vi } from 'vitest';

import { Client, type Environment } from '../src/client.ts';
import { COOKIE_WAIT, FRAME_LINGER, failureText, fileNameOf, isDownloadUrl, outcomeOf, takeCookie } from '../src/download.ts';
import { Topic } from '../src/topics.ts';

function json(answer: unknown, status = 200): Response {
	return new Response(JSON.stringify(answer), { status, headers: { 'Content-Type': 'application/json' } });
}

/** A fetch whose answers the test gives, one by one, when it wants. */
class Server {
	readonly requests: Array<{ url: string; init: RequestInit; answer(response: Response): void; fail(error: unknown): void }> = [];
	readonly fetch = vi.fn((url: string, init: RequestInit) =>
		new Promise<Response>((resolve, reject) => {
			this.requests.push({ url, init, answer: resolve, fail: reject });
			init.signal?.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')));
		})
	);

	/** The fields of the body of request `n`. */
	body(n: number): Array<[string, string]> {
		return Array.from(new URLSearchParams(String(this.requests[n].init.body)));
	}
}

const KEY = '3f1a9c0d5e7b2468';
const COOKIE = `bails-download-${KEY}`;

let server: Server;
let client: Client;
type Save = (blob: Blob, name: string) => void;
type Open = (url: string) => Window | null;
let environment: Environment & { save: Mock<Save>; open: Mock<Open> };
let stop: () => void;
let topics: Array<[string, ...unknown[]]>;

async function settle(): Promise<void> {
	await vi.advanceTimersByTimeAsync(0);
}

function click(selector: string): void {
	document.querySelector(selector)!.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
}

/** The answer to the export's click, which orders `download`. */
function ordering(download: Record<string, unknown>): Record<string, unknown> {
	return { v: 1, state: '7f3a.4', url: '/orders?s=7f3a.4', download: { id: 'bails-export', ...download } };
}

/** The download in a frame or a window, `mode`, with its key. */
function keyed(mode: string): Record<string, unknown> {
	return { url: `/_bails/download?t=c2VhbGVk&k=${KEY}`, mode, key: KEY };
}

/** Clicks the export and answers with `download`. */
async function order(download: Record<string, unknown>): Promise<void> {
	click('#bails-export');
	server.requests[0].answer(json(ordering(download)));
	await settle();
}

const EXPORT =
	'<a id="bails-export" href="/orders?e=export.click" data-bails-on-click="/orders?e=export.click"' +
	' data-bails-on-downloaded="/orders?e=export.downloaded"' +
	' data-bails-on-download-failed="/orders?e=export.download-failed">Export</a>' +
	'<a id="bails-other" data-bails-on-click="/orders?e=other.click">Other</a>';

beforeEach(() => {
	vi.useFakeTimers();
	server = new Server();
	environment = { window, fetch: server.fetch, assign: vi.fn(), reload: vi.fn(), save: vi.fn<Save>(), open: vi.fn<Open>() };
	client = new Client(environment);
	stop = client.listen();
	history.replaceState(null, '', '/orders');
	document.head.innerHTML = '<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">';
	document.body.innerHTML = EXPORT;
	topics = [];
	client.topics.subscribe('*', (event, ...args) => {
		if (!event.type.startsWith('/dom/')) {
			topics.push([event.type, ...args]);
		}
	});
});

afterEach(() => {
	stop();
	expect(vi.getTimerCount()).toBe(0);
	vi.useRealTimers();
	vi.restoreAllMocks();
	document.body.innerHTML = '';
	document.documentElement.className = '';
	takeCookie(document, COOKIE);
});

describe('a blob', () => {
	test('is fetched, saved under its name, and its component hears it, while the veil stays', async () => {
		await order({ url: '/_bails/download?t=c2VhbGVk' });

		expect(server.requests).toHaveLength(2);
		const { url, init } = server.requests[1];
		expect(url).toBe('/_bails/download?t=c2VhbGVk');
		expect(init).toMatchObject({ credentials: 'same-origin', redirect: 'error' });
		expect(init.method ?? 'GET').toBe('GET');
		expect(document.documentElement.classList.contains('bails-busy')).toBe(true);
		click('#bails-other');
		expect(server.requests).toHaveLength(2);

		server.requests[1].answer(
			new Response('1,10\n2,20', {
				headers: {
					'Content-Type': 'text/csv',
					'Content-Disposition': "attachment; filename=\"A_o.csv\"; filename*=UTF-8''A%C3%B1o.csv"
				}
			})
		);
		await settle();

		expect(environment.save).toHaveBeenCalledOnce();
		const [blob, name] = environment.save.mock.calls[0] as [Blob, string];
		expect(name).toBe('Año.csv');
		expect(await blob.text()).toBe('1,10\n2,20');

		// The download's topics come between the call's after and its success; the click that waits has its init and its queued.
		const waiting: string[] = [Topic.AJAX_CALL_INIT, Topic.AJAX_CALL_QUEUED];
		const names = topics.map(([name]) => String(name)).filter((name) => !waiting.includes(name));
		const at = names.indexOf(Topic.DOWNLOAD_BEFORE);
		expect(names.slice(at - 1, at + 5)).toEqual([
			Topic.AJAX_CALL_AFTER,
			Topic.DOWNLOAD_BEFORE,
			Topic.DOWNLOAD_SUCCESS,
			Topic.AJAX_CALL_SUCCESS,
			Topic.AJAX_CALL_COMPLETE,
			Topic.AJAX_CALL_DONE
		]);
		const before = topics.find(([name]) => name === Topic.DOWNLOAD_BEFORE)!;
		expect(before[2]).toMatchObject({ url: '/_bails/download?t=c2VhbGVk', id: 'bails-export' });

		// The event that tells it goes before the click that waited, with the page's new version.
		expect(server.requests[2].url).toBe('/orders?e=export.downloaded');
		expect(server.body(2)).toEqual([
			['bails-state', '7f3a.4'],
			['bails-token', 'tok']
		]);
		server.requests[2].answer(json({ v: 1, state: '7f3a.5' }));
		await settle();
		expect(server.requests[3].url).toBe('/orders?e=other.click');
	});

	test('that failed is never saved, and its component hears its status and text', async () => {
		await order({ url: '/_bails/download?t=c2VhbGVk' });
		server.requests[1].answer(new Response(`Not Found: no rows\u0007${'é'.repeat(800)}`, { status: 404 }));
		await settle();

		expect(environment.save).not.toHaveBeenCalled();
		const failure = topics.find(([name]) => name === Topic.DOWNLOAD_FAILURE)!;
		expect(failure.slice(3, 4)).toEqual([404]);
		expect(server.requests[2].url).toBe('/orders?e=export.download-failed');
		const fields = new Map(server.body(2));
		expect(fields.get('status')).toBe('404');
		const text = fields.get('text')!;
		expect(text.startsWith('Not Found: no rowsé')).toBe(true);
		expect(new TextEncoder().encode(text).length).toBeLessThanOrEqual(1024);
		expect(document.querySelector('.bails-error')).toBeNull();
	});

	test('that failed without a handler sends bails:error, whose default shows the message', async () => {
		document.getElementById('bails-export')!.removeAttribute('data-bails-on-download-failed');
		const details: unknown[] = [];
		document.addEventListener('bails:error', (event) => details.push((event as CustomEvent).detail), { once: true });

		await order({ url: '/_bails/download?t=c2VhbGVk' });
		server.requests[1].answer(new Response('Gone', { status: 410 }));
		await settle();

		expect(details).toEqual([{ status: 410, download: true }]);
		expect(document.querySelector('.bails-error')).not.toBeNull();
		expect(server.requests).toHaveLength(2);
	});

	test('is fetched below the base path of the page (#199), and not from outside it', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		document.head.insertAdjacentHTML('beforeend', '<meta name="bails-base" content="/shop">');
		await order({ url: '/shop/_bails/download?t=c2VhbGVk' });

		expect(server.requests).toHaveLength(2);
		expect(server.requests[1].url).toBe('/shop/_bails/download?t=c2VhbGVk');
		server.requests[1].answer(new Response('1,10', { headers: { 'Content-Disposition': 'attachment; filename="a.csv"' } }));
		await settle();
		expect(server.requests[2].url).toBe('/orders?e=export.downloaded');
		server.requests[2].answer(json({ v: 1, state: '7f3a.5' }));
		await settle();

		for (const url of ['/_bails/download?t=x', '/shopping/_bails/download?t=x', '/shop/x/_bails/download?t=x']) {
			server.requests.length = 0;
			await order({ url });

			expect(server.requests).toHaveLength(2);
			expect(server.requests[1].url).toBe('/orders?e=export.download-failed');
			server.requests[1].answer(json({ v: 1, state: '7f3a.5' }));
			await settle();
		}
	});

	test('is not fetched when the page names no base path that is right (#199)', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		document.head.insertAdjacentHTML('beforeend', '<meta name="bails-base" content="/shop/">');
		await order({ url: '/shop/_bails/download?t=x' });

		expect(server.requests).toHaveLength(2);
		expect(server.requests[1].url).toBe('/orders?e=export.download-failed');
		expect(new Map(server.body(1)).get('status')).toBe('0');
		server.requests[1].answer(json({ v: 1, state: '7f3a.5' }));
		await settle();
	});

	test('from a URL not under /_bails/download is not fetched, and fails with status 0', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		for (const url of ['https://evil.test/_bails/download?t=x', '//evil.test/_bails/download?t=x', '/_bails/downloads?t=x', '/x']) {
			server.requests.length = 0;
			await order({ url });

			expect(server.requests).toHaveLength(2);
			expect(server.requests[1].url).toBe('/orders?e=export.download-failed');
			expect(new Map(server.body(1)).get('status')).toBe('0');
			server.requests[1].answer(json({ v: 1, state: '7f3a.5' }));
			await settle();
		}
	});
});

describe('a frame', () => {
	test('is hidden, loads the URL, and goes a little after the cookie tells it came, so the browser keeps the file', async () => {
		await order(keyed('frame'));

		const frame = document.querySelector('iframe')!;
		expect(frame.getAttribute('src')).toBe(`/_bails/download?t=c2VhbGVk&k=${KEY}`);
		expect(frame.hidden).toBe(true);
		expect(server.requests).toHaveLength(1);

		document.cookie = `${COOKIE}=200; Path=/`;
		await vi.advanceTimersByTimeAsync(100);

		expect(document.cookie).not.toContain(COOKIE);
		expect(topics.some(([name]) => name === Topic.DOWNLOAD_SUCCESS)).toBe(true);
		expect(server.requests[1].url).toBe('/orders?e=export.downloaded');
		expect(document.querySelector('iframe')).not.toBeNull();
		await vi.advanceTimersByTimeAsync(FRAME_LINGER - 1);
		expect(document.querySelector('iframe')).not.toBeNull();
		await vi.advanceTimersByTimeAsync(1);
		expect(document.querySelector('iframe')).toBeNull();
	});

	test('that failed tells its status and text from the cookie', async () => {
		await order(keyed('frame'));
		document.cookie = `${COOKIE}=404:Not%20Found; Path=/`;
		await vi.advanceTimersByTimeAsync(100);

		expect(document.querySelector('iframe')).toBeNull();
		expect(server.body(1).slice(2)).toEqual([
			['status', '404'],
			['text', 'Not Found']
		]);
	});

	test('whose cookie never comes fails with status 0 after the timeout', async () => {
		client.configure({ timeout: 1000 });
		await order(keyed('frame'));
		await vi.advanceTimersByTimeAsync(999);
		expect(server.requests).toHaveLength(1);

		await vi.advanceTimersByTimeAsync(1);
		expect(document.querySelector('iframe')).toBeNull();
		expect(new Map(server.body(1)).get('status')).toBe('0');
	});

	test("whose cookie never comes fails with status 0 after the ticket's life, even with no timeout", async () => {
		client.configure({ timeout: 0 });
		await order(keyed('frame'));
		await vi.advanceTimersByTimeAsync(COOKIE_WAIT - 1);
		expect(document.querySelector('iframe')).not.toBeNull();
		expect(server.requests).toHaveLength(1);

		await vi.advanceTimersByTimeAsync(1);
		await settle();
		expect(document.querySelector('iframe')).toBeNull();
		expect(new Map(server.body(1)).get('status')).toBe('0');
	});

	test("waits no longer than the ticket's life for its cookie, whatever the timeout", async () => {
		client.configure({ timeout: 10 * COOKIE_WAIT });
		await order(keyed('frame'));
		await vi.advanceTimersByTimeAsync(COOKIE_WAIT);
		await settle();
		expect(document.querySelector('iframe')).toBeNull();
		expect(new Map(server.body(1)).get('status')).toBe('0');
	});

	test('goes when the client stops, and nothing is told', async () => {
		await order(keyed('frame'));
		stop();
		await settle();
		expect(document.querySelector('iframe')).toBeNull();
		expect(server.requests).toHaveLength(1);
		expect(topics.some(([name]) => name === Topic.DOWNLOAD_SUCCESS || name === Topic.DOWNLOAD_FAILURE)).toBe(false);
	});
});

describe('a window', () => {
	test('opens at the URL, and stays after a success', async () => {
		const opened = { close: vi.fn() };
		environment.open.mockReturnValue(opened as unknown as Window);
		await order(keyed('new-window'));

		expect(environment.open).toHaveBeenCalledWith(`/_bails/download?t=c2VhbGVk&k=${KEY}`);
		document.cookie = `${COOKIE}=200; Path=/`;
		await vi.advanceTimersByTimeAsync(100);

		expect(opened.close).not.toHaveBeenCalled();
		expect(server.requests[1].url).toBe('/orders?e=export.downloaded');
	});

	test('closes after a failure', async () => {
		const opened = { close: vi.fn() };
		environment.open.mockReturnValue(opened as unknown as Window);
		await order(keyed('new-window'));
		document.cookie = `${COOKIE}=500:Internal%20Server%20Error; Path=/`;
		await vi.advanceTimersByTimeAsync(100);

		expect(opened.close).toHaveBeenCalledOnce();
		expect(new Map(server.body(1)).get('status')).toBe('500');
	});

	test('closes when its cookie never comes, even with no timeout', async () => {
		client.configure({ timeout: 0 });
		const opened = { close: vi.fn() };
		environment.open.mockReturnValue(opened as unknown as Window);
		await order(keyed('new-window'));
		await vi.advanceTimersByTimeAsync(COOKIE_WAIT);

		expect(opened.close).toHaveBeenCalledOnce();
		expect(new Map(server.body(1)).get('status')).toBe('0');
	});

	test('that the browser refused fails at once', async () => {
		environment.open.mockReturnValue(null);
		await order(keyed('new-window'));
		expect(new Map(server.body(1)).get('status')).toBe('0');
	});

	test('of the page itself goes to the URL, and the page stays', async () => {
		await order(keyed('same-window'));
		expect(environment.assign).toHaveBeenCalledWith(`/_bails/download?t=c2VhbGVk&k=${KEY}`);
		document.cookie = `${COOKIE}=200; Path=/`;
		await vi.advanceTimersByTimeAsync(100);
		expect(server.requests[1].url).toBe('/orders?e=export.downloaded');
	});
});

test('an answer that sends the browser away orders no download', async () => {
	click('#bails-export');
	server.requests[0].answer(json({ v: 1, redirect: '/elsewhere', download: { url: '/_bails/download?t=x' } }));
	await settle();
	expect(environment.assign).toHaveBeenCalledWith('/elsewhere');
	expect(server.requests).toHaveLength(1);
	expect(environment.save).not.toHaveBeenCalled();
});

describe('what the client reads', () => {
	test('a download URL is under /_bails/download, with its query', () => {
		expect(isDownloadUrl('/_bails/download?t=x')).toBe(true);
		for (const url of ['/_bails/download', '/_bails/download/x?t=1', 'http://a/_bails/download?t=x', 7, null]) {
			expect(isDownloadUrl(url)).toBe(false);
		}
	});

	test('a download URL under a base path is below it (#199)', () => {
		expect(isDownloadUrl('/shop/_bails/download?t=x', '/shop')).toBe(true);
		expect(isDownloadUrl('/shop/admin/_bails/download?t=x', '/shop/admin')).toBe(true);
		for (const url of ['/_bails/download?t=x', '/shopping/_bails/download?t=x', '//shop/_bails/download?t=x']) {
			expect(isDownloadUrl(url, '/shop')).toBe(false);
		}
		expect(isDownloadUrl('/_bails/download?t=x', null)).toBe(false);
	});

	test('the outcome of a cookie', () => {
		expect(outcomeOf('200')).toEqual({ ok: true, status: 200, text: '' });
		expect(outcomeOf('404:Not%20Found')).toEqual({ ok: false, status: 404, text: 'Not Found' });
		expect(outcomeOf('410:')).toEqual({ ok: false, status: 410, text: '' });
		expect(outcomeOf('x:%E0%A4%A')).toEqual({ ok: false, status: 0, text: '%E0%A4%A' });
		expect(outcomeOf('5000')).toEqual({ ok: false, status: 0, text: '' });
	});

	test('a failure text loses its control characters and is cut at 1 KiB on a character', () => {
		expect(failureText(' a\u0000b\nc\u009f ')).toBe('abc');
		expect(failureText('x'.repeat(2000))).toHaveLength(1024);
		const cut = failureText('€'.repeat(500));
		expect(cut).toBe('€'.repeat(341));
		expect(failureText('😀'.repeat(300))).toBe('😀'.repeat(256));
	});

	test('the name of a file', () => {
		expect(fileNameOf("attachment; filename=\"A_o.csv\"; filename*=UTF-8''A%C3%B1o.csv")).toBe('Año.csv');
		expect(fileNameOf('attachment; filename="orders.csv"')).toBe('orders.csv');
		expect(fileNameOf('attachment; filename=plain.txt')).toBe('plain.txt');
		expect(fileNameOf("attachment; filename*=UTF-8''..%2F..%2Fetc%2Fpasswd")).toBe('_.._etc_passwd');
		expect(fileNameOf("attachment; filename*=UTF-8''%E0%A4%A; filename=\"kept.csv\"")).toBe('kept.csv');
		expect(fileNameOf('attachment')).toBe('download');
		expect(fileNameOf(null)).toBe('download');
		expect(fileNameOf('attachment; filename="..."')).toBe('download');
	});
});
