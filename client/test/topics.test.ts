import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, type Api, type Attributes, type Environment } from '../src/client.ts';
import { Topic, Topics, type TopicEvent } from '../src/topics.ts';

function json(answer: unknown, status = 200): Response {
	return new Response(JSON.stringify(answer), { status, headers: { 'Content-Type': 'application/json' } });
}

/** A fetch whose answers the test gives, one by one, when it wants. */
class Server {
	readonly requests: Array<{ url: string; init: RequestInit; answer(response: Response): void; fail(error: unknown): void }> = [];
	readonly fetch = vi.fn(
		(url: string, init: RequestInit) =>
			new Promise<Response>((resolve, reject) => {
				this.requests.push({ url, init, answer: resolve, fail: reject });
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

let server: Server;
let environment: Environment;
let client: Client;
let bails: Api;
let stop: () => void;
/** What the subscribers of every topic and the call listeners were told, in order. */
let told: string[];

async function settle(): Promise<void> {
	await vi.advanceTimersByTimeAsync(0);
}

function page(body: string): void {
	document.head.innerHTML = '<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">';
	document.body.innerHTML = body;
}

function click(selector: string): void {
	document.querySelector(selector)!.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
}

/** What a topic or a handler got after the attributes, briefly. */
function brief(args: unknown[]): string {
	return args
		.map((arg) => (arg instanceof Error || arg instanceof DOMException ? arg.name : JSON.stringify(arg)))
		.join(' ');
}

/** Notes every topic published, with its attributes' event and URL, and what else it got. */
function hearEverything(): void {
	bails.Event.subscribe('*', (event: TopicEvent, attrs: Attributes, ...rest: unknown[]) => {
		const what = attrs && typeof attrs === 'object' && 'u' in attrs ? `${attrs.e} ${attrs.u}` : '';
		told.push([event.type, what, brief(rest)].filter((part) => part !== '').join(' '));
	});
}

/** A call listener that notes each of its moments. */
function noting(name: string, more: Record<string, (attrs: Attributes) => unknown> = {}): void {
	const note =
		(moment: string) =>
		(attrs: Attributes, ...rest: unknown[]): unknown => {
			told.push([`${name}.${moment}`, brief(rest)].filter((part) => part !== '').join(' '));
			return more[moment]?.(attrs);
		};
	bails.ajaxCallListener(name, {
		init: note('init'),
		before: note('before'),
		precondition: note('precondition'),
		beforeSend: note('beforeSend'),
		after: note('after'),
		success: note('success'),
		failure: note('failure'),
		complete: note('complete'),
		done: note('done')
	});
}

const LINK = '<span id="bails-count">0</span><a id="bails-go" href="#" data-bails-on-click="/p?e=go.click">Go</a>';
const LISTENED =
	'<span id="bails-count">0</span>' +
	'<a id="bails-go" href="#" data-bails-on-click="/p?e=go.click" data-bails-call-listeners="confirm audit">Go</a>';
const COUNTED = { v: 1, state: '7f3a.4', updates: [{ id: 'bails-count', html: '<span id="bails-count">1</span>' }] };

beforeEach(() => {
	vi.useFakeTimers();
	server = new Server();
	environment = { window, fetch: server.fetch, assign: vi.fn(), reload: vi.fn() };
	client = new Client(environment);
	bails = client.api();
	stop = client.listen();
	told = [];
	history.replaceState(null, '', '/p');
});

afterEach(() => {
	stop();
	expect(vi.getTimerCount()).toBe(0);
	vi.useRealTimers();
	vi.restoreAllMocks();
	document.body.innerHTML = '';
	document.documentElement.className = '';
});

describe('the topics', () => {
	test('call their subscribers in order, then those of every topic, each with the topic first', () => {
		const topics = new Topics();
		const heard: string[] = [];
		topics.subscribe('*', (event, value: string) => heard.push(`* ${event.type} ${value}`));
		topics.subscribe('/a', (event, value: string) => heard.push(`one ${event.type} ${value}`));
		topics.subscribe('/a', (event, value: string) => heard.push(`two ${event.type} ${value}`));

		expect(topics.publish('/a', 'x')).toBe(true);
		topics.publish('/b', 'y');

		expect(heard).toEqual(['one /a x', 'two /a x', '* /a x', '* /b y']);
	});

	test('stop calling a subscriber its function stops, or that unsubscribe names, or every one', () => {
		const topics = new Topics();
		const heard: string[] = [];
		const one = (): void => void heard.push('one');
		const two = (): void => void heard.push('two');
		const stopOne = topics.subscribe('/a', one);
		topics.subscribe('/a', one);
		topics.subscribe('/a', two);
		topics.subscribe('/b', two);

		stopOne();
		topics.publish('/a');
		expect(heard).toEqual(['one', 'two']);

		topics.unsubscribe('/a', one);
		topics.publish('/a');
		expect(heard).toEqual(['one', 'two', 'two']);

		topics.unsubscribe('/a');
		topics.publish('/a');
		topics.publish('/b');
		expect(heard).toEqual(['one', 'two', 'two', 'two']);

		topics.unsubscribe();
		topics.publish('/b');
		expect(heard).toEqual(['one', 'two', 'two', 'two']);
	});

	test('log a subscriber that throws, and call the others; a subscriber that returns false is told back', () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const topics = new Topics();
		const heard: string[] = [];
		topics.subscribe('/a', () => {
			throw new Error('broken');
		});
		topics.subscribe('/a', () => false);
		topics.subscribe('/a', () => void heard.push('last'));

		expect(topics.publish('/a')).toBe(false);

		expect(heard).toEqual(['last']);
		expect(error).toHaveBeenCalledWith('Bails: a subscriber of /a failed', expect.any(Error));
	});

	test('take a function and a topic', () => {
		expect(() => bails.Event.subscribe('', () => undefined)).toThrow(TypeError);
		expect(() => bails.Event.subscribe('/a', 'no' as never)).toThrow(TypeError);
		expect(() => bails.Event.publish('' as never)).toThrow(TypeError);
	});

	test('have the names of Wicket\'s', () => {
		expect(bails.Event.Topic).toBe(Topic);
		expect(Topic.AJAX_CALL_PRECONDITION).toBe('/ajax/call/precondition');
		expect(Topic.AJAX_CALL_BEFORE_SEND).toBe('/ajax/call/beforeSend');
		expect(Topic.DOM_NODE_REMOVING).toBe('/dom/node/removing');
		expect(Topic.WEBSOCKET_CLOSED).toBe('/websocket/closed');
		expect(Object.isFrozen(Topic)).toBe(true);
	});

	test('have names of Bails\' own for the downloads (#179)', () => {
		expect(Topic.DOWNLOAD_BEFORE).toBe('/download/before');
		expect(Topic.DOWNLOAD_SUCCESS).toBe('/download/success');
		expect(Topic.DOWNLOAD_FAILURE).toBe('/download/failure');
	});
});

describe('an Ajax call', () => {
	test('publishes its moments in order, each after its element\'s call listeners, with its attributes', async () => {
		page(LISTENED);
		noting('confirm');
		noting('audit');
		hearEverything();

		click('#bails-go');
		expect(server.requests).toHaveLength(1);
		const sent = told.length;
		server.requests[0].answer(json(COUNTED));
		await settle();

		expect(told).toEqual([
			'confirm.init',
			'audit.init',
			'/ajax/call/init click /p?e=go.click',
			'confirm.before',
			'audit.before',
			'/ajax/call/before click /p?e=go.click',
			'confirm.precondition',
			'audit.precondition',
			'/ajax/call/precondition click /p?e=go.click',
			'confirm.beforeSend',
			'audit.beforeSend',
			'/ajax/call/beforeSend click /p?e=go.click',
			'confirm.after',
			'audit.after',
			'/ajax/call/after click /p?e=go.click',
			`confirm.success ${JSON.stringify(COUNTED)} 200`,
			`audit.success ${JSON.stringify(COUNTED)} 200`,
			`/ajax/call/success click /p?e=go.click ${JSON.stringify(COUNTED)} 200`,
			'confirm.complete 200',
			'audit.complete 200',
			'/ajax/call/complete click /p?e=go.click 200',
			'confirm.done',
			'audit.done',
			'/ajax/call/done click /p?e=go.click'
		]);
		// `after` comes once the request is on its way, before its answer.
		expect(told[sent - 1]).toBe('/ajax/call/after click /p?e=go.click');
		expect(document.getElementById('bails-count')!.textContent).toBe('1');
	});

	test('has the attributes of the element, the event and the form', async () => {
		page(
			'<form id="bails-form" data-bails-on-submit="/p?e=form.submit"><input name="name" value="Ana"><button>Save</button></form>' +
				'<a href="#" data-bails-on-click="/p?e=bare.click">Bare</a>' +
				'<div id="bails-widget" data-bails-on-pick="/p?e=widget.pick"></div>'
		);
		const seen: Attributes[] = [];
		bails.Event.subscribe(Topic.AJAX_CALL_INIT, (_event, attrs: Attributes) => void seen.push(attrs));

		document.querySelector('button')!.click();
		server.requests[0].answer(json({ v: 1 }));
		await settle();
		click('a');
		server.requests[1].answer(json({ v: 1 }));
		await settle();
		bails.fire(document.getElementById('bails-widget')!, 'pick', { row: 3 });

		expect(seen.map(({ u, e, c, f, ep }) => ({ u, e, c, f, ep }))).toEqual([
			{ u: '/p?e=form.submit', e: 'submit', c: 'bails-form', f: 'bails-form', ep: [{ name: 'name', value: 'Ana' }] },
			{ u: '/p?e=bare.click', e: 'click', c: '', f: undefined, ep: [] },
			{ u: '/p?e=widget.pick', e: 'pick', c: 'bails-widget', f: undefined, ep: [{ name: 'row', value: '3' }] }
		]);
		expect(seen[0].element).toBe(document.querySelector('form'));
		expect(seen[0].event?.type).toBe('submit');
		expect(seen[1].event).toBeInstanceOf(MouseEvent);
		expect(seen[2].event).toBeUndefined();
		expect(seen[0].socket).toBe(false);
	});

	test('sends the fields its listeners add up to the precondition, but none of the client\'s own', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(LISTENED);
		bails.ajaxCallListener('confirm', { init: (attrs) => void attrs.ep.push({ name: 'at', value: 'init' }) });
		bails.ajaxCallListener('audit', { precondition: (attrs) => void attrs.ep.push({ name: 'n', value: 2 }) });
		bails.Event.subscribe(Topic.AJAX_CALL_BEFORE, (_event, attrs: Attributes) => {
			attrs.ep.push({ name: 'at', value: 'before' }, { name: 'skip', value: null }, { name: 'bails-state', value: 'x' });
		});
		bails.Event.subscribe(Topic.AJAX_CALL_BEFORE_SEND, (_event, attrs: Attributes) => {
			attrs.ep.push({ name: 'late', value: 'beforeSend' });
		});
		bails.Event.subscribe(Topic.AJAX_CALL_AFTER, (_event, attrs: Attributes) => {
			attrs.ep.push({ name: 'late', value: 'after' });
		});

		click('#bails-go');

		expect(server.fields(0)).toEqual([
			['at', 'init'],
			['at', 'before'],
			['n', '2']
		]);
		expect(new URLSearchParams(String(server.requests[0].init.body)).getAll('bails-state')).toEqual(['7f3a.3']);
		expect(error).toHaveBeenCalledWith(
			"Bails: the field bails-state is the client's own, so the call does not send another"
		);
		server.requests[0].answer(json({ v: 1 }));
		await settle();
	});

	test('is cancelled by its element\'s precondition that returns false, and is done; the next goes', async () => {
		page(LISTENED + '<a id="bails-other" href="#" data-bails-on-click="/p?e=other.click">Other</a>');
		let allow = false;
		noting('confirm', { precondition: () => allow });
		noting('audit');
		hearEverything();

		click('#bails-go');
		click('#bails-other');
		await settle();

		expect(server.requests.map((request) => request.url)).toEqual(['/p?e=other.click']);
		expect(told.slice(0, 8)).toEqual([
			'confirm.init',
			'audit.init',
			'/ajax/call/init click /p?e=go.click',
			'confirm.before',
			'audit.before',
			'/ajax/call/before click /p?e=go.click',
			'confirm.precondition',
			'confirm.done'
		]);
		expect(told[8]).toBe('audit.done');
		expect(told[9]).toBe('/ajax/call/done click /p?e=go.click');
		expect(told).not.toContain('/ajax/call/precondition click /p?e=go.click');
		server.requests[0].answer(json({ v: 1 }));
		await settle();

		allow = true;
		click('#bails-go');
		expect(server.requests.map((request) => request.url)).toEqual(['/p?e=other.click', '/p?e=go.click']);
		server.requests[1].answer(json({ v: 1 }));
		await settle();
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
	});

	test('is cancelled by a subscriber of the precondition topic that returns false', async () => {
		page(LINK);
		bails.Event.subscribe(Topic.AJAX_CALL_PRECONDITION, (_event, attrs: Attributes) => attrs.e !== 'click');
		hearEverything();

		click('#bails-go');
		await settle();

		expect(server.requests).toHaveLength(0);
		expect(told).toEqual([
			'/ajax/call/init click /p?e=go.click',
			'/ajax/call/before click /p?e=go.click',
			'/ajax/call/precondition click /p?e=go.click',
			'/ajax/call/done click /p?e=go.click'
		]);
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);
	});

	test('that fails publishes its failure before the error event, then complete and done, then the done of those that waited', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(LISTENED + '<a id="bails-other" href="#" data-bails-on-click="/p?e=other.click">Other</a>');
		noting('audit');
		bails.Event.subscribe(Topic.AJAX_CALL_FAILURE, (_event, attrs: Attributes, error: unknown, status: number) =>
			void told.push(`failure ${attrs.e} ${(error as Error).message} ${status}`)
		);
		bails.Event.subscribe(Topic.AJAX_CALL_COMPLETE, (_event, attrs: Attributes, status: number) =>
			void told.push(`complete ${attrs.u} ${status}`)
		);
		bails.Event.subscribe(Topic.AJAX_CALL_DONE, (_event, attrs: Attributes) => void told.push(`done ${attrs.u}`));
		document.addEventListener('bails:error', () => told.push('bails:error'), { once: true });

		click('#bails-go');
		click('#bails-other');
		told = [];
		server.requests[0].answer(new Response('Oops', { status: 500 }));
		await settle();

		expect(told).toEqual([
			'audit.failure Error 500',
			'failure click the answer is 500, not JSON 500',
			'bails:error',
			'audit.complete 500',
			'complete /p?e=go.click 500',
			'audit.done',
			'done /p?e=go.click',
			'done /p?e=other.click'
		]);
		expect(server.requests).toHaveLength(1);
		expect(document.querySelector('.bails-error')).not.toBeNull();
	});

	test('without an answer in time fails with no status, and leaves no timer', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		client.configure({ timeout: 5_000 });
		page(LINK);
		hearEverything();

		click('#bails-go');
		told = [];
		await vi.advanceTimersByTimeAsync(5_000);

		expect(told).toEqual([
			'/ajax/call/failure click /p?e=go.click AbortError 0',
			'/ajax/call/complete click /p?e=go.click 0',
			'/ajax/call/done click /p?e=go.click'
		]);
	});

	test('whose input a newer one of the same field replaced while it waited is done', async () => {
		page(
			'<a id="bails-go" href="#" data-bails-on-click="/p?e=go.click">Go</a>' +
				'<input id="bails-name" name="name" data-bails-on-input="/p?e=name.input">'
		);
		const input = document.querySelector<HTMLInputElement>('#bails-name')!;
		bails.Event.subscribe(Topic.AJAX_CALL_INIT, (_event, attrs: Attributes) => void told.push(`init ${brief([attrs.ep])}`));
		bails.Event.subscribe(Topic.AJAX_CALL_DONE, (_event, attrs: Attributes) => void told.push(`done ${brief([attrs.ep])}`));

		click('#bails-go');
		input.value = 'A';
		input.dispatchEvent(new Event('input', { bubbles: true }));
		input.value = 'An';
		input.dispatchEvent(new Event('input', { bubbles: true }));

		expect(told).toEqual([
			'init []',
			'init [{"name":"name","value":"A"}]',
			'init [{"name":"name","value":"An"}]',
			'done [{"name":"name","value":"A"}]'
		]);
		server.requests[0].answer(json({ v: 1 }));
		await settle();
		expect(server.fields(1)).toEqual([['name', 'An']]);
		server.requests[1].answer(json({ v: 1 }));
		await settle();
	});

	test('whose answer sends the browser elsewhere succeeds, and those that waited are done', async () => {
		page(LINK + '<a id="bails-other" href="#" data-bails-on-click="/p?e=other.click">Other</a>');
		hearEverything();

		click('#bails-go');
		click('#bails-other');
		told = [];
		server.requests[0].answer(json({ v: 1, redirect: '/elsewhere' }));
		await settle();

		expect(environment.assign).toHaveBeenCalledWith('/elsewhere');
		expect(told).toEqual([
			'/ajax/call/dropped click /p?e=other.click "leave"',
			'/ajax/call/done click /p?e=other.click',
			'/ajax/call/success click /p?e=go.click {"v":1,"redirect":"/elsewhere"} 200',
			'/ajax/call/complete click /p?e=go.click 200',
			'/ajax/call/done click /p?e=go.click'
		]);
	});

	test('of a client stopped while it is on its way publishes nothing more', async () => {
		page(LINK);
		hearEverything();

		click('#bails-go');
		stop();
		await settle();

		expect(told.at(-1)).toBe('/ajax/call/after click /p?e=go.click');
		expect(told).toHaveLength(5);
		stop = client.listen();
	});

	test('goes on when a listener throws, which is logged', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(LISTENED);
		bails.ajaxCallListener('confirm', {
			before: () => {
				throw new Error('broken');
			}
		});
		bails.ajaxCallListener('audit', {});
		bails.Event.subscribe(Topic.AJAX_CALL_BEFORE, () => {
			throw new Error('broken too');
		});

		click('#bails-go');
		server.requests[0].answer(json(COUNTED));
		await settle();

		expect(document.getElementById('bails-count')!.textContent).toBe('1');
		expect(error).toHaveBeenCalledWith('Bails: the before of the Ajax call listener "confirm" failed', expect.any(Error));
		expect(error).toHaveBeenCalledWith('Bails: a subscriber of /ajax/call/before failed', expect.any(Error));
	});
});

describe('an Ajax call listener', () => {
	test('is an object of the handlers of the call\'s moments, under a name', () => {
		expect(() => bails.ajaxCallListener('', {})).toThrow(TypeError);
		expect(() => bails.ajaxCallListener('two words', {})).toThrow(TypeError);
		expect(() => bails.ajaxCallListener('confirm', null as never)).toThrow(TypeError);
		expect(() => bails.ajaxCallListener('confirm', { befor: () => undefined } as never)).toThrow(
			'Bails: befor is no handler of an Ajax call listener'
		);
		expect(() => bails.ajaxCallListener('confirm', { before: 'x' } as never)).toThrow(TypeError);
		bails.ajaxCallListener('app.confirm-delete_2', { precondition: () => true });
	});

	test('that no script registered is logged when its element makes a call, which goes on', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(LISTENED);
		bails.ajaxCallListener('audit', {});

		click('#bails-go');

		expect(error).toHaveBeenCalledWith('Bails: no Ajax call listener is registered as "confirm"');
		expect(server.requests).toHaveLength(1);
		server.requests[0].answer(json({ v: 1 }));
		await settle();
	});

	test('registered again under its name takes the place of the one before', async () => {
		page(LISTENED);
		bails.ajaxCallListener('audit', {});
		bails.ajaxCallListener('confirm', { before: () => void told.push('first') });
		bails.ajaxCallListener('confirm', { before: () => void told.push('second') });

		click('#bails-go');
		server.requests[0].answer(json({ v: 1 }));
		await settle();

		expect(told).toEqual(['second']);
	});
});

describe('the names before the topics', () => {
	test('are the topics\' subscribers, with what they publish', async () => {
		page('<ul id="bails-list"><li id="a">a</li></ul><a id="go" href="#" data-bails-on-click="/p?e=go.click">go</a>');
		const heard: string[] = [];
		bails.onNodeAdded((element) => heard.push(`added ${element.id}`));
		bails.onNodeRemoving((element) => heard.push(`removing ${element.id}`));
		bails.Event.subscribe(Topic.DOM_NODE_ADDED, (_event, element: Element) => heard.push(`topic ${element.id}`));

		click('#go');
		server.requests[0].answer(json({ v: 1, updates: [{ id: 'bails-list', html: '<ul id="bails-list"><li id="b">b</li></ul>' }] }));
		await settle();

		expect(heard).toEqual(['removing a', 'added b', 'topic b']);
		expect(() => bails.onNodeAdded('no' as never)).toThrow('Bails: a listener of the elements added is a function');
	});
});

describe('a call that waits or never goes (#1608)', () => {
	/** Notes who waits, who is dropped and who is done, by its component. */
	function hearWaits(): void {
		const who = (attrs: Attributes): string => String(/e=(\w+)/.exec(attrs.u)?.[1]);
		bails.Event.subscribe(Topic.AJAX_CALL_QUEUED, (_event, attrs: Attributes, channel: string) => void told.push(`queued ${who(attrs)} "${channel}"`));
		bails.Event.subscribe(Topic.AJAX_CALL_DROPPED, (_event, attrs: Attributes, reason: string) => void told.push(`dropped ${who(attrs)} ${reason}`));
		bails.Event.subscribe(Topic.AJAX_CALL_DONE, (_event, attrs: Attributes) => void told.push(`done ${who(attrs)}`));
	}

	function link(name: string, attributes?: object): string {
		const ajax = attributes ? ` data-bails-ajax='${JSON.stringify({ click: attributes })}'` : '';
		return `<a id="${name}" href="#" data-bails-on-click="/p?e=${name}.click"${ajax}>${name}</a>`;
	}

	async function answer(n: number, body: unknown = { v: 1 }): Promise<void> {
		server.requests[n].answer(json(body));
		await settle();
	}

	test('has the names of Wicket\'s topics', () => {
		expect(Topic.AJAX_CALL_QUEUED).toBe('/ajax/call/queued');
		expect(Topic.AJAX_CALL_DROPPED).toBe('/ajax/call/dropped');
	});

	test('waits with its channel, and one that goes at once does not wait', async () => {
		page(link('a') + link('b') + link('c', { ch: 'save|queue' }));
		hearWaits();

		click('#a');
		expect(told).toEqual([]);
		click('#b');
		click('#c');
		expect(told).toEqual(['queued b ""', 'queued c "save"']);
		await answer(0);
		await answer(1);
		await answer(2);
		expect(told.slice(2)).toEqual(['done a', 'done b', 'done c']);
	});

	test('is dropped by a newer one of a drop channel, or by an active channel, then done', async () => {
		page(link('a') + link('b', { ch: 'x|drop' }) + link('c', { ch: 'x|drop' }) + link('d', { ch: 'x|active' }));
		hearWaits();

		click('#a');
		click('#b');
		click('#c');
		click('#d');
		expect(told).toEqual(['queued b "x"', 'dropped b drop', 'done b', 'queued c "x"', 'dropped d active', 'done d']);
		await answer(0);
		await answer(1);
	});

	test('is dropped by a newer event while its throttle holds it, with no done, as it had no init', async () => {
		page(link('a', { tr: { d: 100 } }));
		hearWaits();

		click('#a');
		click('#a');
		expect(told).toEqual(['dropped a throttle']);
		await vi.advanceTimersByTimeAsync(100);
		await answer(0);
		expect(told).toEqual(['dropped a throttle', 'done a']);
	});

	test('is dropped by a newer input of its control, which waits in its place', async () => {
		page(link('a') + '<input id="n" name="n" data-bails-on-input="/p?e=n.input">');
		hearWaits();
		const input = document.querySelector('#n')!;

		click('#a');
		input.dispatchEvent(new Event('input', { bubbles: true }));
		input.dispatchEvent(new Event('input', { bubbles: true }));
		expect(told).toEqual(['queued n ""', 'dropped n newer', 'done n', 'queued n ""']);
		await answer(0);
		await answer(1);
	});

	test('is dropped when the one before it fails', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(link('a') + link('b'));
		hearWaits();

		click('#a');
		click('#b');
		server.requests[0].answer(new Response('', { status: 500 }));
		await settle();
		expect(told).toEqual(['queued b ""', 'done a', 'dropped b failure', 'done b']);
	});

	test('is dropped as the page goes away, in the queue or held by its throttle', async () => {
		page(link('a') + link('b') + link('c', { tr: { d: 100 } }));
		hearWaits();

		click('#a');
		click('#b');
		click('#c');
		await answer(0, { v: 1, redirect: '/elsewhere' });
		expect(told).toEqual(['queued b ""', 'dropped b leave', 'done b', 'dropped c leave', 'done a']);
	});

	test('is dropped when its timer left the page while it waited', async () => {
		page(link('a') + '<p id="t" data-bails-on-timer="/p?e=t.timer" data-bails-timer="1000"></p>');
		stop();
		stop = client.listen();
		hearWaits();

		click('#a');
		await vi.advanceTimersByTimeAsync(1000);
		await answer(0, { v: 1, updates: [{ id: 't', html: '<p id="t"></p>' }] });
		expect(told).toEqual(['queued t ""', 'done a', 'dropped t gone', 'done t']);
		expect(server.requests).toHaveLength(1);
	});

	test('cancelled by a precondition is done, not dropped', () => {
		page(link('a'));
		hearWaits();
		bails.Event.subscribe(Topic.AJAX_CALL_PRECONDITION, () => false);

		click('#a');
		expect(told).toEqual(['done a']);
	});

	test('runs the handlers of its element\'s listeners', async () => {
		page(link('a') + link('b', { ch: 'x|drop' }).replace('<a ', '<a data-bails-call-listeners="wait" '));
		bails.ajaxCallListener('wait', {
			queued: (_attrs, channel) => void told.push(`queued ${channel}`),
			dropped: (_attrs, reason) => void told.push(`dropped ${reason}`)
		});

		click('#a');
		click('#b');
		click('#b');
		expect(told).toEqual(['queued x', 'dropped drop', 'queued x']);
		await answer(0);
		await answer(1);
	});
});
