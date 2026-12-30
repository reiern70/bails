import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, type Environment } from '../src/client.ts';
import { linkEventUrl } from '../src/protocol.ts';
import { Topic } from '../src/topics.ts';

/** An answer of the protocol's fixtures, docs/ajax/<name>.json. */
function fixture(name: string): unknown {
	return JSON.parse(readFileSync(join(import.meta.dirname, `../../docs/ajax/${name}.json`), 'utf8'));
}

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

let server: Server;
let client: Client;
let environment: Environment;
let stop: () => void;

/** Lets the client read the answers given so far, and apply them; the timers that are due fire. */
async function settle(): Promise<void> {
	await vi.advanceTimersByTimeAsync(0);
}

function page(body: string): void {
	document.head.innerHTML = '<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">';
	document.body.innerHTML = body;
}

function click(selector: string): boolean {
	const element = document.querySelector(selector)!;
	return element.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
}

function type(selector: string, value: string): void {
	const input = document.querySelector<HTMLInputElement>(selector)!;
	input.value = value;
	input.dispatchEvent(new Event('input', { bubbles: true }));
}

const COUNTER =
	'<span id="bails-count">4</span>' +
	'<a id="bails-increment" href="/counter?e=increment.click" data-bails-on-click="/counter?e=increment.click">+1</a>' +
	'<form id="bails-form" data-bails-on-submit="/counter?e=form.submit">' +
	'<input id="bails-form:name" name="name" value="An" data-bails-on-input="/counter?e=form:name.input">' +
	'<button name="save" value="1">Save</button></form>';

beforeEach(() => {
	// Every timer is the test's (#72): one the client left running cannot fire in a later test.
	vi.useFakeTimers();
	server = new Server();
	environment = { window, fetch: server.fetch, assign: vi.fn(), reload: vi.fn() };
	client = new Client(environment);
	stop = client.listen();
	history.replaceState(null, '', '/counter');
});

afterEach(() => {
	// The client stops with whatever the test left waiting or on its way, and leaves no timer behind (#72).
	stop();
	expect(vi.getTimerCount()).toBe(0);
	vi.useRealTimers();
	vi.restoreAllMocks();
	document.body.innerHTML = '';
	document.documentElement.className = '';
});

describe('events', () => {
	test('a click on a link posts its event with the tokens, instead of following it', () => {
		page(COUNTER);

		expect(click('#bails-increment')).toBe(false);

		expect(server.requests).toHaveLength(1);
		const { url, init } = server.requests[0];
		expect(url).toBe('/counter?e=increment.click');
		expect(init.method).toBe('POST');
		expect(init.headers).toMatchObject({
			'Bails-Ajax': '1',
			'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8'
		});
		expect(server.body(0)).toEqual([
			['bails-state', '7f3a.3'],
			['bails-token', 'tok']
		]);
	});

	test('a call sends the id of the focused element, capped in length, when it has one (#1164)', async () => {
		page(
			`${COUNTER}<input id="name"><input id="${'x'.repeat(1025)}" class="long"><input class="none">`
		);
		const focused = async (selector: string) => {
			document.querySelector<HTMLElement>(selector)!.focus();
			const call = server.requests.length;
			click('#bails-increment');
			server.requests[call].answer(json({ v: 1, state: '7f3a.4~R2' }));
			await settle();
			return server.body(call).filter(([name]) => name === 'bails-focus');
		};

		expect(await focused('#name')).toEqual([['bails-focus', 'name']]);
		expect(await focused('.long')).toEqual([]);
		expect(await focused('.none')).toEqual([]);
	});

	test('the closest element with the event\'s attribute sends it', () => {
		page('<div data-bails-on-click="/p?e=card.click"><p><span id="inner">x</span></p></div><p id="outside">y</p>');

		expect(click('#inner')).toBe(true);
		click('#outside');

		expect(server.requests.map((request) => request.url)).toEqual(['/p?e=card.click']);
	});

	test('an event a script has cancelled is not sent', () => {
		page(COUNTER);
		document.getElementById('bails-increment')!.addEventListener('click', (event) => event.preventDefault());

		click('#bails-increment');

		expect(server.requests).toHaveLength(0);
	});

	test('a submit whose form holds a file sends it as multipart/form-data, the tokens first (#66)', () => {
		page(
			'<form data-bails-on-submit="/p?e=form.submit">' +
				'<input name="title" value="Trip"><input type="file" name="photo"><input type="file" name="none">' +
				'<input type="hidden" name="kept" value="0a1b"><button name="go" value="save">Save</button></form>'
		);
		const photo = new File(['PNG!'], 'beach.png', { type: 'image/png' });
		const input = document.querySelector<HTMLInputElement>('input[name="photo"]')!;
		Object.defineProperty(input, 'files', { value: [photo], configurable: true });
		const data = window.FormData;
		vi.spyOn(window, 'FormData').mockImplementation(function (form?: HTMLFormElement) {
			const made = new data(form);
			if (form) {
				made.set('photo', photo);
			}
			return made;
		} as unknown as typeof FormData);

		click('button[value="save"]');

		const { init } = server.requests[0];
		expect(init.headers).toEqual({ 'Bails-Ajax': '1', Accept: 'application/json' });
		const body = init.body as FormData;
		expect(body).toBeInstanceOf(data);
		const sent = Array.from(body.entries()).map(([name, value]) => [
			name,
			typeof value === 'string' ? value : `file ${value.name} ${value.size}`
		]);
		expect(sent).toEqual([
			['bails-state', '7f3a.3'],
			['bails-token', 'tok'],
			['title', 'Trip'],
			['photo', 'file beach.png 4'],
			['kept', '0a1b'],
			['go', 'save']
		]);
	});

	test('an event that submits a form sends the fields of the form it names, wherever its element is (#1154)', () => {
		page(
			'<form id="other"><input name="title" value="No">' +
				`<input id="far" name="far" data-bails-on-click="/p?e=form.submit" data-bails-ajax='{"click":{"f":"form","ep":[["~far","click"]]}}'></form>` +
				'<form id="form" data-bails-on-submit="/p?e=form.submit"><input name="title" value="Trip"></form>'
		);

		click('#far');

		expect(server.requests.map((request) => request.url)).toEqual(['/p?e=form.submit']);
		expect(server.body(0)).toEqual([
			['bails-state', '7f3a.3'],
			['bails-token', 'tok'],
			['title', 'Trip'],
			['~far', 'click']
		]);
	});

	test("a submit sends the page's tokens, not the form's hidden ones, which may be older (#131)", () => {
		page(
			'<form data-bails-on-submit="/p?e=form.submit">' +
				'<input type="hidden" name="bails-state" value="7f3a.1"><input type="hidden" name="bails-token" value="old">' +
				'<input name="title" value="Trip"><button name="go" value="save">Save</button></form>'
		);

		click('button[value="save"]');

		expect(server.body(0)).toEqual([
			['bails-state', '7f3a.3'],
			['bails-token', 'tok'],
			['title', 'Trip'],
			['go', 'save']
		]);
	});

	test('a submit whose file inputs hold no file stays a urlencoded form', () => {
		page(
			'<form data-bails-on-submit="/p?e=form.submit">' +
				'<input name="title" value="Trip"><input type="file" name="photo"><button name="go" value="save">Save</button></form>'
		);

		click('button[value="save"]');

		expect(server.requests[0].init.headers).toMatchObject({
			'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8'
		});
		expect(server.body(0)).toEqual([
			['bails-state', '7f3a.3'],
			['bails-token', 'tok'],
			['title', 'Trip'],
			['go', 'save']
		]);
	});

	test('a submit sends the form\'s fields and the button that submitted it', () => {
		page(
			'<form data-bails-on-submit="/p?e=form.submit">' +
				'<input name="name" value="Ana"><input type="checkbox" name="news" value="yes" checked>' +
				'<input type="checkbox" name="terms"><select name="size"><option>S</option><option selected>M</option></select>' +
				'<button name="go" value="save">Save</button><button name="go" value="cancel">Cancel</button></form>'
		);
		let prevented = false;
		document.addEventListener('submit', (event) => (prevented = event.defaultPrevented), { once: true });

		click('button[value="save"]');

		expect(prevented).toBe(true);
		expect(server.body(0)).toEqual([
			['bails-state', '7f3a.3'],
			['bails-token', 'tok'],
			['name', 'Ana'],
			['news', 'yes'],
			['size', 'M'],
			['go', 'save']
		]);
	});

	test('a button that posts the page leaves its submit to the browser, the others still go by Ajax (#471)', () => {
		page(
			'<form action="/p" method="post" data-bails-on-submit="/p?e=form.submit"><input name="name" value="Ana">' +
				'<button name="post" data-bails-page-submit="">Post</button><button name="send">Send</button></form>'
		);
		const prevented: boolean[] = [];
		const record = (event: Event): void => {
			prevented.push(event.defaultPrevented);
			event.preventDefault();
		};
		window.addEventListener('submit', record);

		click('button[name="post"]');
		expect(prevented).toEqual([false]);
		expect(server.requests).toHaveLength(0);

		click('button[name="send"]');
		window.removeEventListener('submit', record);
		expect(prevented).toEqual([false, true]);
		expect(server.requests).toHaveLength(1);
	});

	/** A form with a form inside it, which renders as a `<div>` (#142); the outer form's button comes first. */
	const NESTED =
		'<form data-bails-on-submit="/p?e=outer.submit">' +
		'<input name="name" value="Ana"><button name="save" value="1">Save</button>' +
		'<div data-bails-on-submit="/p?e=outer:inner.submit">' +
		'<input id="note" name="inner:note" value="Hi"><button name="inner:add" value="2">Add</button></div>' +
		'<div data-bails-on-submit="/p?e=outer:plain.submit"><input id="plain" name="plain:text" value="x"></div>' +
		'<input id="after" name="after" value="Lee"></form>';

	function enter(selector: string): boolean {
		const field = document.querySelector(selector)!;
		return !field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
	}

	test('a button of a form inside the form submits that form, with every field of the <form> (#142)', () => {
		page(NESTED);

		click('button[name="inner:add"]');

		expect(server.requests[0].url).toBe('/p?e=outer:inner.submit');
		expect(server.body(0)).toEqual([
			['bails-state', '7f3a.3'],
			['bails-token', 'tok'],
			['name', 'Ana'],
			['inner:note', 'Hi'],
			['plain:text', 'x'],
			['after', 'Lee'],
			['inner:add', '2']
		]);
	});

	test('Enter in a field of a form inside the form submits that form, with its first button (#142)', () => {
		page(NESTED);

		expect(enter('#note')).toBe(true);

		expect(server.requests.map((request) => request.url)).toEqual(['/p?e=outer:inner.submit']);
		expect(server.body(0).at(-1)).toEqual(['inner:add', '2']);
	});

	test('Enter in a field of a form inside the form without buttons submits that form without one (#142)', () => {
		page(NESTED);

		expect(enter('#plain')).toBe(true);

		expect(server.requests.map((request) => request.url)).toEqual(['/p?e=outer:plain.submit']);
		expect(server.body(0).map(([name]) => name)).not.toContain('save');
	});

	test("Enter in a field of the outer form is the browser's (#142)", () => {
		page(NESTED);

		expect(enter('#after')).toBe(false);

		expect(server.requests).toEqual([]);
	});

	test('a change sends the control\'s name and value', () => {
		page(
			'<select name="size" data-bails-on-change="/p?e=size.change"><option>S</option><option>M</option></select>' +
				'<div data-bails-on-change="/p?e=terms.change"><input type="checkbox" name="terms" value="ok"></div>'
		);
		const select = document.querySelector('select')!;
		select.value = 'M';
		select.dispatchEvent(new Event('change', { bubbles: true }));

		expect(server.body(0).slice(2)).toEqual([['size', 'M']]);
	});

	test('an unchecked box sends no value', async () => {
		page('<div data-bails-on-change="/p?e=terms.change"><input type="checkbox" name="terms" value="ok"></div>');
		const box = document.querySelector('input')!;
		box.dispatchEvent(new Event('change', { bubbles: true }));

		expect(server.body(0).slice(2)).toEqual([]);
	});
});

describe('links that hold their event (#140)', () => {
	/** A link of a page: its event's attribute has no value, its `href` holds the event with its key. */
	const LINK =
		'<span id="count">4</span>' +
		'<a id="more" href="/c?q=a%26b&amp;s=7f3a.3~R1&amp;e=rows:7:more.click~k3Y-_" data-bails-on-click>+1</a>';

	test("the event's URL its href holds is the server's, for each link of the protocol's fixture", () => {
		for (const { href, url } of fixture('link-event-urls') as Array<{ href: string; url: string | null }>) {
			expect(linkEventUrl(href), href).toBe(url);
		}
	});

	test("a click on a link whose attribute has no value posts the event its href holds, with the page's tokens", () => {
		page(LINK);

		expect(click('#more')).toBe(false);

		expect(server.requests.map((request) => request.url)).toEqual(['/c?q=a%26b&e=rows:7:more.click']);
		expect(server.requests[0].init.method).toBe('POST');
		expect(server.body(0)).toEqual([
			['bails-state', '7f3a.3'],
			['bails-token', 'tok']
		]);
	});

	test("after an answer, the link posts the same URL with the answer's state", async () => {
		page(LINK);

		click('#more');
		server.requests[0].answer(json({ v: 1, state: '7f3a.4~R2' }));
		await settle();
		click('#more');

		expect(document.getElementById('more')!.getAttribute('href')).toBe('/c?q=a%26b&s=7f3a.4~R2&e=rows:7:more.click~k3Y-_');
		expect(server.requests[1].url).toBe('/c?q=a%26b&e=rows:7:more.click');
		expect(server.body(1)).toEqual([
			['bails-state', '7f3a.4~R2'],
			['bails-token', 'tok']
		]);
	});

	test('a script fires the click of such a link at the same URL', () => {
		page(LINK);

		expect(client.api().fire(document.getElementById('more')!, 'click')).toBe(true);

		expect(server.requests.map((request) => request.url)).toEqual(['/c?q=a%26b&e=rows:7:more.click']);
	});

	test("without a URL of the page's own origin with an event and its key, the click is the browser's", () => {
		page(
			'<a id="elsewhere" href="https://elsewhere.example/c?s=7f3a.3&amp;e=more.click~k" data-bails-on-click>x</a>' +
				'<a id="keyless" href="/c?s=7f3a.3&amp;e=more.click" data-bails-on-click>x</a>' +
				'<a id="none" data-bails-on-click>x</a>' +
				'<button id="button" data-bails-on-click>x</button>'
		);

		// Whether the client left each click to the browser, which then does not follow the link in the test.
		const left: boolean[] = [];
		const browser = (event: Event): void => {
			left.push(!event.defaultPrevented);
			event.preventDefault();
		};
		window.addEventListener('click', browser);
		try {
			for (const id of ['elsewhere', 'keyless', 'none', 'button']) {
				click(`#${id}`);
			}
		} finally {
			window.removeEventListener('click', browser);
		}

		expect(left).toEqual([true, true, true, true]);
		expect(server.requests).toHaveLength(0);
	});
});

describe('links that leave a long state to the client (#999)', () => {
	const LINKS =
		'<a id="more" href="/c?q=a&amp;e=more.click~k3Y-_" data-bails-on-click><b>+</b></a>' +
		'<a id="plain" href="/c?q=a">x</a><a id="own" href="/c?s=1.1&amp;e=x.click~k">x</a>';

	test('a link gets the state as the browser is about to open or copy it, and the state of each version', async () => {
		page(LINKS);
		const more = document.getElementById('more')!;
		const press = (selector: string): boolean =>
			document.querySelector(selector)!.dispatchEvent(new Event('pointerdown', { bubbles: true }));

		press('#more b');
		press('#plain');
		press('#own');

		expect(more.getAttribute('href')).toBe('/c?q=a&e=more.click~k3Y-_&s=7f3a.3');
		expect(document.getElementById('plain')!.getAttribute('href')).toBe('/c?q=a');
		expect(document.getElementById('own')!.getAttribute('href')).toBe('/c?s=1.1&e=x.click~k');

		click('#more');
		expect(server.requests[0].url).toBe('/c?q=a&e=more.click');
		server.requests[0].answer(json({ v: 1, state: '7f3a.4~R2' }));
		await settle();
		press('#more');

		expect(more.getAttribute('href')).toBe('/c?q=a&e=more.click~k3Y-_&s=7f3a.4~R2');
	});

	test("a link to a component's resource gets the version of the state the page has now", async () => {
		page(
			LINKS +
				'<a id="file" href="/c?q=a&amp;r=x.file&amp;s=#top">x</a><a id="held" href="/c?s=1.1&amp;r=x.file">x</a>' +
				'<a id="search" href="/find?s=">x</a><a id="other" href="https://other.example/c?r=x.file&amp;s=">x</a>'
		);
		const href = (id: string): string | null => {
			const link = document.getElementById(id)!;
			link.dispatchEvent(new Event('pointerdown', { bubbles: true }));
			return link.getAttribute('href');
		};

		expect(href('file')).toBe('/c?q=a&r=x.file&s=7f3a.3#top');
		expect(href('held')).toBe('/c?s=1.1&r=x.file');
		expect(href('search')).toBe('/find?s=');
		expect(href('other')).toBe('https://other.example/c?r=x.file&s=');

		click('#more');
		server.requests[0].answer(json({ v: 1, state: '7f3a.4~R2' }));
		await settle();

		expect(href('file')).toBe('/c?q=a&r=x.file&s=7f3a.4#top');
	});

	test("an answer's base gets the version of its state, without the render, in the address bar", async () => {
		page(LINKS);

		click('#more');
		server.requests[0].answer(json({ v: 1, state: 'a~b+c~R2', base: '/counter?q=a' }));
		await settle();

		expect(location.pathname + location.search).toBe('/counter?q=a&s=a~b%2Bc');
		expect(document.querySelector('meta[name="bails-state"]')!.getAttribute('content')).toBe('a~b+c~R2');
	});
});

describe('events fired by scripts', () => {
	const TABLE =
		'<table id="bails-people" data-bails-on-action="/people?e=people.action">' +
		'<tr data-key="42"><td><a id="greet" data-dt-action="greet">Greet</a></td></tr></table>' +
		'<p id="outside">x</p>';

	test('a script fires an event at the closest element with its attribute, with its fields after the tokens', () => {
		page(TABLE);

		const sent = client.api().fire(document.getElementById('greet')!, 'action', {
			action: 'greet',
			key: 42,
			tags: ['a', 'b'],
			gone: null,
			missing: undefined,
			shown: true
		});

		expect(sent).toBe(true);
		expect(server.requests.map((request) => request.url)).toEqual(['/people?e=people.action']);
		expect(server.requests[0].init.headers).toMatchObject({ 'Bails-Ajax': '1' });
		expect(server.body(0)).toEqual([
			['bails-state', '7f3a.3'],
			['bails-token', 'tok'],
			['action', 'greet'],
			['key', '42'],
			['tags', 'a'],
			['tags', 'b'],
			['shown', 'true']
		]);
	});

	test('without the attribute, as for a disabled component, nothing is sent', () => {
		page(TABLE);

		expect(client.api().fire(document.getElementById('outside')!, 'action')).toBe(false);
		expect(client.api().fire(document.getElementById('greet')!, 'select')).toBe(false);

		expect(server.requests).toHaveLength(0);
	});

	test('a fired event waits in the queue for the answer before it, and sends that answer\'s state', async () => {
		page(COUNTER + TABLE);

		click('#bails-increment');
		client.api().fire(document.getElementById('bails-people')!, 'action', { action: 'greet', key: '42' });
		expect(server.requests).toHaveLength(1);

		server.requests[0].answer(json({ v: 1, state: '7f3a.4' }));
		await settle();

		expect(server.requests).toHaveLength(2);
		expect(server.body(1)).toEqual([
			['bails-state', '7f3a.4'],
			['bails-token', 'tok'],
			['action', 'greet'],
			['key', '42']
		]);
	});

	test("an answer's state keeps the links and forms that work without the client at the page's version (#131)", async () => {
		page(
			'<a id="more" href="/c?q=a&amp;s=7f3a.3&amp;e=more.click~k3Y-_" data-bails-on-click="/c?q=a&amp;e=more.click">+</a>' +
				'<a id="plain" href="/c?s=7f3a.3" data-bails-on-click="/c?e=plain.click">x</a>' +
				'<a id="other" href="/other?s=7f3a.3&amp;e=x.click~k">y</a>' +
				'<form data-bails-on-submit="/c?e=form.submit"><input type="hidden" name="bails-state" value="7f3a.3">' +
				'<input name="s" value="7f3a.3"></form>'
		);

		click('#more');
		server.requests[0].answer(json({ v: 1, state: '7f3a 4+5' }));
		await settle();

		expect(document.getElementById('more')!.getAttribute('href')).toBe('/c?q=a&s=7f3a%204%2B5&e=more.click~k3Y-_');
		expect(document.getElementById('plain')!.getAttribute('href')).toBe('/c?s=7f3a.3');
		expect(document.getElementById('other')!.getAttribute('href')).toBe('/other?s=7f3a.3&e=x.click~k');
		expect(document.querySelector<HTMLInputElement>('input[name="bails-state"]')!.value).toBe('7f3a 4+5');
		expect(document.querySelector<HTMLInputElement>('input[name="s"]')!.value).toBe('7f3a.3');
	});

	test('an event with no name of letters, digits and -, or a field of the client\'s own, is refused', () => {
		page(TABLE);
		const table = document.getElementById('bails-people')!;

		expect(() => client.api().fire(table, '')).toThrow(TypeError);
		expect(() => client.api().fire(table, 'on action')).toThrow(TypeError);
		expect(() => client.api().fire(table, 'action', { 'bails-state': 'x' })).toThrow(TypeError);
		expect(() => client.api().fire(table, 'action', { 'bails-token': 'x' })).toThrow(TypeError);

		expect(server.requests).toHaveLength(0);
	});
});

describe('answers', () => {
	test('the fixture update.json: state, URL, updates, focus and calls', async () => {
		page(COUNTER);
		const calls: unknown[][] = [];
		client.register('scrollToTop', (...args: never[]) => calls.push(['scrollToTop', ...args]));
		client.register('highlight', (...args: never[]) => calls.push(['highlight', ...args]));
		const input = document.getElementById('bails-form:name') as HTMLInputElement;

		click('#bails-increment');
		server.requests[0].answer(json(fixture('update')));
		await settle();

		expect(document.querySelector('meta[name="bails-state"]')!.getAttribute('content')).toBe('7f3a.4');
		expect(location.pathname + location.search).toBe('/counter?s=7f3a.4');
		expect(document.getElementById('bails-count')!.textContent).toBe('5');
		expect(document.getElementById('bails-form:name')).toBe(input);
		expect(input.value).toBe('Ana');
		expect(input.getAttribute('aria-invalid')).toBe('true');
		expect(input.hasAttribute('data-bails-on-input')).toBe(false);
		expect(document.activeElement).toBe(input);
		expect(calls).toEqual([['scrollToTop'], ['highlight', 'bails-count', 300]]);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
	});

	test('the labels of an updated control get the classes of its state and keep their own (#1158)', async () => {
		page(
			COUNTER +
				'<label class="wide bails-required" for="bails-a">A</label><label for="bails-b" class="bails-invalid">B</label>' +
				'<label for="bails-c" class="bails-invalid">C</label>',
		);

		click('#bails-increment');
		server.requests[0].answer(
			json({ v: 1, labels: { 'bails-a': 'bails-invalid bails-disabled other', 'bails-b': '', toString: 'x' } }),
		);
		await settle();

		expect(Array.from(document.querySelectorAll('label'), (label) => label.className)).toEqual([
			'wide bails-invalid bails-disabled',
			'',
			'bails-invalid',
		]);
	});

	test('the calls of prepend come before the updates, which they see to come, and before the calls (#186)', async () => {
		page(COUNTER);
		const made: string[] = [];
		client.register('before', (name: never) => made.push(`${name}: ${document.getElementById('bails-count')!.textContent}`));
		client.register('after', () => made.push(`after: ${document.getElementById('bails-count')!.textContent}`));

		click('#bails-increment');
		server.requests[0].answer(
			json({
				v: 1,
				prepend: [{ name: 'before', args: ['first'] }, { name: 'missing' }, { name: 'before', args: ['second'] }],
				updates: [{ id: 'bails-count', html: '<span id="bails-count">5</span>' }],
				append: [{ name: 'after' }],
			}),
		);
		await settle();

		expect(made).toEqual(['first: 4', 'second: 4', 'after: 5']);
	});

	describe('a function that returns a promise (#1604)', () => {
		const count = () => document.getElementById('bails-count')!.textContent;
		const answer = (more: object) =>
			json({ v: 1, updates: [{ id: 'bails-count', html: '<span id="bails-count">5</span>' }], ...more });
		let made: string[];

		/** Registers `name`, which notes that it was called and ends after `milliseconds`. */
		const slow = (name: string, milliseconds: number) =>
			client.register(name, () => {
				made.push(`${name}: ${count()}`);
				return new Promise<void>((resolve) => setTimeout(resolve, milliseconds));
			});

		beforeEach(() => {
			made = [];
			page(COUNTER);
		});

		test('before the updates holds the next call and the updates', async () => {
			slow('fade', 200);
			slow('slide', 100);
			click('#bails-increment');
			server.requests[0].answer(answer({ prepend: [{ name: 'fade' }, { name: 'slide' }] }));

			await vi.advanceTimersByTimeAsync(199);
			expect(made).toEqual(['fade: 4']);
			await vi.advanceTimersByTimeAsync(1);
			expect(made).toEqual(['fade: 4', 'slide: 4']);
			await vi.advanceTimersByTimeAsync(99);
			expect(count()).toBe('4');
			await vi.advanceTimersByTimeAsync(1);
			expect(count()).toBe('5');
		});

		test('after the updates holds the next request', async () => {
			slow('fade', 200);
			click('#bails-increment');
			click('#bails-increment');
			server.requests[0].answer(answer({ append: [{ name: 'fade' }] }));

			await vi.advanceTimersByTimeAsync(199);
			expect(made).toEqual(['fade: 5']);
			expect(server.requests).toHaveLength(1);
			await vi.advanceTimersByTimeAsync(1);
			expect(server.requests).toHaveLength(2);
		});

		test('that is rejected is logged, and the updates follow', async () => {
			const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
			const cause = new Error('no');
			client.register('broken', () => Promise.reject(cause));
			click('#bails-increment');
			server.requests[0].answer(answer({ prepend: [{ name: 'broken' }] }));
			await settle();

			expect(error).toHaveBeenCalledExactlyOnceWith('Bails: the function "broken" failed', cause);
			expect(count()).toBe('5');
		});

		test('that never settles is given up after the request\'s own timeout, for all the calls together', async () => {
			const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
			document.getElementById('bails-increment')!.setAttribute('data-bails-ajax', '{"click":{"rt":500}}');
			slow('fade', 100);
			client.register('stuck', () => {
				made.push(`stuck: ${count()}`);
				return new Promise(() => undefined);
			});
			click('#bails-increment');
			server.requests[0].answer(answer({ prepend: [{ name: 'fade' }, { name: 'stuck' }, { name: 'stuck' }] }));

			await vi.advanceTimersByTimeAsync(499);
			expect(made).toEqual(['fade: 4', 'stuck: 4']);
			expect(count()).toBe('4');
			await vi.advanceTimersByTimeAsync(1);
			expect(made).toEqual(['fade: 4', 'stuck: 4', 'stuck: 4']);
			expect(count()).toBe('5');
			expect(error).toHaveBeenCalledExactlyOnceWith('Bails: the function "stuck" did not end in time');
		});

		test('applies nothing more once the client stopped, and leaves no timer', async () => {
			client.register('stuck', () => new Promise(() => undefined));
			slow('after', 0);
			click('#bails-increment');
			server.requests[0].answer(answer({ prepend: [{ name: 'stuck' }], append: [{ name: 'after' }] }));
			await settle();

			stop();
			expect(vi.getTimerCount()).toBe(0);
			await settle();

			expect(count()).toBe('4');
			expect(made).toEqual([]);
		});
	});

	test('in development, a field matched by its place whose name changed is warned of once per update (#857)', async () => {
		const rows = (names: string[], path: boolean) =>
			`<ul id="bails-rows"${path ? ' bails:path="rows"' : ''}>${names.map((name) => `<li><input name="${name}"></li>`).join('')}</ul>`;
		page(COUNTER + rows(['a', 'b'], false));
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, updates: [{ id: 'bails-rows', html: rows(['n', 'a', 'b'], false) }] }));
		await settle();
		expect(warn).not.toHaveBeenCalled();

		click('#bails-increment');
		server.requests[1].answer(json({ v: 1, updates: [{ id: 'bails-rows', html: rows(['m', 'n', 'a', 'b'], true) }] }));
		await settle();
		click('#bails-increment');
		server.requests[2].answer(json({ v: 1, updates: [{ id: 'bails-rows', html: rows(['l', 'm', 'n', 'a', 'b'], true) }] }));
		await settle();

		expect(warn).toHaveBeenCalledOnce();
		expect(String(warn.mock.calls[0][0])).toContain('#bails-rows');
		warn.mockRestore();
	});

	test('the fixture redirect.json goes to the URL and applies nothing else', async () => {
		page(COUNTER);

		click('#bails-increment');
		click('#bails-increment');
		server.requests[0].answer(json(fixture('redirect')));
		await settle();

		expect(environment.assign).toHaveBeenCalledWith('/customers/42');
		expect(server.requests).toHaveLength(1);
		expect(click('#bails-increment')).toBe(false);
		expect(server.requests).toHaveLength(1);
		expect(document.querySelector('.bails-veil')).not.toBeNull();
	});

	test.each([
		[true, 0],
		[false, 1]
	])('an answer closes the popup, or goes to its URL in another window (#1395): %s', async (opened, went) => {
		page(COUNTER);
		let closed = false;
		const close = vi.spyOn(window, 'close').mockImplementation(() => {
			closed = true;
		});
		Object.defineProperty(window, 'closed', { configurable: true, get: () => closed });
		window.opener = opened ? {} : null;

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, redirect: '/customers/42', close: true }));
		await settle();
		window.opener = null;
		Reflect.deleteProperty(window, 'closed');

		expect(close).toHaveBeenCalledTimes(1 - went);
		expect(environment.assign).toHaveBeenCalledTimes(went);
		close.mockRestore();
	});

	test.each([
		['/counter#payment', true],
		[`${location.origin}/counter#payment`, true],
		['/counter', false],
		['/customers/42#payment', false]
	])('a redirect that differs from the page only in its fragment loads the page too (#1385): %s', async (redirect, left) => {
		page(COUNTER);
		window.history.replaceState(null, '', '/counter');

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, redirect }));
		await settle();

		expect(environment.assign).toHaveBeenCalledWith(redirect);
		// Another URL than the redirect's but for the fragment, so the browser loads it.
		expect(new URLSearchParams(location.search).has('s')).toBe(left);
	});

	test('an answer that would send the browser to another host without a scheme leaves the page where it is', async () => {
		page(COUNTER);
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const urls = ['//evil.example/', '/\\evil.example/', '\\\\evil.example/', '/\t/evil.example/', ' \n//evil.example/'];

		for (const [i, url] of urls.entries()) {
			click('#bails-increment');
			expect(server.requests, url).toHaveLength(i + 1);
			server.requests[i].answer(
				json({ v: 1, redirect: url, updates: [{ id: 'bails-count', html: '<span id="bails-count">9</span>' }] }),
			);
			await settle();
		}

		expect(environment.assign).not.toHaveBeenCalled();
		expect(document.getElementById('bails-count')!.textContent).not.toBe('9');
		expect(error.mock.calls.map((call) => call[0])).toEqual(
			urls.map(
				(url) => `Bails: the answer sends the browser to "${url}", another host's URL without a scheme, so the page stays`,
			),
		);
		expect(document.querySelector('.bails-veil')).toBeNull();

		// Another site's URL, written whole, is followed.
		click('#bails-increment');
		expect(server.requests).toHaveLength(urls.length + 1);
		server.requests[urls.length].answer(json({ v: 1, redirect: 'https://other.example/' }));
		await settle();
		expect(environment.assign).toHaveBeenCalledWith('https://other.example/');
	});

	test('an answer that sends the browser to another site leaves it no Referer (#372)', async () => {
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, redirect: 'https://pay.example/checkout?order=7' }));
		await settle();

		expect(environment.assign).toHaveBeenCalledWith('https://pay.example/checkout?order=7');
		expect(document.querySelector<HTMLMetaElement>('meta[name="referrer"]')?.content).toBe('no-referrer');
	});

	test('an answer that sends the browser to a page of its own origin keeps the page\'s Referrer-Policy (#372)', async () => {
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, redirect: `${location.origin}/customers/42` }));
		await settle();

		expect(environment.assign).toHaveBeenCalledWith(`${location.origin}/customers/42`);
		expect(document.querySelector('meta[name="referrer"]')).toBeNull();
	});

	test('an answer that would send the browser to what is not a page, a script or data, leaves the page where it is (#372)', async () => {
		page(COUNTER);
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const urls = [
			'javascript:alert(1)',
			' JavaScript:alert(1)',
			'java\tscript:alert(1)',
			'data:text/html,<p>x</p>',
			'blob:https://other.example/1',
			'mailto:someone@example.com',
			'https://',
		];

		for (const [i, url] of urls.entries()) {
			click('#bails-increment');
			expect(server.requests, url).toHaveLength(i + 1);
			server.requests[i].answer(
				json({ v: 1, redirect: url, updates: [{ id: 'bails-count', html: '<span id="bails-count">9</span>' }] }),
			);
			await settle();
		}

		expect(environment.assign).not.toHaveBeenCalled();
		expect(document.getElementById('bails-count')!.textContent).not.toBe('9');
		expect(document.querySelector('meta[name="referrer"]')).toBeNull();
		expect(error.mock.calls.map((call) => call[0])).toEqual(
			urls.map(
				(url) => `Bails: the answer sends the browser to "${url}", which is not the URL of a page, so the page stays`,
			),
		);
		expect(document.querySelector('.bails-veil')).toBeNull();
	});

	test('the fixture reload.json loads the page again', async () => {
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(json(fixture('reload')));
		await settle();

		expect(environment.reload).toHaveBeenCalledOnce();
		expect(environment.assign).not.toHaveBeenCalled();
	});

	test('an answer of another version of the protocol loads the page again', async () => {
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(json({ v: 2, updates: [{ id: 'bails-count', html: '<span id="bails-count">9</span>' }] }));
		await settle();

		expect(environment.reload).toHaveBeenCalledOnce();
		expect(document.getElementById('bails-count')!.textContent).toBe('4');
	});

	test('an update of an id the page does not have is skipped', async () => {
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(
			json({
				v: 1,
				updates: [
					{ id: 'bails-gone', html: '<p id="bails-gone">x</p>' },
					{ id: 'bails-count', html: '<span id="bails-count">5</span>' }
				]
			})
		);
		await settle();

		expect(document.getElementById('bails-gone')).toBeNull();
		expect(document.getElementById('bails-count')!.textContent).toBe('5');
	});

	test('an update the page lacks goes where its place says: before a child of the element it goes into, or at its end (#409)', async () => {
		page(`${COUNTER}<div id="bails-list"><p id="bails-list:a">a</p><p id="bails-list:c">c</p></div><p id="bails-other">o</p>`);
		const added: Element[] = [];
		client.api().onNodeAdded((element) => added.push(element));

		click('#bails-increment');
		server.requests[0].answer(
			json({
				v: 1,
				updates: [
					{ id: 'bails-list:b', html: '<p id="bails-list:b">b</p>', place: { into: 'bails-list', before: 'bails-list:c' } },
					{ id: 'bails-list:d', html: '<p id="bails-list:d">d</p>', place: { into: 'bails-list' } },
					{ id: 'bails-list:e', html: '<p id="bails-list:e">e</p>', place: { into: 'bails-list', before: 'bails-other' } },
					{ id: 'bails-list:a', html: '<p id="bails-list:a">A</p>', place: { into: 'bails-other' } },
					{ id: 'bails-nowhere', html: '<p id="bails-nowhere">n</p>', place: { into: 'bails-missing' } }
				]
			})
		);
		await settle();

		const list = document.getElementById('bails-list')!;
		expect(Array.from(list.children, (child) => child.textContent)).toEqual(['A', 'b', 'c', 'd', 'e']);
		expect(document.getElementById('bails-nowhere')).toBeNull();
		expect(added.map((element) => element.id)).toEqual(['bails-list:b', 'bails-list:d', 'bails-list:e']);
	});

	test('an update and an insert inside an <svg> and a <math> are elements of theirs (#1812)', async () => {
		page(`${COUNTER}<svg><circle id="bails-lamp"/><g id="bails-dots"></g></svg><math id="bails-sum"><mn id="bails-n">1</mn></math>`);

		click('#bails-increment');
		server.requests[0].answer(
			json({
				v: 1,
				updates: [
					{ id: 'bails-lamp', html: '<circle id="bails-lamp" fill="red"/>' },
					{ id: 'bails-dots:1', html: '<circle id="bails-dots:1"/>', place: { into: 'bails-dots' } },
					{ id: 'bails-n', html: '<mn id="bails-n">2</mn>' },
					{ id: 'bails-m', html: '<mi id="bails-m">x</mi>', place: { into: 'bails-sum' } }
				]
			})
		);
		await settle();

		const space = (id: string) => document.getElementById(id)!.namespaceURI;
		expect(document.getElementById('bails-lamp')!.getAttribute('fill')).toBe('red');
		expect([space('bails-lamp'), space('bails-dots:1')]).toEqual(Array(2).fill('http://www.w3.org/2000/svg'));
		expect([space('bails-n'), space('bails-m')]).toEqual(Array(2).fill('http://www.w3.org/1998/Math/MathML'));
	});

	test("an enclosure's id, its child's markup id with `:` and `~`, which a CSS selector would read as combinators, is found (#158)", async () => {
		const id = 'bails-card:note~enclosure';
		page(`${COUNTER}<template id="${id}" data-bails-placeholder></template>`);
		const shown = `<section id="${id}"><i id="bails-card:note">After six</i></section>`;

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, updates: [{ id, html: shown }] }));
		await settle();

		expect(document.getElementById(id)!.outerHTML).toBe(shown);

		click('#bails-increment');
		server.requests[1].answer(json({ v: 1, updates: [{ id, html: `<template id="${id}" data-bails-placeholder></template>` }] }));
		await settle();

		expect(document.getElementById('bails-card:note')).toBeNull();
		expect(document.getElementById(id)!.localName).toBe('template');
	});

	test('a call of a function nobody registered is logged, and the others still run', async () => {
		page(COUNTER);
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const ran: string[] = [];
		client.register('first', () => {
			ran.push('first');
			throw new Error('boom');
		});
		client.register('last', () => ran.push('last'));

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, append: [{ name: 'first' }, { name: 'missing' }, { name: 'last' }] }));
		await settle();

		expect(ran).toEqual(['first', 'last']);
		expect(error.mock.calls.map((call) => call[0])).toEqual([
			'Bails: the function "first" failed',
			'Bails: no function is registered as "missing"'
		]);
	});
});

describe('head items', () => {
	const TABLE = '<div id="bails-orders"></div>';
	const STYLE = '/assets/table-5d41402a.css';
	const SCRIPT = '/assets/table-9e107d9d.js';

	/** The head's elements of the items: their tags and keys. */
	function items(): string[] {
		return Array.from(document.head.querySelectorAll('[data-bails-head]'), (element) => {
			return `${element.localName} ${element.getAttribute('data-bails-head')}`;
		});
	}

	function element(url: string): HTMLElement {
		return document.head.querySelector(`[data-bails-head="${url}"]`)!;
	}

	test('the fixture head.json: the items the page lacks are added and loaded before the updates and the calls', async () => {
		page(TABLE + COUNTER);
		const calls: unknown[][] = [];
		client.register('highlight', (...args: never[]) => calls.push(args));

		click('#bails-increment');
		server.requests[0].answer(json(fixture('head')));
		await settle();

		expect(items()).toEqual([`link ${STYLE}`, `script ${SCRIPT}`]);
		const link = element(STYLE) as HTMLLinkElement;
		expect([link.rel, link.getAttribute('href')]).toEqual(['stylesheet', STYLE]);
		const script = element(SCRIPT) as HTMLScriptElement;
		expect([script.type, script.getAttribute('src'), script.async]).toEqual(['module', SCRIPT, false]);
		expect(document.querySelector('meta[name="bails-state"]')!.getAttribute('content')).toBe('7f3a.5');
		expect(document.getElementById('bails-orders')!.hasAttribute('data-bails-widget')).toBe(false);
		expect(calls).toEqual([]);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(true);

		link.dispatchEvent(new Event('load'));
		await settle();
		expect(calls).toEqual([]);

		script.dispatchEvent(new Event('load'));
		await settle();
		expect(document.getElementById('bails-orders')!.getAttribute('data-bails-widget')).toBe('1');
		expect(calls).toEqual([['bails-orders', 300]]);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
	});

	test("the items an answer adds carry the page's nonce, as those the page wrote", async () => {
		stop();
		client = new Client({ ...environment, nonce: 'r4nd0m+/=' });
		stop = client.listen();
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(
			json({ v: 1, head: [{ kind: 'style', url: STYLE }, { kind: 'script', url: SCRIPT }] })
		);
		await settle();

		expect([element(STYLE).nonce, element(SCRIPT).nonce]).toEqual(['r4nd0m+/=', 'r4nd0m+/=']);
		expect(client.api().nonce).toBe('r4nd0m+/=');
		element(STYLE).dispatchEvent(new Event('load'));
		element(SCRIPT).dispatchEvent(new Event('load'));
		await settle();
	});

	test('without a nonce, the items an answer adds carry none', async () => {
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, head: [{ kind: 'style', url: STYLE }] }));
		await settle();

		expect(element(STYLE).nonce ?? '').toBe('');
		expect(client.api().nonce).toBe('');
		element(STYLE).dispatchEvent(new Event('load'));
		await settle();
	});

	test('the items the page has are not added again, and the answer is applied at once', async () => {
		page(TABLE + COUNTER);
		document.head.insertAdjacentHTML(
			'beforeend',
			`<link rel="stylesheet" href="${STYLE}" data-bails-head="${STYLE}">` +
				`<script type="module" data-bails-head="${SCRIPT}"></script>`
		);
		client.register('highlight', () => undefined);

		click('#bails-increment');
		server.requests[0].answer(json(fixture('head')));
		await settle();

		expect(items()).toEqual([`link ${STYLE}`, `script ${SCRIPT}`]);
		expect(document.getElementById('bails-orders')!.getAttribute('data-bails-widget')).toBe('1');
	});

	test('an item that fails to load is logged, and the answer is applied', async () => {
		page(TABLE + COUNTER);
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);

		click('#bails-increment');
		server.requests[0].answer(
			json({ v: 1, head: [{ kind: 'script', url: SCRIPT }], updates: [{ id: 'bails-count', html: '<span id="bails-count">5</span>' }] })
		);
		await settle();
		for (const wait of [0, 250, 1_000, 3_000, 0]) {
			element(SCRIPT).dispatchEvent(new Event('error'));
			await vi.advanceTimersByTimeAsync(wait);
		}

		expect(document.getElementById('bails-count')!.textContent).toBe('5');
		expect(error).toHaveBeenCalledWith(`Bails: ${SCRIPT} did not load`);
	});

	test('a URL is added once, and an item of a kind the client does not know, or without a URL, is skipped', async () => {
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(
			json({
				v: 1,
				head: [
					{ kind: 'font', url: '/a.woff2' },
					{ kind: 'style' },
					{ kind: 'style', url: STYLE },
					{ kind: 'script', url: STYLE }
				]
			})
		);
		await settle();

		expect(items()).toEqual([`link ${STYLE}`]);
	});

	test('alternate links of one URL in two languages are two items, with what they lead to', async () => {
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(
			json({
				v: 1,
				head: [
					{ kind: 'link', rel: 'alternate', url: '/en', hreflang: 'en' },
					{ kind: 'link', rel: 'alternate', url: '/en', hreflang: 'x-default' },
					{ kind: 'link', rel: 'alternate', url: '/en', hreflang: 'en' },
					{ kind: 'link', rel: 'alternate', url: '/news.xml', type: 'application/rss+xml', title: 'News' },
					{ kind: 'link', rel: 'icon', url: '/a.png', sizes: '32x32' }
				]
			})
		);
		await settle();

		expect(items()).toEqual([
			'link alternate /en en',
			'link alternate /en x-default',
			'link alternate /news.xml',
			'link icon /a.png'
		]);
		expect(element('alternate /en en').getAttribute('hreflang')).toBe('en');
		const feed = element('alternate /news.xml');
		expect([feed.getAttribute('type'), feed.getAttribute('title')]).toEqual(['application/rss+xml', 'News']);
		expect(element('icon /a.png').getAttribute('sizes')).toBe('32x32');
	});

	test('links, metas, classic scripts and the end of the body: each as the page writes it, the nonce where it fetches', async () => {
		stop();
		client = new Client({ ...environment, nonce: 'n0' });
		stop = client.listen();
		page(COUNTER);
		const SRI = 'sha384-oqVuAfXRKap7fdgcCY5uykM6+R9GqQ8K/uxy9rx7HNQlGYl1kPzQho1wx4JwY8wC';

		click('#bails-increment');
		server.requests[0].answer(
			json({
				v: 1,
				head: [
					{ kind: 'meta', name: 'theme-color', content: '#1f2a5c' },
					{ kind: 'meta', property: 'og:title', content: 'Orders' },
					{ kind: 'link', rel: 'icon', url: '/favicon.svg' },
					{ kind: 'link', rel: 'preload', as: 'font', url: '/a.woff2', crossorigin: 'anonymous' },
					{ kind: 'style', url: STYLE, media: 'print' },
					{
						kind: 'script',
						url: 'https://cdn.example.com/stats.js',
						classic: true,
						async: true,
						integrity: SRI,
						crossorigin: 'anonymous',
						body: true
					}
				]
			})
		);
		await settle();

		expect(items()).toEqual([
			'meta name theme-color',
			'meta property og:title',
			'link icon /favicon.svg',
			'link preload /a.woff2',
			`link ${STYLE}`
		]);
		const theme = element('name theme-color') as HTMLMetaElement;
		expect([theme.name, theme.content, theme.nonce ?? '']).toEqual(['theme-color', '#1f2a5c', '']);
		expect(element('property og:title').getAttribute('property')).toBe('og:title');
		const icon = element('icon /favicon.svg') as HTMLLinkElement;
		expect([icon.rel, icon.getAttribute('href'), icon.nonce ?? '']).toEqual(['icon', '/favicon.svg', '']);
		const font = element('preload /a.woff2') as HTMLLinkElement;
		expect([font.rel, font.getAttribute('as'), font.getAttribute('crossorigin'), font.nonce]).toEqual([
			'preload',
			'font',
			'anonymous',
			'n0'
		]);
		expect(element(STYLE).getAttribute('media')).toBe('print');
		const script = document.body.querySelector<HTMLScriptElement>('[data-bails-head="https://cdn.example.com/stats.js"]')!;
		expect(script.parentElement).toBe(document.body);
		expect([script.type, script.async, script.getAttribute('integrity'), script.getAttribute('crossorigin')]).toEqual([
			'',
			true,
			SRI,
			'anonymous'
		]);
		expect(script.nonce).toBe('n0');
		element(STYLE).dispatchEvent(new Event('load'));
		script.dispatchEvent(new Event('load'));
		await settle();
	});

	test("an item whose key the page has never changes the page's element, as its integrity", async () => {
		page(COUNTER);
		const SRI = 'sha384-oqVuAfXRKap7fdgcCY5uykM6+R9GqQ8K/uxy9rx7HNQlGYl1kPzQho1wx4JwY8wC';
		document.head.insertAdjacentHTML(
			'beforeend',
			`<script type="module" src="${SCRIPT}" integrity="${SRI}" data-bails-head="${SCRIPT}"></script>`
		);

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, head: [{ kind: 'script', url: SCRIPT, classic: true }] }));
		await settle();

		expect(items()).toEqual([`script ${SCRIPT}`]);
		expect([element(SCRIPT).getAttribute('integrity'), (element(SCRIPT) as HTMLScriptElement).type]).toEqual([
			SRI,
			'module'
		]);
	});

	describe('that change what the page has (#1606)', () => {
		const LIGHT = '/assets/light.css';
		const DARK = '/assets/dark.css';
		const KEY = 'style theme';

		/** The URLs of the page's sheets named `theme`, in order. */
		function themes(): (string | null)[] {
			return Array.from(document.head.querySelectorAll(`[data-bails-head="${KEY}"]`), (link) => link.getAttribute('href'));
		}

		function theme(url: string): HTMLLinkElement {
			return document.head.querySelector(`link[href="${url}"]`)!;
		}

		async function answered(index: number, ...head: object[]): Promise<void> {
			click('#bails-increment');
			server.requests[index].answer(
				json({
					v: 1,
					state: `7f3a.${index + 4}`,
					head,
					updates: [{ id: 'bails-count', html: `<span id="bails-count">${index + 5}</span>` }]
				})
			);
			await settle();
		}

		function count(): string | null {
			return document.getElementById('bails-count')!.textContent;
		}

		beforeEach(() => {
			page(COUNTER);
			document.head.insertAdjacentHTML(
				'beforeend',
				'<meta name="description" content="Orders" lang="en" data-bails-head="name description">' +
					'<meta property="og:title" content="Orders" data-bails-head="property og:title">' +
					`<link rel="stylesheet" href="${LIGHT}" data-bails-head="${KEY}">` +
					'<link rel="stylesheet" href="/last.css" data-bails-head="/last.css">'
			);
		});

		test('a <meta> gets the content of the answer, in place, and keeps its other attributes', async () => {
			const description = element('name description');

			await answered(
				0,
				{ kind: 'meta', name: 'description', content: 'Order 5' },
				{ kind: 'meta', property: 'og:title', content: 'Order 5' }
			);

			expect(element('name description')).toBe(description);
			expect([description.getAttribute('content'), description.getAttribute('lang')]).toEqual(['Order 5', 'en']);
			expect(element('property og:title').getAttribute('content')).toBe('Order 5');
			expect(document.querySelectorAll('meta[name="description"]')).toHaveLength(1);
		});

		test('an item only for a page that lacks it changes nothing, and is added to one', async () => {
			await answered(
				0,
				{ kind: 'meta', name: 'description', content: 'Shop', keep: true },
				{ kind: 'style', name: 'theme', url: DARK, keep: true },
				{ kind: 'meta', name: 'robots', content: 'noindex', keep: true }
			);

			expect(element('name description').getAttribute('content')).toBe('Orders');
			expect(themes()).toEqual([LIGHT]);
			expect(element('name robots').getAttribute('content')).toBe('noindex');
		});

		test("a <meta> of Bails' own is never changed", async () => {
			document.head.insertAdjacentHTML(
				'beforeend',
				'<meta name="bails-veil" content="none" data-bails-head="name bails-veil">'
			);

			await answered(
				0,
				{ kind: 'meta', name: 'bails-veil', content: '5' },
				{ kind: 'meta', name: 'bails-token', content: 'other' }
			);

			expect(element('name bails-veil').getAttribute('content')).toBe('none');
			expect(document.querySelector('meta[name="bails-token"]')!.getAttribute('content')).toBe('tok');
		});

		test('a named style sheet takes the place of the one the page has once it has loaded', async () => {
			await answered(0, { kind: 'style', name: 'theme', url: DARK, integrity: 'sha384-AAAA' });

			expect(themes()).toEqual([LIGHT, DARK]);
			expect(count()).not.toBe('5');

			theme(DARK).dispatchEvent(new Event('load'));
			await settle();

			expect(themes()).toEqual([DARK]);
			expect(theme(DARK).getAttribute('integrity')).toBe('sha384-AAAA');
			expect(theme(DARK).nextElementSibling!.getAttribute('href')).toBe('/last.css');
			expect(count()).toBe('5');
		});

		test('one of the same URL changes nothing', async () => {
			const light = theme(LIGHT);

			await answered(0, { kind: 'style', name: 'theme', url: LIGHT, integrity: 'sha384-AAAA' });

			expect(themes()).toEqual([LIGHT]);
			expect(theme(LIGHT)).toBe(light);
			expect(light.hasAttribute('integrity')).toBe(false);
			expect(count()).toBe('5');
		});

		test('one that fails to load, or is not of the web, leaves the one the page has', async () => {
			const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);

			await answered(0, { kind: 'style', name: 'theme', url: DARK });
			theme(DARK).dispatchEvent(new Event('error'));
			await settle();

			expect(themes()).toEqual([LIGHT]);
			expect(count()).toBe('5');
			expect(error).toHaveBeenCalledWith(`Bails: ${DARK} did not load`);

			await answered(1, { kind: 'style', name: 'theme', url: 'data:text/css,a{}' });

			expect(themes()).toEqual([LIGHT]);
			expect(count()).toBe('6');
		});

		test('of two on their way, the last asked for stays, whichever loads first', async () => {
			await answered(
				0,
				{ kind: 'style', name: 'theme', url: DARK },
				{ kind: 'style', name: 'theme', url: '/assets/blue.css' }
			);
			expect(themes()).toEqual([LIGHT, DARK, '/assets/blue.css']);
			const dark = theme(DARK);

			theme('/assets/blue.css').dispatchEvent(new Event('load'));
			await settle();

			expect(themes()).toEqual(['/assets/blue.css']);
			expect(count(), 'the one taken away is not waited for').toBe('5');

			dark.dispatchEvent(new Event('load'));
			expect(themes()).toEqual(['/assets/blue.css']);
		});
	});

	test('data blocks are added as text, with the nonce where the policy governs them, and never as code (#1386)', async () => {
		stop();
		client = new Client({ ...environment, nonce: 'n0' });
		stop = client.listen();
		page(COUNTER);
		const data = '{"name":"\\u003c/script\\u003e"}';

		click('#bails-increment');
		server.requests[0].answer(
			json({
				v: 1,
				head: [
					{ kind: 'json', type: 'application/ld+json', name: 'product', content: data },
					{ kind: 'json', type: 'application/ld+json', name: 'product', content: '{}' },
					{ kind: 'speculationrules', name: 'shop', content: '{"prefetch":[]}' },
					{ kind: 'json', type: 'text/javascript', name: 'x', content: 'alert(1)' },
					{ kind: 'json', type: 'module', name: 'x', content: 'alert(1)' },
					{ kind: 'json', type: 'importmap', name: 'x', content: '{}' }
				]
			})
		);
		await settle();

		expect(items()).toEqual(['script application/ld+json product', 'script speculationrules shop']);
		const product = element('application/ld+json product') as HTMLScriptElement;
		expect([product.type, product.textContent, product.nonce ?? '']).toEqual(['application/ld+json', data, '']);
		const rules = element('speculationrules shop') as HTMLScriptElement;
		expect([rules.type, rules.textContent, rules.nonce]).toEqual(['speculationrules', '{"prefetch":[]}', 'n0']);
	});

	test('an answer never adds or changes the import map, and says so unless the page has the same (#1386)', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);
		const map = '{"imports":{"a":"/a.js"}}';
		const answered = async (index: number) => {
			click('#bails-increment');
			server.requests[index].answer(json({ v: 1, state: `7f3a.${index + 4}`, head: [{ kind: 'importmap', content: map }] }));
			await settle();
		};

		await answered(0);
		expect(items()).toEqual([]);
		expect(error).toHaveBeenCalledTimes(1);

		const script = document.createElement('script');
		script.type = 'importmap';
		script.textContent = map;
		script.setAttribute('data-bails-head', 'type importmap');
		document.head.append(script);
		await answered(1);
		expect(items()).toEqual(['script type importmap']);
		expect(error).toHaveBeenCalledTimes(1);
	});

	test('an item whose URL is not of the web is never added', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(
			json({
				v: 1,
				head: [
					{ kind: 'script', url: 'data:text/javascript,alert(1)' },
					{ kind: 'script', url: ' JavaScript:alert(1)' },
					{ kind: 'style', url: 'blob:https://example.com/x' },
					{ kind: 'link', rel: 'preload', as: 'script', url: 'javascript:alert(1)' }
				],
				updates: [{ id: 'bails-count', html: '<span id="bails-count">5</span>' }]
			})
		);
		await settle();

		expect(items()).toEqual([]);
		expect(document.querySelectorAll('[data-bails-head]')).toHaveLength(0);
		expect(document.getElementById('bails-count')!.textContent).toBe('5');
		expect(error).toHaveBeenCalledWith('Bails: the head item data:text/javascript,alert(1) is not of the web');
	});

	test('the next request waits until the items have loaded', async () => {
		page(COUNTER);

		click('#bails-increment');
		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, state: '7f3a.4', head: [{ kind: 'style', url: STYLE }] }));
		await settle();
		expect(server.requests).toHaveLength(1);

		element(STYLE).dispatchEvent(new Event('load'));
		await settle();

		expect(server.requests).toHaveLength(2);
		expect(server.body(1)[0]).toEqual(['bails-state', '7f3a.4']);
	});

	test('items that do not load in time are given up on, and the answer is applied', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);
		client.configure({ timeout: 1000 });

		click('#bails-increment');
		server.requests[0].answer(
			json({ v: 1, head: [{ kind: 'script', url: SCRIPT }], updates: [{ id: 'bails-count', html: '<span id="bails-count">5</span>' }] })
		);
		await vi.advanceTimersByTimeAsync(999);
		expect(document.getElementById('bails-count')!.textContent).toBe('4');

		await vi.advanceTimersByTimeAsync(1);

		expect(document.getElementById('bails-count')!.textContent).toBe('5');
		expect(error).toHaveBeenCalledWith('Bails: the scripts and style sheets of the answer did not load in time');
		expect(document.querySelector('.bails-error')).toBeNull();
	});
});

describe('the queue', () => {
	test('a request waits for the answer to the one before it, and sends that answer\'s state', async () => {
		page(COUNTER);

		click('#bails-increment');
		click('#bails-increment');
		expect(server.requests).toHaveLength(1);

		server.requests[0].answer(json({ v: 1, state: '7f3a.4' }));
		await settle();

		expect(server.requests).toHaveLength(2);
		expect(server.body(1)[0]).toEqual(['bails-state', '7f3a.4']);
	});

	test('typing sends the last value of the input events that wait', async () => {
		page(COUNTER);

		click('#bails-increment');
		type('#bails-form\\:name', 'Ana');
		type('#bails-form\\:name', 'Anab');
		type('#bails-form\\:name', 'Anabel');
		server.requests[0].answer(json({ v: 1 }));
		await settle();

		expect(server.requests).toHaveLength(2);
		expect(server.body(1).slice(2)).toEqual([['name', 'Anabel']]);
	});

	test('the events wait in order: typing after a click is not sent before it', async () => {
		page(COUNTER);

		click('#bails-increment');
		type('#bails-form\\:name', 'A');
		click('#bails-increment');
		type('#bails-form\\:name', 'An');
		for (let i = 0; i < 4; i++) {
			server.requests[i].answer(json({ v: 1 }));
			await settle();
		}

		expect(server.requests.map((request) => request.url)).toEqual([
			'/counter?e=increment.click',
			'/counter?e=form:name.input',
			'/counter?e=increment.click',
			'/counter?e=form:name.input'
		]);
	});

	test('an event that an answer itself causes waits until the answer is applied', async () => {
		page(COUNTER);
		const sentDuringCall: number[] = [];
		client.register('clickAgain', () => {
			click('#bails-increment');
			sentDuringCall.push(server.requests.length);
		});

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1, state: '7f3a.4', append: [{ name: 'clickAgain' }] }));
		await settle();

		expect(sentDuringCall).toEqual([1]);
		expect(server.requests).toHaveLength(2);
		expect(server.body(1)[0]).toEqual(['bails-state', '7f3a.4']);
	});

	test('a form is not submitted again while its submit waits or is on its way', async () => {
		page(COUNTER);

		click('button[name="save"]');
		click('button[name="save"]');
		expect(server.requests).toHaveLength(1);

		server.requests[0].answer(json({ v: 1 }));
		await settle();
		click('button[name="save"]');

		expect(server.requests).toHaveLength(2);
	});

	test('a form that runs each submit is sent again after the one on its way (#1043)', async () => {
		page(COUNTER);
		document.getElementById('bails-form')!.setAttribute('data-bails-sent-twice', 'run');

		click('button[name="save"]');
		click('button[name="save"]');
		server.requests[0].answer(json({ v: 1, state: '7f3a.4' }));
		await settle();

		expect(server.requests).toHaveLength(2);
		expect(server.body(1)[0]).toEqual(['bails-state', '7f3a.4']);
		expect(server.body(1).map(([name]) => name)).not.toContain('bails-sent-twice');
	});

	test('a form that refuses a submit sent twice has the server told once (#1043)', async () => {
		page(COUNTER);
		document.getElementById('bails-form')!.setAttribute('data-bails-sent-twice', 'refuse');

		click('button[name="save"]');
		click('button[name="save"]');
		click('button[name="save"]');
		expect(server.body(0).map(([name]) => name)).not.toContain('bails-sent-twice');
		server.requests[0].answer(json({ v: 1, state: '7f3a.4' }));
		await settle();
		expect(server.body(1)).toContainEqual(['bails-sent-twice', '1']);
		server.requests[1].answer(json({ v: 1, state: '7f3a.5' }));
		await settle();

		expect(server.requests).toHaveLength(2);
	});

	test('a submit sent twice is not sent when the answer before it took its form away (#1043)', async () => {
		page(COUNTER);
		document.getElementById('bails-form')!.setAttribute('data-bails-sent-twice', 'run');

		click('button[name="save"]');
		click('button[name="save"]');
		document.getElementById('bails-form')!.remove();
		server.requests[0].answer(json({ v: 1 }));
		await settle();

		expect(server.requests).toHaveLength(1);
	});

	describe('a call that waited (#1607)', () => {
		const row = (id: string, more = ''): string => `<button id="${id}" data-bails-on-click="/p?e=${id}.click"${more}>x</button>`;
		const NAMED = '<form id="f"><input name="n" value="1"></form>';

		/** Clicks `a`, then `b`, then `c`, and answers the first with `answer`; the URLs of the requests sent then. */
		async function wait(answer: object): Promise<string[]> {
			click('#a');
			click('#b');
			click('#c');
			server.requests[0].answer(json({ v: 1, state: '7f3a.4', ...answer }));
			await settle();
			return server.requests.map(({ url }) => url);
		}

		test.each([
			['left the page', { removals: ['b'] }],
			['is a placeholder', { updates: [{ id: 'b', html: '<button id="b" data-bails-placeholder></button>' }] }],
			['is disabled', { updates: [{ id: 'b', html: '<button id="b" disabled>x</button>' }] }]
		])('is not sent when its element %s, and the next one goes', async (_name, answer) => {
			page(row('a') + row('b') + row('c'));
			const done: unknown[] = [];
			client.topics.subscribe(Topic.AJAX_CALL_DONE, (_event, attrs: { c: string }) => done.push(attrs.c));
			const shown = vi.fn();
			document.addEventListener('bails:error', shown, { once: true });

			expect(await wait(answer)).toEqual(['/p?e=a.click', '/p?e=c.click']);
			expect(done).toEqual(['a', 'b']);
			document.removeEventListener('bails:error', shown);
			expect(shown).not.toHaveBeenCalled();
		});

		test('is sent when an update replaced its element by one with its id', async () => {
			page(row('a') + row('b') + row('c'));
			const before = document.getElementById('b');

			const sent = await wait({ updates: [{ id: 'b', html: row('b', ' data-bails-replace="1"') }] });

			expect(document.getElementById('b')).not.toBe(before);
			expect(sent[1]).toBe('/p?e=b.click');
		});

		test('is sent when the morph kept its element, which has no id', async () => {
			const list = '<div id="list"><button class="b" data-bails-on-click="/p?e=b.click">x</button></div>';
			page(row('a') + list);

			click('#a');
			click('.b');
			server.requests[0].answer(json({ v: 1, updates: [{ id: 'list', html: list }] }));
			await settle();

			expect(server.requests).toHaveLength(2);
		});

		test.each([
			['left the page', { removals: ['f'] }],
			['is a placeholder', { updates: [{ id: 'f', html: '<form id="f" data-bails-placeholder></form>' }] }]
		])('is not sent when the form whose fields it sends %s', async (_name, answer) => {
			page(row('a') + row('b', ` data-bails-ajax='{"click":{"f":"f"}}'`) + row('c') + NAMED);

			expect(await wait(answer)).toEqual(['/p?e=a.click', '/p?e=c.click']);
		});

		test('for its throttle is not sent when its element left', async () => {
			page(row('a') + row('b', ` data-bails-ajax='{"click":{"tr":{"d":100}}}'`));

			click('#b');
			document.getElementById('b')!.remove();
			await vi.advanceTimersByTimeAsync(100);

			expect(server.requests).toHaveLength(0);
		});

		test('of client-info is sent once its element shows again', async () => {
			const info = '<p id="i" data-bails-on-client-info="/p?e=i.client-info"></p>';
			page(row('a') + '<p id="i" data-bails-placeholder></p>' + row('b'));

			click('#a');
			click('#b');
			server.requests[0].answer(json({ v: 1, updates: [{ id: 'i', html: info }] }));
			await settle();
			server.requests[1].answer(json({ v: 1, updates: [{ id: 'i', html: '<p id="i" data-bails-placeholder></p>' }] }));
			await settle();
			expect(server.requests).toHaveLength(2);
			click('#a');
			server.requests[2].answer(json({ v: 1, updates: [{ id: 'i', html: info }] }));
			await settle();

			expect(server.requests[3].url).toBe('/p?e=i.client-info');
		});
	});

	test('the fields are read when the event happens, the tokens when the request goes', async () => {
		page(COUNTER);

		click('#bails-increment');
		click('button[name="save"]');
		(document.getElementById('bails-form:name') as HTMLInputElement).value = 'changed later';
		server.requests[0].answer(json({ v: 1, state: '7f3a.9' }));
		await settle();

		expect(server.body(1)).toEqual([
			['bails-state', '7f3a.9'],
			['bails-token', 'tok'],
			['name', 'An'],
			['save', '1']
		]);
	});
});

describe('typed input', () => {
	test('an update keeps the focus, the caret and what the user is typing', async () => {
		page(COUNTER);
		const input = document.getElementById('bails-form:name') as HTMLInputElement;
		input.focus();
		type('#bails-form\\:name', 'Ana');
		input.value = 'Anabel';
		input.setSelectionRange(3, 3);

		server.requests[0].answer(
			json({
				v: 1,
				updates: [
					{
						id: 'bails-form',
						html: '<form id="bails-form" data-bails-on-submit="/counter?e=form.submit"><input id="bails-form:name" name="name" value="Ana" class="ok"><button name="save" value="1">Save</button></form>'
					}
				]
			})
		);
		await settle();

		expect(document.getElementById('bails-form:name')).toBe(input);
		expect(input.className).toBe('ok');
		expect(input.value).toBe('Anabel');
		expect(document.activeElement).toBe(input);
		expect([input.selectionStart, input.selectionEnd]).toEqual([3, 3]);
	});

	test('the answer of a form sent with Enter clears the focused field it took the text of, the caret within (#859)', async () => {
		page('<form id="bails-f" data-bails-on-submit="/p?e=f.submit"><input name="message" value=""><button>Send</button></form>');
		const input = document.querySelector('input')!;
		input.focus();
		input.value = 'hello';
		input.setSelectionRange(5, 5);
		document.querySelector('form')!.requestSubmit();
		expect(new URLSearchParams(server.requests[0].init.body as string).get('message')).toBe('hello');

		server.requests[0].answer(
			json({ v: 1, updates: [{ id: 'bails-f', html: '<form id="bails-f"><input name="message" value="hi"><button>Send</button></form>' }] })
		);
		await settle();

		expect(input.value).toBe('hi');
		expect(document.activeElement).toBe(input);
		expect([input.selectionStart, input.selectionEnd]).toEqual([2, 2]);
	});

	test('a focused field keeps what the user typed after its own request went, or against another element\'s answer (#859)', async () => {
		const form = '<form id="bails-f" data-bails-on-submit="/p?e=f.submit"><input name="message" value=""><button>Send</button></form>';
		page('<span id="bails-go" data-bails-on-click="/p?e=go.click"></span>' + form);
		const input = document.querySelector('input')!;
		input.focus();
		input.value = 'hello';
		document.querySelector('form')!.requestSubmit();
		type('input', 'hello there');

		server.requests[0].answer(json({ v: 1, updates: [{ id: 'bails-f', html: form }] }));
		await settle();
		expect(input.value).toBe('hello there');

		click('#bails-go');
		server.requests[1].answer(json({ v: 1, updates: [{ id: 'bails-f', html: form }] }));
		await settle();
		expect(input.value).toBe('hello there');
	});

	test('a control the user changed while the request was on its way keeps the change', async () => {
		page('<form id="bails-f"><input type="checkbox" name="news" data-bails-on-change="/p?e=f:news.change"><span id="bails-n">0</span></form>');
		const box = document.querySelector('input')!;
		box.checked = true;
		box.dispatchEvent(new Event('change', { bubbles: true }));
		box.checked = false;
		box.dispatchEvent(new Event('change', { bubbles: true }));

		server.requests[0].answer(
			json({ v: 1, updates: [{ id: 'bails-f', html: '<form id="bails-f"><input type="checkbox" name="news" checked><span id="bails-n">1</span></form>' }] })
		);
		await settle();

		expect(box.checked).toBe(false);
		expect(document.getElementById('bails-n')!.textContent).toBe('1');
	});

	test('a radio button the user chose while the request was on its way stays chosen against another of its group (#858)', async () => {
		const group = (checked: string): string =>
			`<form id="bails-f"><input type="radio" id="s" name="size" value="s"${checked === 's' ? ' checked' : ''}><input type="radio" id="m" name="size" value="m"${checked === 'm' ? ' checked' : ''}></form>`;
		page(group('s') + '<span id="bails-go" data-bails-on-click="/p?e=go.click"></span>');
		document.getElementById('bails-go')!.click();
		const [s, m] = [document.getElementById('s') as HTMLInputElement, document.getElementById('m') as HTMLInputElement];
		m.checked = true;
		m.dispatchEvent(new Event('change', { bubbles: true }));

		server.requests[0].answer(json({ v: 1, updates: [{ id: 'bails-f', html: group('s') }] }));
		await settle();
		expect([s.checked, m.checked]).toEqual([false, true]);

		document.getElementById('bails-go')!.click();
		server.requests[1].answer(json({ v: 1, updates: [{ id: 'bails-f', html: group('s') }] }));
		await settle();
		expect([s.checked, m.checked]).toEqual([true, false]);
	});

	test('a password keeps what the user typed until the answer of a submit, which the server never writes (#495)', async () => {
		const form = (value: string) =>
			'<form id="bails-f" data-bails-on-submit="/p?e=f.submit"><input type="password" name="pw" value="' +
			value +
			'"><input type="checkbox" name="news" data-bails-on-change="/p?e=f:news.change"><button name="go" value="1">Go</button></form>';
		page(form(''));
		const password = document.querySelector<HTMLInputElement>('input[name="pw"]')!;
		password.value = 'typed secret';
		const box = document.querySelector<HTMLInputElement>('input[name="news"]')!;
		box.checked = true;
		box.dispatchEvent(new Event('change', { bubbles: true }));

		server.requests[0].answer(json({ v: 1, updates: [{ id: 'bails-f', html: form('') }] }));
		await settle();
		expect(password.value).toBe('typed secret');

		click('button[name="go"]');
		server.requests[1].answer(json({ v: 1, updates: [{ id: 'bails-f', html: form('') }] }));
		await settle();
		expect(password.value).toBe('');
	});

	test('a control the user did not touch takes the server\'s value', async () => {
		page(COUNTER);
		const input = document.getElementById('bails-form:name') as HTMLInputElement;
		input.value = 'typed before';

		click('#bails-increment');
		server.requests[0].answer(json(fixture('update')));
		await settle();

		expect(input.value).toBe('Ana');
	});

	test('the element that had the focus has it again after it was replaced', async () => {
		page('<div id="bails-box"><input id="field" value="abc"></div>');
		const input = document.getElementById('field') as HTMLInputElement;
		input.focus();
		input.setSelectionRange(1, 2);
		document.body.insertAdjacentHTML('beforeend', '<a id="go" data-bails-on-click="/p?e=go.click">go</a>');

		click('#go');
		server.requests[0].answer(json({ v: 1, updates: [{ id: 'bails-box', html: '<section id="bails-box"><input id="field" value="abc"></section>' }] }));
		await settle();

		const now = document.getElementById('field') as HTMLInputElement;
		expect(now).not.toBe(input);
		expect(document.activeElement).toBe(now);
		expect([now.selectionStart, now.selectionEnd]).toEqual([1, 2]);
	});
});

describe('replacing an element whole (#852)', () => {
	const go = '<a id="go" data-bails-on-click="/p?e=go.click">go</a>';

	/** Answers the first request with an update of `bails-box` to `html`. */
	async function answer(html: string): Promise<void> {
		click('#go');
		server.requests[0].answer(json({ v: 1, updates: [{ id: 'bails-box', html }] }));
		await settle();
	}

	test('an element that asks to be replaced loses what the user typed and what a script changed, and gets the focus back', async () => {
		page(`<div id="bails-box"><input id="field" value="abc"></div>${go}`);
		const box = document.getElementById('bails-box')!;
		box.classList.add('scripted');
		const input = document.getElementById('field') as HTMLInputElement;
		input.focus();
		input.value = 'typed';
		input.setSelectionRange(1, 2);
		const told: string[] = [];
		client.api().onNodeAdded((element) => told.push(`added ${element.id} ${element.isConnected}`));
		client.api().onNodeRemoving((element) => told.push(`removing ${element.id} ${element.isConnected}`));

		await answer('<div id="bails-box" data-bails-replace="1"><input id="field" value="abc"></div>');

		const now = document.getElementById('field') as HTMLInputElement;
		expect(now).not.toBe(input);
		expect(document.getElementById('bails-box')).not.toBe(box);
		expect(document.getElementById('bails-box')!.className).toBe('');
		expect(now.value).toBe('abc');
		expect(document.activeElement).toBe(now);
		expect([now.selectionStart, now.selectionEnd]).toEqual([1, 2]);
		expect(told).toEqual(['removing bails-box true', 'added bails-box true']);
	});

	test('the page replaces every update when its meta says so, unless the element asks to be morphed', async () => {
		page(`<div id="bails-box"><input id="field" value="abc"></div>${go}`);
		const meta = document.createElement('meta');
		meta.setAttribute('name', 'bails-replace');
		meta.setAttribute('content', '1');
		document.head.append(meta);
		const input = document.getElementById('field') as HTMLInputElement;

		await answer('<div id="bails-box"><input id="field" value="abc"></div>');
		expect(document.getElementById('field')).not.toBe(input);

		const replaced = document.getElementById('field');
		server.requests.length = 0;
		await answer('<div id="bails-box" data-bails-replace="0"><input id="field" value="abc"></div>');
		expect(document.getElementById('field')).toBe(replaced);
	});

	test('the caret comes back only into a field of the same kind', async () => {
		page(`<div id="bails-box"><input id="field" value="abc"></div>${go}`);
		const input = document.getElementById('field') as HTMLInputElement;
		input.focus();
		input.setSelectionRange(1, 2);

		await answer('<div id="bails-box" data-bails-replace="1"><textarea id="field">abcdef</textarea></div>');

		const now = document.getElementById('field') as HTMLTextAreaElement;
		expect(document.activeElement).toBe(now);
		expect([now.selectionStart, now.selectionEnd]).not.toEqual([1, 2]);
	});
});

describe('an answer with the whole page (#1611)', () => {
	test('gives the page its body, title and token, keeps its elements, and runs and loads nothing of it', async () => {
		page('<form id="form"><input id="field" name="field"></form><a id="go" data-bails-on-click="/p?e=go.click">go</a>');
		const input = document.getElementById('field') as HTMLInputElement;
		input.focus();
		const told: string[] = [];
		client.api().onNodeAdded((element) => told.push(element.id));

		click('#go');
		server.requests[0].answer(
			json({
				v: 1,
				state: 'stateless.b.n',
				page:
					'<!doctype html><html><head><title>Said</title><script>window.ran = 1</script></head><body class="told">' +
					'<p id="said">said</p><form id="form"><input id="field" name="field" class="bails-invalid"></form>' +
					'<script>window.ran = 2</script></body></html>'
			})
		);
		await settle();

		expect(document.title).toBe('Said');
		expect(document.body.className).toBe('told');
		expect(document.getElementById('said')!.textContent).toBe('said');
		expect(document.getElementById('field')).toBe(input);
		expect(document.activeElement).toBe(input);
		expect(input.className).toBe('bails-invalid');
		expect(document.querySelector('meta[name="bails-state"]')!.getAttribute('content')).toBe('stateless.b.n');
		expect(document.getElementById('go')).toBeNull();
		expect(told).toContain('said');
		expect((window as unknown as { ran?: number }).ran).toBeUndefined();
		document.body.removeAttribute('class');
	});
});

describe('the calls of a page', () => {
	afterEach(() => document.querySelector('meta[name="bails-calls"]')?.remove());

	/** A second client, of a page whose head keeps `calls`, which registers the functions `notify` and `fail`. */
	function loaded(calls: string): { made: unknown[][]; stop: () => void } {
		page('<p>Saved.</p>');
		const meta = document.createElement('meta');
		meta.setAttribute('name', 'bails-calls');
		meta.setAttribute('content', calls);
		document.head.append(meta);
		const made: unknown[][] = [];
		const other = new Client({ window, fetch: server.fetch, assign: vi.fn(), reload: vi.fn() });
		other.register('notify', (...args: unknown[]) => made.push(args));
		other.register('fail', () => {
			throw new Error('failed');
		});
		return { made, stop: other.listen() };
	}

	test('are made once the page has loaded, in order, after the scripts registered them', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const { made, stop } = loaded(
			'[{"name":"notify","args":["Saved.",{"type":"success"}]},{"name":"fail"},{"name":"missing"},{"name":"notify"}]'
		);
		expect(made).toEqual([]);

		await Promise.resolve();

		expect(made).toEqual([['Saved.', { type: 'success' }], []]);
		expect(error).toHaveBeenCalledWith('Bails: the function "fail" failed', expect.any(Error));
		expect(error).toHaveBeenCalledWith('Bails: no function is registered as "missing"');
		await settle();
		expect(made).toHaveLength(2);
		stop();
	});

	test('wait for the page to be read while it loads', async () => {
		const ready = vi.spyOn(document, 'readyState', 'get').mockReturnValue('loading');
		const { made, stop } = loaded('[{"name":"notify","args":[1]}]');
		await settle();
		expect(made).toEqual([]);

		ready.mockReturnValue('interactive');
		document.dispatchEvent(new Event('DOMContentLoaded'));
		document.dispatchEvent(new Event('DOMContentLoaded'));

		expect(made).toEqual([[1]]);
		stop();
	});

	test('are none when the page keeps none, or they are no JSON', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const { made, stop } = loaded('[{"name":"notify"');
		await settle();

		expect(made).toEqual([]);
		expect(error).toHaveBeenCalledWith('Bails: the calls of the page are not JSON', expect.any(SyntaxError));
		stop();
	});

	test('are not made by a client stopped before the page loaded', async () => {
		const { made, stop } = loaded('[{"name":"notify"}]');
		stop();
		await settle();

		expect(made).toEqual([]);
	});
});

describe('the host', () => {
	test('is told when an update adds an element and before it takes one out', async () => {
		page('<ul id="bails-list"><li id="a">a</li><li id="b">b</li></ul><a id="go" data-bails-on-click="/p?e=go.click">go</a>');
		const told: string[] = [];
		const api = client.api();
		api.onNodeAdded((element) => told.push(`added ${element.id} ${element.isConnected}`));
		const stopRemoving = api.onNodeRemoving((element) => told.push(`removing ${element.id} ${element.isConnected}`));

		click('#go');
		server.requests[0].answer(
			json({ v: 1, updates: [{ id: 'bails-list', html: '<ul id="bails-list"><li id="a">a</li><li id="c">c</li></ul>' }] })
		);
		await settle();

		expect(told).toEqual(['removing b true', 'added c true']);

		stopRemoving();
		click('#go');
		server.requests[1].answer(json({ v: 1, updates: [{ id: 'bails-list', html: '<ul id="bails-list"></ul>' }] }));
		await settle();
		expect(told).toEqual(['removing b true', 'added c true']);
	});

	const ROWS = `<ul id="bails-list">
		<li id="bails-list:1"><a id="one" href="#">1</a></li>
		<li id="bails-list:2"><a id="two" href="#">2</a></li>
		<li id="bails-list:3"><button disabled>3</button><a id="three" href="#">3</a></li>
	</ul><a id="go" data-bails-on-click="/p?e=go.click">go</a>`;

	test('an answer takes elements out, as the protocol says, and skips those the page lacks (#1393)', async () => {
		page(`<span id="bails-count">3</span>${ROWS}`);
		const told: string[] = [];
		client.api().onNodeRemoving((element) => told.push(`removing ${element.id} ${element.isConnected}`));
		const kept = document.getElementById('bails-list:1');

		click('#go');
		server.requests[0].answer(json(fixture('remove')));
		await settle();

		expect(told).toEqual(['removing bails-list:2 true']);
		expect(document.getElementById('bails-count')!.textContent).toBe('2');
		expect(document.getElementById('bails-list')!.children).toHaveLength(2);
		expect(document.getElementById('bails-list:1')).toBe(kept);
	});

	test('the page itself stays whatever an answer takes out (#1393)', async () => {
		page(ROWS);
		document.body.id = 'body';

		click('#go');
		server.requests[0].answer(json({ v: 1, removals: ['body', '', 7, null] }));
		await settle();
		expect(document.body.id).toBe('body');
		expect(document.getElementById('bails-list')).not.toBeNull();

		click('#go');
		server.requests[1].answer(json({ v: 1, removals: 'bails-list' }));
		await settle();
		expect(document.getElementById('bails-list')).not.toBeNull();
		document.body.removeAttribute('id');
	});

	test.each([
		['the next element that takes it', 'two', ['bails-list:2'], 'three'],
		['the one after several that leave', 'one', ['bails-list:1', 'bails-list:2'], 'three'],
		['the one before the last', 'three', ['bails-list:3'], 'two'],
		['what is around the last one', 'two', ['bails-list:3', 'bails-list:2', 'bails-list:1'], 'bails-list'],
		['where it was', 'one', ['bails-list:2'], 'one']
	])('the focus of an element that leaves goes to %s (#1393)', async (_where, from, removals, to) => {
		page(ROWS);
		click('#go');
		document.getElementById(from)!.focus();

		server.requests[0].answer(json({ v: 1, removals }));
		await settle();

		expect(document.activeElement!.id).toBe(to);
	});

	test('the focus an answer asks for goes before that of an element that leaves (#1393)', async () => {
		page(ROWS);
		const focused: string[] = [];
		click('#go');
		document.getElementById('two')!.focus();
		document.addEventListener('focusin', (event) => focused.push((event.target as Element).id));

		server.requests[0].answer(json({ v: 1, removals: ['bails-list:2'], focus: 'one' }));
		await settle();

		expect(focused).toEqual(['one']);
	});

	test('a widget is left alone while its version stays, and replaced whole when it changes', async () => {
		page('<div id="bails-t"><div id="grid" data-bails-widget="1"></div><span>0</span></div><a id="go" data-bails-on-click="/p?e=go.click">go</a>');
		const grid = document.getElementById('grid')!;
		grid.innerHTML = '<table><tr><td>rows drawn in the browser</td></tr></table>';
		const told: string[] = [];
		client.topics.subscribe(Topic.DOM_NODE_ADDED, (_event, element: Element) => told.push(`added ${element.id}`));
		client.topics.subscribe(Topic.DOM_NODE_REMOVING, (_event, element: Element) => told.push(`removing ${element.id}`));

		click('#go');
		server.requests[0].answer(
			json({ v: 1, updates: [{ id: 'bails-t', html: '<div id="bails-t"><div id="grid" data-bails-widget="1"></div><span>1</span></div>' }] })
		);
		await settle();
		expect(document.getElementById('grid')).toBe(grid);
		expect(grid.textContent).toBe('rows drawn in the browser');
		expect(told).toEqual([]);

		click('#go');
		server.requests[1].answer(
			json({ v: 1, updates: [{ id: 'bails-t', html: '<div id="bails-t"><div id="grid" data-bails-widget="2"></div><span>2</span></div>' }] })
		);
		await settle();
		expect(document.getElementById('grid')).not.toBe(grid);
		expect(told).toEqual(['removing grid', 'added grid']);
	});
});

describe('errors and the veil', () => {
	test('an error status shows a message, drops the waiting requests and takes the veil away', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);
		const statuses: number[] = [];
		document.addEventListener('bails:error', (event) => statuses.push((event as CustomEvent).detail.status), { once: true });

		click('#bails-increment');
		click('#bails-increment');
		server.requests[0].answer(new Response('Forbidden', { status: 403 }));
		await settle();

		expect(statuses).toEqual([403]);
		expect(server.requests).toHaveLength(1);
		const message = document.querySelector('.bails-error')!;
		expect(message.getAttribute('role')).toBe('alert');
		expect(message.textContent).toBe('The page could not be updated. Please try again.');
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
		expect(document.querySelector('.bails-veil')).toBeNull();

		message.dispatchEvent(new MouseEvent('click', { bubbles: true }));
		expect(document.querySelector('.bails-error')).toBeNull();

		click('#bails-increment');
		expect(server.requests).toHaveLength(2);
	});

	test('a listener that cancels bails:error shows its own message', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);
		document.addEventListener('bails:error', (event) => event.preventDefault(), { once: true });

		click('#bails-increment');
		server.requests[0].answer(new Response('', { status: 500 }));
		await settle();

		expect(document.querySelector('.bails-error')).toBeNull();
	});

	test('an error with a page of its own goes there, once bails:error was heard (#1138)', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);
		const statuses: number[] = [];
		document.addEventListener('bails:error', (event) => statuses.push((event as CustomEvent).detail.status), { once: true });
		click('#bails-increment');
		server.requests[0].answer(new Response('', { status: 500, headers: { 'bails-error-page': '/_bails/error?e=sealed' } }));
		await settle();
		expect(statuses).toEqual([500]);
		expect(environment.assign).toHaveBeenCalledWith('/_bails/error?e=sealed');
		expect(document.querySelector('.bails-error')).toBeNull();
	});

	test.each(['https://evil.example/_bails/error?e=1', '//evil.example', 'javascript:alert(1)', '/orders'])(
		'an error page at %s is not gone to, and the message is shown',
		async (url) => {
			vi.spyOn(console, 'error').mockImplementation(() => undefined);
			page(COUNTER);
			click('#bails-increment');
			server.requests[0].answer(new Response('', { status: 500, headers: { 'bails-error-page': url } }));
			await settle();
			expect(environment.assign).not.toHaveBeenCalled();
			expect(document.querySelector('.bails-error')).not.toBeNull();
		}
	);

	test('a listener that cancels bails:error keeps the page from its error page (#1138)', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);
		document.addEventListener('bails:error', (event) => event.preventDefault(), { once: true });
		click('#bails-increment');
		server.requests[0].answer(new Response('', { status: 500, headers: { 'bails-error-page': '/_bails/error?e=1' } }));
		await settle();
		expect(environment.assign).not.toHaveBeenCalled();
		expect(document.querySelector('.bails-error')).toBeNull();
	});

	test('no answer at all is an error with status 0', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);
		client.configure({ errorText: 'Sin conexión' });
		const statuses: number[] = [];
		document.addEventListener('bails:error', (event) => statuses.push((event as CustomEvent).detail.status), { once: true });

		click('#bails-increment');
		server.requests[0].fail(new TypeError('Failed to fetch'));
		await settle();

		expect(statuses).toEqual([0]);
		expect(document.querySelector('.bails-error')!.textContent).toBe('Sin conexión');
	});

	test('an answer that is not JSON is an error', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(new Response('<html>login</html>', { status: 200, headers: { 'Content-Type': 'text/html' } }));
		await settle();

		expect(document.querySelector('.bails-error')).not.toBeNull();
	});

	test('a request with no answer in time is an error', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);
		client.configure({ timeout: 1000 });

		click('#bails-increment');
		await vi.advanceTimersByTimeAsync(999);
		expect(document.querySelector('.bails-error')).toBeNull();
		await vi.advanceTimersByTimeAsync(1);

		expect(document.querySelector('.bails-error')).not.toBeNull();
	});

	test('the page is busy while a request waits, and veiled after a moment', async () => {
		page(COUNTER);

		click('#bails-increment');
		expect(document.documentElement.classList.contains('bails-busy')).toBe(true);
		await vi.advanceTimersByTimeAsync(299);
		expect(document.querySelector('.bails-veil')).toBeNull();
		await vi.advanceTimersByTimeAsync(1);
		expect(document.querySelector('.bails-veil')).not.toBeNull();
		expect(document.querySelector('.bails-veil > .bails-veil-spinner')).not.toBeNull();

		server.requests[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);

		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
		expect(document.querySelector('.bails-veil')).toBeNull();
	});

	test("a request that fails takes the page's veil and its spinner away (#800)", async () => {
		page(COUNTER);

		click('#bails-increment');
		await vi.advanceTimersByTimeAsync(300);
		expect(document.querySelector('.bails-veil-spinner')).not.toBeNull();

		server.requests[0].fail(new TypeError('offline'));
		await vi.advanceTimersByTimeAsync(0);

		expect(document.querySelector('.bails-veil')).toBeNull();
		expect(document.querySelector('.bails-veil-spinner')).toBeNull();
	});

	test('the calls whose attributes name elements in v veil each of them, not the page (#784)', async () => {
		page(COUNTER + '<div id="rows">Rows</div><button id="delete">Delete</button><input id="filter">');
		document.querySelector('#bails-increment')!.setAttribute('data-bails-ajax', '{"click":{"v":["rows","delete","gone"]}}');

		click('#bails-increment');
		await vi.advanceTimersByTimeAsync(299);
		expect(document.querySelector('.bails-local-veil')).toBeNull();
		await vi.advanceTimersByTimeAsync(1);

		expect(document.querySelectorAll('.bails-local-veil')).toHaveLength(2);
		expect(document.querySelector('.bails-veil')).toBeNull();

		server.requests[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);

		expect(document.querySelector('.bails-local-veil')).toBeNull();
	});

	test('the calls whose ids in v name no element show no veil at all (#784)', async () => {
		page(COUNTER);
		document.querySelector('#bails-increment')!.setAttribute('data-bails-ajax', '{"click":{"v":["gone"]}}');

		click('#bails-increment');
		await vi.advanceTimersByTimeAsync(10_000);

		expect(document.querySelector('.bails-veil')).toBeNull();
		expect(document.querySelector('.bails-local-veil')).toBeNull();
	});

	test("the page's veil shows after the delay its meta element says (#462)", async () => {
		page(COUNTER);
		document.head.insertAdjacentHTML('beforeend', '<meta name="bails-veil" content="1000">');

		click('#bails-increment');
		await vi.advanceTimersByTimeAsync(999);
		expect(document.querySelector('.bails-veil')).toBeNull();
		await vi.advanceTimersByTimeAsync(1);
		expect(document.querySelector('.bails-veil')).not.toBeNull();
	});

	test('a page whose meta element says none is busy but never veiled (#462)', async () => {
		page(COUNTER);
		document.head.insertAdjacentHTML('beforeend', '<meta name="bails-veil" content="none">');

		click('#bails-increment');
		expect(document.documentElement.classList.contains('bails-busy')).toBe(true);
		await vi.advanceTimersByTimeAsync(10_000);
		expect(document.querySelector('.bails-veil')).toBeNull();
	});

	test("a script's veilDelay wins over the page's (#462)", async () => {
		page(COUNTER);
		document.head.insertAdjacentHTML('beforeend', '<meta name="bails-veil" content="none">');
		client.configure({ veilDelay: 50 });

		click('#bails-increment');
		await vi.advanceTimersByTimeAsync(50);
		expect(document.querySelector('.bails-veil')).not.toBeNull();
	});

	test('a meta element that is no delay is left aside (#462)', async () => {
		page(COUNTER);
		document.head.insertAdjacentHTML('beforeend', '<meta name="bails-veil" content="-5">');

		click('#bails-increment');
		await vi.advanceTimersByTimeAsync(299);
		expect(document.querySelector('.bails-veil')).toBeNull();
		await vi.advanceTimersByTimeAsync(1);
		expect(document.querySelector('.bails-veil')).not.toBeNull();
	});

	test('the calls whose attributes say nv neither mark the page busy nor veil it (#487)', async () => {
		page(COUNTER);
		document.querySelector('#bails-increment')!.setAttribute('data-bails-ajax', '{"click":{"nv":true}}');

		click('#bails-increment');
		expect(server.requests).toHaveLength(1);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
		await vi.advanceTimersByTimeAsync(10_000);
		expect(document.querySelector('.bails-veil')).toBeNull();
		expect(document.querySelector('.bails-local-veil')).toBeNull();
	});

	test("the page's veil goes with the last call that wants it, while one without it is on its way (#1485)", async () => {
		page(COUNTER + '<button id="filter" data-bails-on-click="/counter?e=filter.click">Filter</button>');
		document.querySelector('#filter')!.setAttribute('data-bails-ajax', '{"click":{"nv":true}}');

		click('#bails-increment');
		click('#filter');
		await vi.advanceTimersByTimeAsync(100);
		server.requests[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(1000);

		expect(server.requests).toHaveLength(2);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
		expect(document.querySelector('.bails-veil')).toBeNull();

		server.requests[1].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);
		click('#bails-increment');
		click('#filter');
		await vi.advanceTimersByTimeAsync(300);
		expect(document.querySelector('.bails-veil')).not.toBeNull();
		server.requests[2].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);

		expect(server.requests).toHaveLength(4);
		expect(document.querySelector('.bails-veil')).toBeNull();
	});

	test("a call that veils elements keeps the page busy but takes the page's veil away (#1485)", async () => {
		page(COUNTER + '<div id="rows">Rows</div><button id="find" data-bails-on-click="/counter?e=find.click">Find</button>');
		document.querySelector('#find')!.setAttribute('data-bails-ajax', '{"click":{"v":["rows"]}}');

		click('#bails-increment');
		click('#find');
		await vi.advanceTimersByTimeAsync(300);
		expect(document.querySelector('.bails-veil')).not.toBeNull();
		server.requests[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);

		expect(document.documentElement.classList.contains('bails-busy')).toBe(true);
		expect(document.querySelector('.bails-veil')).toBeNull();
		expect(document.querySelectorAll('.bails-local-veil')).toHaveLength(1);
		await vi.advanceTimersByTimeAsync(1000);
		expect(document.querySelector('.bails-veil')).toBeNull();
	});

	test('a quick answer shows no veil', async () => {
		page(COUNTER);
		client.configure({ veilDelay: 50 });

		click('#bails-increment');
		server.requests[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(100);

		expect(document.querySelector('.bails-veil')).toBeNull();
	});

	test('a veil takes Enter and Space from what it covers, but not where they type (#736)', async () => {
		page(COUNTER + '<textarea id="notes"></textarea><div id="free" data-bails-veil="free"><button id="b">B</button></div>');
		const key = (selector: string, k: string): boolean =>
			document.querySelector(selector)!.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
		expect(key('#bails-increment', 'Enter')).toBe(true);

		click('#bails-increment');
		await vi.advanceTimersByTimeAsync(300);

		expect(key('#bails-increment', 'Enter')).toBe(false);
		expect(key('#bails-increment', ' ')).toBe(false);
		expect(key('#bails-increment', 'a')).toBe(true);
		expect(key('[name="save"]', ' ')).toBe(false);
		expect(key('#bails-form\\:name', 'Enter')).toBe(false);
		expect(key('#bails-form\\:name', ' ')).toBe(true);
		expect(key('#notes', 'Enter')).toBe(true);
		expect(key('#notes', ' ')).toBe(true);

		server.requests[0].answer(json({ v: 1 }));
		await vi.advanceTimersByTimeAsync(0);
		expect(key('#bails-increment', 'Enter')).toBe(true);
	});

	test('a local veil takes Enter and Space from its own part only (#736)', async () => {
		page(COUNTER + '<div id="part" data-bails-veil><button id="go" data-bails-on-click="/counter?e=go.click">Go</button></div>');
		const key = (selector: string, k: string): boolean =>
			document.querySelector(selector)!.dispatchEvent(new KeyboardEvent('keyup', { key: k, bubbles: true, cancelable: true }));

		click('#go');
		await vi.advanceTimersByTimeAsync(300);

		expect(document.querySelector('.bails-local-veil')).not.toBeNull();
		expect(key('#go', ' ')).toBe(false);
		expect(key('#bails-increment', 'Enter')).toBe(true);
	});
});

describe('a stopped client', () => {
	test('with a request on its way and one waiting never shows a veil, and leaves no timer behind (#72)', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);

		click('#bails-increment');
		click('button[name="save"]');
		await vi.advanceTimersByTimeAsync(299);
		stop();

		expect(vi.getTimerCount()).toBe(0);
		expect(server.requests[0].init.signal!.aborted).toBe(true);
		await vi.advanceTimersByTimeAsync(120_000);
		expect(document.querySelector('.bails-veil')).toBeNull();
		expect(document.querySelector('.bails-error')).toBeNull();
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
		expect(server.requests).toHaveLength(1);
		expect(error).not.toHaveBeenCalled();
	});

	test('takes its veil and its message away', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(COUNTER);

		click('#bails-increment');
		server.requests[0].answer(new Response('', { status: 500 }));
		await settle();
		click('#bails-increment');
		await vi.advanceTimersByTimeAsync(300);
		expect(document.querySelector('.bails-veil')).not.toBeNull();
		expect(document.querySelector('.bails-error')).toBeNull();
		server.requests[1].answer(new Response('', { status: 500 }));
		await settle();
		click('#bails-increment');
		await vi.advanceTimersByTimeAsync(300);
		expect(document.querySelector('.bails-veil')).not.toBeNull();

		stop();

		expect(document.querySelector('.bails-veil')).toBeNull();
		expect(document.querySelector('.bails-error')).toBeNull();
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
	});

	test('applies no answer that comes after all, and sends nothing more', async () => {
		page(COUNTER);
		const ran: string[] = [];
		client.register('highlight', () => ran.push('highlight'));
		let answer: (response: Response) => void = () => undefined;
		server.fetch.mockImplementationOnce((url, init) => {
			server.requests.push({ url, init, answer: () => undefined, fail: () => undefined });
			// A fetch that does not heed the signal.
			return new Promise<Response>((resolve) => (answer = resolve));
		});

		click('#bails-increment');
		stop();
		answer(json(fixture('update')));
		await settle();

		expect(document.getElementById('bails-count')!.textContent).toBe('4');
		expect(document.querySelector('meta[name="bails-state"]')!.getAttribute('content')).toBe('7f3a.3');
		expect(ran).toEqual([]);
		expect(client.api().fire(document.getElementById('bails-increment')!, 'click')).toBe(false);
		type('#bails-form\\:name', 'Ana');
		expect(server.requests).toHaveLength(1);
		expect(document.querySelector('.bails-veil')).toBeNull();
	});

	test('waits no longer for the head items of an answer, and applies none of it', async () => {
		page('<div id="bails-orders"></div>' + COUNTER);
		const ran: unknown[][] = [];
		client.register('highlight', (...args: never[]) => ran.push(args));

		click('#bails-increment');
		server.requests[0].answer(json(fixture('head')));
		await settle();
		expect(vi.getTimerCount()).toBeGreaterThan(0);

		stop();

		expect(vi.getTimerCount()).toBe(0);
		document.head.querySelectorAll('[data-bails-head]').forEach((element) => element.dispatchEvent(new Event('load')));
		await settle();
		expect(document.getElementById('bails-orders')!.hasAttribute('data-bails-widget')).toBe(false);
		expect(ran).toEqual([]);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
		document.head.querySelectorAll('[data-bails-head]').forEach((element) => element.remove());
	});

	test('listens again and sends again when it is started again', async () => {
		page(COUNTER);
		stop();

		stop = client.listen();
		click('#bails-increment');
		server.requests[0].answer(json(fixture('update')));
		await settle();

		expect(document.getElementById('bails-count')!.textContent).toBe('5');
	});
});
