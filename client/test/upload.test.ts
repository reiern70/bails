import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, type AjaxCallListener, type Attributes, type Environment } from '../src/client.ts';
import { Topic } from '../src/topics.ts';
import { xhrUpload } from '../src/upload.ts';

function json(answer: unknown, status = 200): Response {
	return new Response(JSON.stringify(answer), { status, headers: { 'Content-Type': 'application/json' } });
}

/** A request sent, whose answer, and the progress of its body, the test gives when it wants. */
interface Sent {
	url: string;
	init: RequestInit;
	progress(loaded: number, total: number): void;
	answer(response: Response): void;
	fail(error: unknown): void;
}

/** The server: what goes by fetch, and what goes by the upload with its progress (#177). */
class Server {
	readonly fetched: Sent[] = [];
	readonly uploaded: Sent[] = [];
	readonly fetch = vi.fn((url: string, init: RequestInit) => this.#take(this.fetched, url, init, () => {}));
	readonly upload = vi.fn((url: string, init: RequestInit, progress: (loaded: number, total: number) => void) =>
		this.#take(this.uploaded, url, init, progress)
	);

	#take(into: Sent[], url: string, init: RequestInit, progress: Sent['progress']): Promise<Response> {
		return new Promise<Response>((resolve, reject) => {
			into.push({ url, init, progress, answer: resolve, fail: reject });
			init.signal?.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')));
		});
	}
}

let server: Server;
let client: Client;
let stop: () => void;
const told: string[] = [];

function page(body: string): void {
	document.head.innerHTML = '<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">';
	document.body.innerHTML = body;
}

/** A form with a file chosen, and a bar of its upload when `bar`. */
function claim(bar: boolean): void {
	page(
		'<form id="claim" data-bails-on-submit="/claim?e=form.submit" data-bails-call-listeners="noted">' +
			'<input name="title" value="Window"><input type="file" name="photo~grant">' +
			(bar ? '<progress id="bar" data-bails-upload-progress hidden></progress>' : '') +
			'<button name="save" value="1">Save</button></form>'
	);
	const photo = new File(['PNG!'.repeat(10)], 'window.png', { type: 'image/png' });
	const data = window.FormData;
	vi.spyOn(window, 'FormData').mockImplementation(function (form?: HTMLFormElement) {
		const made = new data(form);
		if (form) {
			made.set('photo~grant', photo);
		}
		return made;
	} as unknown as typeof FormData);
}

function save(): void {
	document.querySelector('button[name="save"]')!.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
}

function bar(): HTMLProgressElement {
	return document.getElementById('bar') as HTMLProgressElement;
}

function veiled(): boolean {
	return document.querySelector('.bails-veil') !== null;
}

beforeEach(() => {
	vi.useFakeTimers();
	server = new Server();
	const environment: Environment = { window, fetch: server.fetch, upload: server.upload, assign: vi.fn(), reload: vi.fn() };
	client = new Client(environment);
	stop = client.listen();
	told.length = 0;
	const bails = client.api();
	bails.Event.subscribe(Topic.AJAX_CALL_PROGRESS, (_event, attrs: Attributes, loaded: number, total: number) => {
		told.push(`topic ${attrs.e} ${loaded}/${total}`);
	});
	const noted: AjaxCallListener = {
		progress: (_attrs, loaded, total) => void told.push(`listener ${loaded}/${total}`),
		done: () => void told.push('done')
	};
	bails.ajaxCallListener('noted', noted);
	history.replaceState(null, '', '/claim');
});

afterEach(() => {
	stop();
	expect(vi.getTimerCount()).toBe(0);
	vi.useRealTimers();
	vi.restoreAllMocks();
	document.body.innerHTML = '';
	document.documentElement.className = '';
});

describe('the progress of a submit with files (#177)', () => {
	test('the files go by the upload, which tells the call and the topic how much of them went', async () => {
		claim(false);

		save();

		expect(server.fetched).toHaveLength(0);
		expect(server.uploaded).toHaveLength(1);
		const sent = server.uploaded[0];
		expect(sent.url).toBe('/claim?e=form.submit');
		expect(sent.init.headers).toEqual({ 'Bails-Ajax': '1', Accept: 'application/json' });
		const body = sent.init.body as FormData;
		expect(Array.from(body.keys())).toEqual(['bails-state', 'bails-token', 'title', 'photo~grant', 'save']);
		sent.progress(0, 0);
		sent.progress(100, 500);
		sent.progress(500, 500);
		sent.answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);

		expect(told).toEqual([
			'listener 0/0',
			'topic submit 0/0',
			'listener 100/500',
			'topic submit 100/500',
			'listener 500/500',
			'topic submit 500/500',
			'done'
		]);
	});

	test('a submit without files, and any other event, goes by fetch', () => {
		page('<form data-bails-on-submit="/p?e=form.submit"><input name="title" value="x"><button name="go" value="1">Go</button></form>');

		document.querySelector('button')!.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));

		expect(server.fetched).toHaveLength(1);
		expect(server.uploaded).toHaveLength(0);
	});

	test("the form's bar shows how much went, and the veil waits for the last byte", async () => {
		claim(true);
		expect(bar().hidden).toBe(true);

		save();

		expect(bar().hidden).toBe(false);
		expect(bar().hasAttribute('value')).toBe(false);
		await vi.advanceTimersByTimeAsync(1000);
		expect(veiled()).toBe(false);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(true);

		server.uploaded[0].progress(0, 0);
		expect(bar().hasAttribute('value')).toBe(false);
		server.uploaded[0].progress(120, 400);
		expect([bar().value, bar().max]).toEqual([120, 400]);
		await vi.advanceTimersByTimeAsync(1000);
		expect(veiled()).toBe(false);

		server.uploaded[0].progress(400, 400);
		expect([bar().value, bar().max]).toEqual([400, 400]);
		await vi.advanceTimersByTimeAsync(299);
		expect(veiled()).toBe(false);
		await vi.advanceTimersByTimeAsync(1);
		expect(veiled()).toBe(true);

		server.uploaded[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);
		expect(bar().hidden).toBe(true);
		expect(veiled()).toBe(false);
	});

	test('without a bar the veil shows as for any call', async () => {
		claim(false);

		save();
		await vi.advanceTimersByTimeAsync(300);

		expect(veiled()).toBe(true);
	});

	test('a failed upload hides the bar and shows the message', async () => {
		claim(true);
		save();
		server.uploaded[0].progress(10, 400);

		server.uploaded[0].answer(new Response('too large', { status: 413 }));
		await vi.advanceTimersByTimeAsync(1000);

		expect(bar().hidden).toBe(true);
		expect(bar().hasAttribute('value')).toBe(false);
		expect(veiled()).toBe(false);
		expect(document.querySelector('.bails-error')).not.toBeNull();
		expect(told).toEqual(['listener 10/400', 'topic submit 10/400', 'done']);
	});

	test('progress after the client stopped is told to no one', () => {
		claim(true);
		save();
		const sent = server.uploaded[0];

		stop();
		sent.progress(10, 400);

		expect(told).toEqual([]);
		stop = () => {};
	});
});

describe('the actions beside an upload on its way (#804)', () => {
	/** The claim's form, with a bar, a cancel button, and outside it a star beside the upload and one in the queue. */
	function claimWithActions(): void {
		claim(true);
		document.getElementById('claim')!.insertAdjacentHTML(
			'beforeend',
			'<button type="button" id="cancel" data-bails-on-click="/claim?e=cancel.click" data-bails-ajax=\'{"click":{"cu":true}}\'>Cancel</button>'
		);
		document.body.insertAdjacentHTML(
			'beforeend',
			'<div id="side"><a id="star" href="#" data-bails-on-click="/claim?e=star.click" data-bails-ajax=\'{"click":{"bu":true}}\'>Star</a></div>' +
				'<a id="plain" href="#" data-bails-on-click="/claim?e=plain.click">Plain</a>'
		);
	}

	function click(id: string): void {
		document.getElementById(id)!.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
	}

	test('a cancel aborts the upload, runs its failure and done, then goes first', async () => {
		claimWithActions();
		const failed: number[] = [];
		client.api().Event.subscribe(Topic.AJAX_CALL_FAILURE, (_event, attrs: Attributes, _error: unknown, status: number) => {
			failed.push(status);
			told.push(`failure ${attrs.e}`);
		});
		save();
		server.uploaded[0].progress(10, 400);
		click('plain');
		expect(server.fetched).toHaveLength(0);

		click('cancel');
		await vi.advanceTimersByTimeAsync(0);

		expect(failed).toEqual([0]);
		expect(told).toEqual(['listener 10/400', 'topic submit 10/400', 'failure submit', 'done']);
		expect(bar().hidden).toBe(true);
		expect(document.querySelector('.bails-error')).toBeNull();
		expect(server.fetched.map((sent) => sent.url)).toEqual(['/claim?e=cancel.click']);
		server.fetched[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);
		expect(server.fetched.map((sent) => sent.url)).toEqual(['/claim?e=cancel.click', '/claim?e=plain.click']);
		server.fetched[1].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);
	});

	test('a cancel without an upload on its way waits its turn', async () => {
		claimWithActions();

		click('cancel');

		expect(server.fetched.map((sent) => sent.url)).toEqual(['/claim?e=cancel.click']);
		server.fetched[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);
	});

	test('a call beside the upload goes at once, without a veil, and its answer is applied', async () => {
		claimWithActions();
		save();
		server.uploaded[0].progress(10, 400);

		click('star');

		expect(server.fetched.map((sent) => sent.url)).toEqual(['/claim?e=star.click']);
		expect(String(server.fetched[0].init.body)).toContain('bails-state=7f3a.3');
		// It spends no render and makes no version, so the upload's answer keeps the page's whole state (#811).
		expect(String(server.fetched[0].init.body)).toContain('bails-beside=1');
		server.fetched[0].answer(json({ v: 1, updates: [{ id: 'side', html: '<div id="side">Starred</div>' }] }));
		await vi.advanceTimersByTimeAsync(0);
		expect(document.getElementById('side')!.textContent).toBe('Starred');
		expect(veiled()).toBe(false);
		expect(bar().hidden).toBe(false);

		server.uploaded[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);
		expect(told).toEqual(['listener 10/400', 'topic submit 10/400', 'done']);
		expect(bar().hidden).toBe(true);
	});

	test('a call beside waits for the promise its answer\'s function returns, also past the time of its answer (#1604)', async () => {
		claimWithActions();
		client.options.timeout = 500;
		client.register('fade', () => new Promise<void>((resolve) => setTimeout(resolve, 300)));
		save();
		click('star');
		await vi.advanceTimersByTimeAsync(400);
		server.fetched[0].answer(
			json({ v: 1, prepend: [{ name: 'fade' }], updates: [{ id: 'side', html: '<div id="side">Starred</div>' }] })
		);

		await vi.advanceTimersByTimeAsync(299);
		expect(document.getElementById('side')!.textContent).toBe('Star');
		await vi.advanceTimersByTimeAsync(1);
		expect(document.getElementById('side')!.textContent).toBe('Starred');
	});

	test('a call beside that takes the form away aborts the upload, whose answer is not applied', async () => {
		claimWithActions();
		save();

		click('star');
		server.fetched[0].answer(json({ v: 1, updates: [{ id: 'claim', html: '<p id="claim">Gone</p>' }] }));
		await vi.advanceTimersByTimeAsync(0);

		expect(server.uploaded[0].init.signal?.aborted).toBe(true);
		expect(told).toEqual(['done']);
		expect(document.querySelector('.bails-error')).toBeNull();
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
	});

	test('without an upload on its way a call beside waits its turn', async () => {
		claimWithActions();
		click('plain');

		click('star');

		expect(server.fetched.map((sent) => sent.url)).toEqual(['/claim?e=plain.click']);
		server.fetched[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);
		expect(server.fetched.map((sent) => sent.url)).toEqual(['/claim?e=plain.click', '/claim?e=star.click']);
		expect(String(server.fetched[1].init.body)).not.toContain('bails-beside');
		server.fetched[1].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);
	});
});

/** An XMLHttpRequest the test drives: its upload's events, its answer, its failure. */
class FakeXhr extends EventTarget {
	static made: FakeXhr[] = [];
	readonly upload = new EventTarget();
	readonly headers: Array<[string, string]> = [];
	method = '';
	url = '';
	body: unknown;
	status = 0;
	statusText = '';
	responseText = '';
	withCredentials = false;
	aborted = false;
	#responseHeaders = '';

	constructor() {
		super();
		FakeXhr.made.push(this);
	}

	open(method: string, url: string): void {
		this.method = method;
		this.url = url;
	}

	setRequestHeader(name: string, value: string): void {
		this.headers.push([name, value]);
	}

	send(body: unknown): void {
		this.body = body;
	}

	abort(): void {
		this.aborted = true;
		this.dispatchEvent(new Event('abort'));
	}

	getAllResponseHeaders(): string {
		return this.#responseHeaders;
	}

	sent(loaded: number, total: number): void {
		const event = new Event('progress') as Event & { loaded: number; total: number; lengthComputable: boolean };
		Object.assign(event, { loaded, total, lengthComputable: total > 0 });
		this.upload.dispatchEvent(event);
	}

	answer(status: number, text: string, headers: string): void {
		this.status = status;
		this.responseText = text;
		this.#responseHeaders = headers;
		this.upload.dispatchEvent(new Event('load'));
		this.dispatchEvent(new Event('load'));
	}
}

describe('the upload by XMLHttpRequest (#177)', () => {
	const fakeWindow = (): Window & typeof globalThis =>
		({ XMLHttpRequest: FakeXhr, Response, DOMException }) as unknown as Window & typeof globalThis;

	beforeEach(() => {
		FakeXhr.made = [];
	});

	test('it sends as fetch would, tells the bytes that went, and answers with a response', async () => {
		const upload = xhrUpload(fakeWindow());
		const progress: string[] = [];
		const body = new FormData();
		body.append('a', 'b');

		const answer = upload(
			'/claim?e=form.submit',
			{ method: 'POST', headers: { 'Bails-Ajax': '1', Accept: 'application/json' }, body, credentials: 'same-origin' },
			(loaded, total) => void progress.push(`${loaded}/${total}`)
		);
		const xhr = FakeXhr.made[0];
		expect([xhr.method, xhr.url, xhr.withCredentials]).toEqual(['POST', '/claim?e=form.submit', false]);
		expect(xhr.headers).toEqual([
			['accept', 'application/json'],
			['bails-ajax', '1']
		]);
		expect(xhr.body).toBe(body);
		xhr.sent(0, 0);
		xhr.sent(50, 200);
		xhr.sent(50, 200);
		xhr.answer(200, '{"v":1}', 'Content-Type: application/json\r\nX-Other: 1\r\n');
		const response = await answer;

		expect(progress).toEqual(['0/0', '50/200', '200/200']);
		expect(response.status).toBe(200);
		expect(response.headers.get('content-type')).toBe('application/json');
		expect(await response.json()).toEqual({ v: 1 });
	});

	test('an answer without a body, a failure and an abort answer as fetch would', async () => {
		const upload = xhrUpload(fakeWindow());
		const none = upload('/a', { method: 'POST' }, () => {});
		FakeXhr.made[0].answer(204, '', '');
		expect((await none).status).toBe(204);

		const failed = upload('/b', { method: 'POST' }, () => {});
		FakeXhr.made[1].dispatchEvent(new Event('error'));
		await expect(failed).rejects.toBeInstanceOf(TypeError);

		const controller = new AbortController();
		const aborted = upload('/c', { method: 'POST', signal: controller.signal }, () => {});
		controller.abort();
		expect(FakeXhr.made[2].aborted).toBe(true);
		await expect(aborted).rejects.toMatchObject({ name: 'AbortError' });

		controller.abort();
		await expect(upload('/d', { method: 'POST', signal: controller.signal }, () => {})).rejects.toMatchObject({
			name: 'AbortError'
		});
		expect(FakeXhr.made).toHaveLength(3);
	});
});
