/*
 * The attributes of an element's Ajax calls (#186): the events the client hears, channels, throttles, the browser's
 * default action, how far an event goes, a call's timeout, and child selectors.
 */

import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { type Attributes, Client, type Environment } from '../src/client.ts';
import { Topic } from '../src/topics.ts';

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

	/** The fields of request `n` after the tokens. */
	fields(n: number): Array<[string, string]> {
		return Array.from(new URLSearchParams(String(this.requests[n].init.body))).slice(2);
	}

	/** Answers the last request, and lets the client apply it. */
	async answer(): Promise<void> {
		this.requests[this.requests.length - 1].answer(json({ v: 1 }));
		await settle();
	}
}

let server: Server;
let client: Client;
let stop: () => void;

async function settle(): Promise<void> {
	await vi.advanceTimersByTimeAsync(0);
}

function page(body: string): void {
	document.head.innerHTML = '<meta name="bails-state" content="7f3a.3"><meta name="bails-token" content="tok">';
	document.body.innerHTML = body;
}

/** The attribute of the Ajax attributes `calls`, escaped for the markup. */
function ajax(calls: Record<string, unknown>): string {
	return `data-bails-ajax="${JSON.stringify(calls).replaceAll('"', '&quot;')}"`;
}

function dispatch(selector: string, type: string, init: EventInit = { bubbles: true, cancelable: true }): Event {
	const event = new Event(type, init);
	document.querySelector(selector)!.dispatchEvent(event);
	return event;
}

function click(selector: string): boolean {
	return document.querySelector(selector)!.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
}

function type(selector: string, value: string): void {
	const input = document.querySelector<HTMLInputElement>(selector)!;
	input.value = value;
	input.dispatchEvent(new Event('input', { bubbles: true }));
}

/** The moments published, as `<topic> <url>`. */
function moments(): string[] {
	const told: string[] = [];
	for (const topic of [Topic.AJAX_CALL_INIT, Topic.AJAX_CALL_DONE]) {
		client.topics.subscribe(topic, (event, attrs) => {
			const call = attrs as Attributes;
			told.push(`${event.type.split('/').pop()} ${call.u}${call.ep.length > 0 ? ` ${String(call.ep[0].value)}` : ''}`);
		});
	}
	return told;
}

beforeEach(() => {
	vi.useFakeTimers();
	server = new Server();
	const environment: Environment = { window, fetch: server.fetch, assign: vi.fn(), reload: vi.fn() };
	client = new Client(environment);
	stop = client.listen();
});

afterEach(() => {
	stop();
	expect(vi.getTimerCount()).toBe(0);
	vi.useRealTimers();
	vi.restoreAllMocks();
	document.body.innerHTML = '';
	document.documentElement.className = '';
});

describe('the events the client hears', () => {
	test('one that bubbles comes from the element or one inside it', () => {
		page('<div data-bails-on-contextmenu="/p?e=card.contextmenu"><span id="in">x</span></div><textarea id="t" data-bails-on-paste="/p?e=t.paste"></textarea>');

		dispatch('#in', 'contextmenu');
		dispatch('#t', 'paste');

		expect(server.urls).toEqual(['/p?e=card.contextmenu']);
	});

	test('one that does not bubble comes from the element itself alone', async () => {
		page('<div id="card" data-bails-on-mouseenter="/p?e=card.mouseenter"><span id="in">x</span></div><input id="f" data-bails-on-blur="/p?e=f.blur">');

		dispatch('#in', 'mouseenter', { bubbles: false });
		expect(server.urls).toEqual([]);
		dispatch('#card', 'mouseenter', { bubbles: false });
		dispatch('#f', 'blur', { bubbles: false });
		await server.answer();

		expect(server.urls).toEqual(['/p?e=card.mouseenter', '/p?e=f.blur']);
	});

	test("the browser's select and close are not heard: scripts fire events of those names", () => {
		page('<div data-bails-on-select="/p?e=tabs.select"><input id="f" value="text"></div><dialog id="d" data-bails-on-close="/p?e=d.close"></dialog>');

		dispatch('#f', 'select');
		dispatch('#d', 'close', { bubbles: false });

		expect(server.urls).toEqual([]);
	});

	test('a behavior of several events sends each', async () => {
		page('<input id="k" data-bails-on-keydown="/p?e=k.keydown" data-bails-on-keyup="/p?e=k.keyup">');

		dispatch('#k', 'keydown');
		dispatch('#k', 'keyup');
		await server.answer();

		expect(server.urls).toEqual(['/p?e=k.keydown', '/p?e=k.keyup']);
	});

	test('attributes that are not JSON are logged, and the event is sent as without them', () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page('<a id="a" href="#" data-bails-on-click="/p?e=a.click" data-bails-ajax="{nope">A</a>');

		click('#a');

		expect(server.urls).toEqual(['/p?e=a.click']);
		expect(error).toHaveBeenCalledWith('Bails: the Ajax attributes of an element are not JSON', expect.anything());
	});
});

describe('the events an element names', () => {
	const listens = (name: string, more = '') =>
		`<div id="${name}" data-bails-listens="${name}" data-bails-on-${name}="/p?e=${name}" ${more}><b id="in-${name}">x</b></div>`;

	/** Shows `body`, and has the client listen anew. */
	function shows(body: string): void {
		stop();
		page(body);
		stop = client.listen();
	}

	test('come from the element, and from those inside it when they bubble', async () => {
		shows(listens('toggle') + listens('moved'));

		dispatch('#in-toggle', 'toggle', { bubbles: false });
		expect(server.urls).toEqual([]);
		dispatch('#toggle', 'toggle', { bubbles: false });
		expect(server.urls).toEqual(['/p?e=toggle']);
		await server.answer();
		dispatch('#in-moved', 'moved');
		expect(server.urls).toEqual(['/p?e=toggle', '/p?e=moved']);
	});

	test('keep the case of their names', () => {
		shows(listens('itemMoved'));

		dispatch('#itemMoved', 'itemmoved');
		expect(server.urls).toEqual([]);
		dispatch('#itemMoved', 'itemMoved');
		expect(server.urls).toEqual(['/p?e=itemMoved']);
	});

	// A colon is tested in a browser, by named_events.rs: jsdom matches no attribute whose name has one.
	test('may have dots and underscores in their names', async () => {
		shows(
			'<div id="box" data-bails-listens="shown.bs.modal item.moved_on" data-bails-on-shown.bs.modal="/p?e=box.shown.bs.modal" data-bails-on-item.moved_on="/p?e=box.item.moved_on"><b id="in">x</b></div>'
		);

		dispatch('#in', 'shown.bs.modal');
		await server.answer();
		dispatch('#in', 'item.moved_on');
		await server.answer();
		expect(client.fire(document.querySelector('#in')!, 'shown.bs.modal')).toBe(true);
		expect(client.fire(document.querySelector('#in')!, 'shown.bs')).toBe(false);
		expect(() => client.fire(document.querySelector('#in')!, 'a"]b')).toThrow(TypeError);

		expect(server.urls).toEqual(['/p?e=box.shown.bs.modal', '/p?e=box.item.moved_on', '/p?e=box.shown.bs.modal']);
	});

	test('leave alone an element whose script fires an event of the name', () => {
		shows(`<div data-bails-on-select="/p?e=tabs.select"><input id="field"></div>${listens('select')}`);

		dispatch('#field', 'select');
		expect(server.urls).toEqual([]);
		client.fire(document.querySelector('#field')!, 'select');
		expect(server.urls).toEqual(['/p?e=tabs.select']);
	});

	test('are sent also when a script prevented their default action', () => {
		shows(listens('drop'));
		const zone = document.querySelector('#drop')!;
		zone.addEventListener('drop', (event) => event.preventDefault());

		dispatch('#in-drop', 'drop');
		expect(server.urls).toEqual(['/p?e=drop']);
	});

	test('take the attributes of their calls', async () => {
		shows(
			listens('scroll', ajax({ scroll: { tr: { d: 200 } } })) +
				`<div data-bails-listens="wheel" data-bails-on-wheel="/p?e=around">${listens('wheel', ajax({ wheel: { pd: true, sp: 'bubble' } }))}</div>`
		);

		dispatch('#scroll', 'scroll', { bubbles: false });
		dispatch('#scroll', 'scroll', { bubbles: false });
		expect(server.urls).toEqual([]);
		await vi.advanceTimersByTimeAsync(200);
		expect(server.urls).toEqual(['/p?e=scroll']);
		await server.answer();

		expect(dispatch('#wheel', 'wheel').defaultPrevented).toBe(true);
		await server.answer();
		expect(server.urls).toEqual(['/p?e=scroll', '/p?e=wheel', '/p?e=around']);
	});

	test('are listened for once an answer brings them, and no longer once none names them', async () => {
		const added = vi.spyOn(document, 'addEventListener');
		const removed = vi.spyOn(document, 'removeEventListener');
		shows('<a id="more" href="#" data-bails-on-click="/p?e=more">More</a><p id="box"></p>');
		expect(added.mock.calls.some(([type]) => type === 'ended')).toBe(false);

		const update = async (html: string): Promise<void> => {
			click('#more');
			server.requests[server.requests.length - 1].answer(json({ v: 1, updates: [{ id: 'box', html }] }));
			await settle();
		};
		await update('<p id="box" data-bails-listens="ended" data-bails-on-ended="/p?e=box"></p>');
		dispatch('#box', 'ended', { bubbles: false });
		expect(server.urls).toEqual(['/p?e=more', '/p?e=box']);
		await server.answer();
		expect(added.mock.calls.filter(([type]) => type === 'ended')).toHaveLength(2);

		await update('<p id="box"></p>');
		expect(removed.mock.calls.filter(([type]) => type === 'ended')).toHaveLength(2);
	});
});

describe('channels', () => {
	test('a call of a drop channel takes the place of the one of its channel that waits, which is done unsent', async () => {
		const told = moments();
		const search = ajax({ input: { ch: 'search|drop' } });
		page(`<a id="a" href="#" data-bails-on-click="/p?e=a.click">A</a><input id="q" name="q" data-bails-on-input="/p?e=q.input" ${search}><input id="r" name="r" data-bails-on-input="/p?e=r.input" ${search}>`);

		click('#a');
		type('#q', 'b');
		type('#r', 'bo');
		type('#q', 'boo');
		await server.answer();
		await server.answer();

		expect(server.urls).toEqual(['/p?e=a.click', '/p?e=q.input']);
		expect(server.fields(1)).toEqual([['q', 'boo']]);
		expect(told).toEqual([
			'init /p?e=a.click',
			'init /p?e=q.input b',
			'init /p?e=r.input bo',
			'done /p?e=q.input b',
			'init /p?e=q.input boo',
			'done /p?e=r.input bo',
			'done /p?e=a.click',
			'done /p?e=q.input boo'
		]);
	});

	test('a call of an active channel is not sent while one of its channel waits or is on its way', async () => {
		const told = moments();
		const save = ajax({ click: { ch: 'save|active' } });
		page(`<a id="s" href="#" data-bails-on-click="/p?e=s.click" ${save}>Save</a><a id="t" href="#" data-bails-on-click="/p?e=t.click" ${save}>Too</a>`);

		click('#s');
		click('#s');
		click('#t');
		await server.answer();
		click('#t');

		expect(server.urls).toEqual(['/p?e=s.click', '/p?e=t.click']);
		expect(told.slice(0, 5)).toEqual([
			'init /p?e=s.click',
			'init /p?e=s.click',
			'done /p?e=s.click',
			'init /p?e=t.click',
			'done /p?e=t.click'
		]);
	});

	test("a queue channel waits in order, and an init may choose a call's channel", async () => {
		client.topics.subscribe(Topic.AJAX_CALL_INIT, (_event, attrs) => {
			(attrs as Attributes).ch = 'all|active';
		});
		page('<a id="a" href="#" data-bails-on-click="/p?e=a.click">A</a><a id="b" href="#" data-bails-on-click="/p?e=b.click">B</a>');

		click('#a');
		click('#b');
		await server.answer();

		expect(server.urls).toEqual(['/p?e=a.click']);
	});
});

describe('throttles', () => {
	test('hold an event, and send the newest that came meanwhile once the delay is over', async () => {
		page(`<input id="q" name="q" data-bails-on-input="/p?e=q.input" ${ajax({ input: { tr: { d: 300 } } })}>`);

		type('#q', 'a');
		await vi.advanceTimersByTimeAsync(200);
		type('#q', 'ab');
		await vi.advanceTimersByTimeAsync(99);
		expect(server.urls).toEqual([]);
		await vi.advanceTimersByTimeAsync(1);
		expect(server.fields(0)).toEqual([['q', 'ab']]);

		type('#q', 'abc');
		await server.answer();
		await vi.advanceTimersByTimeAsync(300);
		expect(server.fields(1)).toEqual([['q', 'abc']]);
	});

	test('that postpone start the delay again with each event: a debounce', async () => {
		page(`<input id="q" name="q" data-bails-on-input="/p?e=q.input" ${ajax({ input: { tr: { d: 300, p: true } } })}>`);

		for (const text of ['a', 'ab', 'abc']) {
			type('#q', text);
			await vi.advanceTimersByTimeAsync(200);
		}
		expect(server.urls).toEqual([]);
		await vi.advanceTimersByTimeAsync(100);

		expect(server.fields(0)).toEqual([['q', 'abc']]);
	});

	test('of one id hold the events of several elements together, and run no moment for those replaced', async () => {
		const told = moments();
		const rows = ajax({ click: { tr: { id: 'rows', d: 100 } } });
		page(`<a id="a" href="#" data-bails-on-click="/p?e=a.click" ${rows}>A</a><a id="b" href="#" data-bails-on-click="/p?e=b.click" ${rows}>B</a>`);

		click('#a');
		click('#b');
		await vi.advanceTimersByTimeAsync(100);

		expect(server.urls).toEqual(['/p?e=b.click']);
		expect(told).toEqual(['init /p?e=b.click']);
	});

	test('hold the events a script fires too', async () => {
		page(`<div id="w" data-bails-on-action="/p?e=w.action" ${ajax({ action: { tr: { d: 50, p: true } } })}></div>`);
		const element = document.getElementById('w')!;

		expect(client.fire(element, 'action', { n: 1 })).toBe(true);
		client.fire(element, 'action', { n: 2 });
		await vi.advanceTimersByTimeAsync(50);

		expect(server.fields(0)).toEqual([['n', '2']]);
	});

	test('let go of what they hold when the client stops', () => {
		page(`<input id="q" name="q" data-bails-on-input="/p?e=q.input" ${ajax({ input: { tr: { d: 300 } } })}>`);

		type('#q', 'a');
		expect(vi.getTimerCount()).toBe(1);
		stop();

		expect(vi.getTimerCount()).toBe(0);
	});
});

describe("the browser's default action and how far an event goes", () => {
	test('an element prevents the default action of any event it asks to', () => {
		page(`<input id="k" data-bails-on-keydown="/p?e=k.keydown" ${ajax({ keydown: { pd: true } })}><div id="d" data-bails-on-click="/p?e=d.click">D</div>`);

		expect(dispatch('#k', 'keydown').defaultPrevented).toBe(true);
		expect(click('#d')).toBe(true);
	});

	test("by default the closest element's call goes, and the event reaches the window", async () => {
		const heard = vi.fn();
		window.addEventListener('click', heard);
		page('<div data-bails-on-click="/p?e=outer.click"><a id="in" href="#" data-bails-on-click="/p?e=in.click">In</a></div>');

		click('#in');
		await server.answer();
		window.removeEventListener('click', heard);

		expect(server.urls).toEqual(['/p?e=in.click']);
		expect(heard).toHaveBeenCalledOnce();
	});

	test("bubble sends the calls of the elements around it too, the inner one's first", async () => {
		const bubble = ajax({ click: { sp: 'bubble' } });
		page(`<section data-bails-on-click="/p?e=top.click"><div data-bails-on-click="/p?e=outer.click" ${bubble}><a id="in" href="#" data-bails-on-click="/p?e=in.click" ${bubble}>In</a></div></section>`);

		click('#in');
		await server.answer();
		await server.answer();

		expect(server.urls).toEqual(['/p?e=in.click', '/p?e=outer.click', '/p?e=top.click']);
	});

	test('stop keeps the event from the window, and stop-immediate from the listeners after the client', () => {
		const window_ = vi.fn();
		const after = vi.fn();
		window.addEventListener('click', window_);
		document.addEventListener('click', after);
		page(`<a id="s" href="#" data-bails-on-click="/p?e=s.click" ${ajax({ click: { sp: 'stop' } })}>S</a><a id="i" href="#" data-bails-on-click="/p?e=i.click" ${ajax({ click: { sp: 'stop-immediate' } })}>I</a>`);

		click('#s');
		expect([window_.mock.calls.length, after.mock.calls.length]).toEqual([0, 1]);
		click('#i');
		window.removeEventListener('click', window_);
		document.removeEventListener('click', after);

		expect([window_.mock.calls.length, after.mock.calls.length]).toEqual([0, 1]);
	});
});

describe('timeouts', () => {
	test("a call's own timeout takes the place of the client's", async () => {
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(`<a id="a" href="#" data-bails-on-click="/p?e=a.click" ${ajax({ click: { rt: 500 } })}>A</a>`);

		click('#a');
		await vi.advanceTimersByTimeAsync(499);
		expect(document.querySelector('.bails-error')).toBeNull();
		await vi.advanceTimersByTimeAsync(1);

		expect(document.querySelector('.bails-error')).not.toBeNull();
	});

	test('a listener may change it before the call goes, and zero is no time limit', async () => {
		client.topics.subscribe(Topic.AJAX_CALL_BEFORE, (_event, attrs) => {
			(attrs as Attributes).rt = 0;
		});
		page(`<a id="a" href="#" data-bails-on-click="/p?e=a.click" ${ajax({ click: { rt: 500 } })}>A</a>`);

		click('#a');
		await vi.advanceTimersByTimeAsync(120_000);

		expect(document.querySelector('.bails-error')).toBeNull();
		await server.answer();
	});
});

describe('child selectors', () => {
	const LIST = (selector = 'li') =>
		`<ul id="list" data-bails-on-click="/p?e=list.click" ${ajax({ click: { sel: selector } })}>` +
		'<li id="bails-list:1"><span id="one">One</span></li><li><b id="two">Two</b> <a id="three" href="#three">Three</a></li></ul>';

	test("an element takes the events of its children that match, and sends the child's id", async () => {
		page(LIST());

		click('#one');
		await server.answer();
		expect(click('#two')).toBe(true);
		await server.answer();
		click('#list');

		expect(server.urls).toEqual(['/p?e=list.click', '/p?e=list.click']);
		expect(server.fields(0)).toEqual([['bails-child', 'bails-list:1']]);
		expect(server.fields(1)).toEqual([['bails-child', '']]);
	});

	test("a link child's click is the client's, not the browser's", () => {
		page(LIST('a'));

		expect(click('#three')).toBe(false);
		expect(server.fields(0)).toEqual([['bails-child', 'three']]);
	});

	test('an event from no child that matches goes to the element around it', () => {
		page(`<div data-bails-on-click="/p?e=outer.click">${LIST('a')}</div>`);

		click('#one');

		expect(server.urls).toEqual(['/p?e=outer.click']);
	});

	test('a selector that is no CSS selector matches nothing, which is logged', () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		page(LIST('li[['));

		click('#one');

		expect(server.urls).toEqual([]);
		expect(error).toHaveBeenCalledWith('Bails: "li[[" is no CSS selector', expect.anything());
	});
});

describe('the parameters of a call', () => {
	test('those of the attributes go after the event’s fields, and before a child’s id', async () => {
		page(
			`<ul id="rows" data-bails-on-click="/p?e=rows.click" ${ajax({ click: { sel: 'li', ep: [['list', 'a'], ['list', 'b'], 7] } })}><li id="r1">One</li></ul>` +
				`<input id="f" name="q" data-bails-on-input="/p?e=f.input" ${ajax({ input: { ep: [['page', '2']] } })}>`
		);

		click('#r1');
		await server.answer();
		type('#f', 'x');

		expect(server.fields(0)).toEqual([
			['list', 'a'],
			['list', 'b'],
			['bails-child', 'r1']
		]);
		expect(server.fields(1)).toEqual([
			['q', 'x'],
			['page', '2']
		]);
	});

	test('a function gives them when the call is queued, after its throttle, and its listeners see them', async () => {
		page(`<input id="f" name="q" data-bails-on-input="/p?e=f.input" ${ajax({ input: { tr: { d: 100, p: true }, dep: ['scroll', 'tags'] } })}>`);
		let reads = 0;
		const api = client.api();
		api.parameters('scroll', () => {
			reads++;
			return { top: String(reads * 10) };
		});
		api.parameters('tags', (attrs) => ({ tag: ['red', 'blue'], event: attrs.e }));
		const seen: unknown[] = [];
		client.topics.subscribe(Topic.AJAX_CALL_INIT, (_, attrs) => seen.push((attrs as Attributes).ep.map((field) => field.name)));

		type('#f', 'a');
		type('#f', 'ab');
		await vi.advanceTimersByTimeAsync(100);

		expect(reads).toBe(1);
		expect(server.fields(0)).toEqual([
			['q', 'ab'],
			['top', '10'],
			['tag', 'red'],
			['tag', 'blue'],
			['event', 'input']
		]);
		expect(seen).toEqual([['q', 'top', 'tag', 'tag', 'event']]);
		await server.answer();
	});

	test('the client leaves out and logs what is its own, no string, too long or too many, and goes on', async () => {
		page(`<button id="b" data-bails-on-click="/p?e=b.click" ${ajax({ click: { dep: ['missing', 'throws', 'text', 'bad', 'many'] } })}>Go</button>`);
		const errors = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const api = client.api();
		api.parameters('throws', () => {
			throw new Error('no');
		});
		api.parameters('text', (() => 'scroll') as never);
		api.parameters('bad', () => ({
			'bails-state': 'x',
			'bails-child': 'x',
			s: 'x',
			'a~b': 'x',
			number: 7 as never,
			long: 'é'.repeat(2049),
			kept: 'yes'
		}));
		api.parameters('many', () => ({ n: Array.from({ length: 40 }, (_, at) => String(at)) }));

		click('#b');

		const fields = server.fields(0);
		expect(fields[0]).toEqual(['kept', 'yes']);
		expect(fields.length).toBe(32);
		expect(fields[31]).toEqual(['n', '30']);
		const told = errors.mock.calls.map((call) => String(call[0]));
		expect(told).toEqual([
			'Bails: no function of parameters is registered as "missing"',
			'Bails: the function of parameters "throws" failed',
			'Bails: the function of parameters "text" gave no object of parameters',
			'Bails: "bails-state" is the client\'s own, no parameter of "bad"',
			'Bails: "bails-child" is the client\'s own, no parameter of "bad"',
			'Bails: "s" is the client\'s own, no parameter of "bad"',
			'Bails: "a~b" is the client\'s own, no parameter of "bad"',
			'Bails: the parameter "number" of "bad" is no string',
			'Bails: the parameter "long" of "bad" is longer than 4096 bytes',
			'Bails: a call sends at most 32 parameters of functions'
		]);
		await server.answer();
	});

	test('a function is registered under a name, a function', () => {
		const api = client.api();
		expect(() => api.parameters('a b', () => ({}))).toThrow(TypeError);
		expect(() => api.parameters('a', 'x' as never)).toThrow(TypeError);
	});
});

describe('the fields a call sends', () => {
	test("with f, those of the element's form, but its files and the page's tokens, once the user stopped typing", async () => {
		page(
			`<form id="signup" data-bails-on-input="/p?e=signup.validate" ${ajax({ input: { f: true, tr: { d: 300, p: true } } })}>` +
				'<input type="hidden" name="bails-state" value="old"><input type="hidden" name="bails-token" value="old">' +
				'<input id="name" name="name" value="Ana"><input name="age" value="7"><input type="file" name="photo">' +
				'<input type="checkbox" name="terms" value="on" checked><input type="checkbox" name="news" value="on"></form>'
		);
		const forms: Array<string | undefined> = [];
		client.topics.subscribe(Topic.AJAX_CALL_INIT, (_event, attrs) => forms.push((attrs as Attributes).f));

		type('#name', 'An');
		type('#name', 'Ann');
		await vi.advanceTimersByTimeAsync(299);
		expect(server.requests).toHaveLength(0);
		await vi.advanceTimersByTimeAsync(1);

		expect(server.urls).toEqual(['/p?e=signup.validate']);
		expect(server.fields(0)).toEqual([
			['name', 'Ann'],
			['age', '7'],
			['terms', 'on']
		]);
		// Its listeners get the id of the form, as a submit's.
		expect(forms).toEqual(['signup']);
		await server.answer();
	});

	test("with f, a form inside another, a <div>, sends the fields of the <form> around it, as its submit", async () => {
		page(
			'<form id="person"><input name="name" value="Ana">' +
				`<div id="address" data-bails-on-input="/p?e=person.address.validate" ${ajax({ input: { f: true } })}>` +
				'<input id="street" name="address:street" value=""></div></form>'
		);

		type('#street', 'Calle 50');

		expect(server.fields(0)).toEqual([
			['name', 'Ana'],
			['address:street', 'Calle 50']
		]);
		await server.answer();
	});

	test('with sr, those inside the element, without a form, as a form would send them but its files', async () => {
		page(
			'<input name="outside" value="x">' +
				`<div id="filter" data-bails-on-input="/p?e=filter.input" ${ajax({ input: { sr: true } })}>` +
				'<input type="hidden" name="bails-state" value="old"><input type="hidden" name="bails-token" value="old">' +
				'<input id="name" name="name" value="Ana"><input value="unnamed"><input type="hidden" name="kind" value="a">' +
				'<input type="password" name="secret" value="s3"><textarea name="note">Hi</textarea>' +
				'<input type="checkbox" name="tag" value="1" checked><input type="checkbox" name="tag" value="2">' +
				'<input type="checkbox" name="tag" value="3" checked>' +
				'<input type="radio" name="size" value="S"><input type="radio" name="size" value="M" checked>' +
				'<select name="city"><option>Rome</option><option selected>Oslo</option></select>' +
				'<select name="many" multiple><option selected>1</option><option selected disabled>2</option>' +
				'<optgroup disabled><option selected>3</option></optgroup><option selected>4</option></select>' +
				'<input name="off" value="x" disabled><fieldset disabled><input name="off" value="x"></fieldset>' +
				'<datalist><input name="off" value="x"></datalist><input type="file" name="photo">' +
				'<input type="submit" name="off" value="x"><input type="image" name="off"><button name="off" value="x">Go</button></div>'
		);

		type('#name', 'Ann');

		const sent = server.fields(0);
		expect(sent).toEqual([
			['name', 'Ann'],
			['kind', 'a'],
			['secret', 's3'],
			['note', 'Hi'],
			['tag', '1'],
			['tag', '3'],
			['size', 'M'],
			['city', 'Oslo'],
			['many', '1'],
			['many', '4']
		]);
		await server.answer();

		// A form around the same controls sends the same; jsdom's sends the disabled options too, which a browser's does not.
		document.querySelectorAll('option[disabled], optgroup[disabled]').forEach((disabled) => disabled.remove());
		const form = document.createElement('form');
		const filter = document.getElementById('filter')!;
		filter.replaceWith(form);
		form.append(filter);
		const own = [...new FormData(form)].filter(([name, value]) => typeof value === 'string' && !name.startsWith('bails-'));
		expect(own).toEqual(sent);
	});

	test('with sr, a click sends them too, with its parameters after them, and a control alone sends itself', async () => {
		page(
			`<div id="row" data-bails-on-click="/p?e=row.click" ${ajax({ click: { sr: true, ep: [['row', '7']] } })}>` +
				'<input name="qty" value="2"><b id="go">Go</b></div>' +
				`<input id="alone" name="alone" value="1" data-bails-on-click="/p?e=alone.click" ${ajax({ click: { sr: true } })}>`
		);

		document.getElementById('go')!.click();
		expect(server.fields(0)).toEqual([
			['qty', '2'],
			['row', '7']
		]);
		await server.answer();

		document.getElementById('alone')!.click();
		expect(server.fields(1)).toEqual([['alone', '1']]);
		await server.answer();
	});

	test('with f and sr, the fields of the form around the element, and those inside it without a form', async () => {
		const bar = `<div data-bails-on-input="/p?e=bar.input" ${ajax({ input: { f: true, sr: true } })}><input id="a" name="a" value=""></div>`;
		page(`<form id="around"><input name="b" value="2">${bar}</form>`);
		type('#a', '1');
		expect(server.fields(0)).toEqual([
			['b', '2'],
			['a', '1']
		]);
		await server.answer();

		page(bar);
		type('#a', '1');
		expect(server.fields(1)).toEqual([['a', '1']]);
		await server.answer();
	});

	test('a check box of a group sends every box of its name that is checked, and a radio button its group’s', async () => {
		page(
			'<form id="order"><div id="toppings" data-bails-on-input="/p?e=toppings.input">' +
				'<input type="checkbox" id="cheese" name="toppings" value="Cheese" checked>' +
				'<input type="checkbox" id="olives" name="toppings" value="Olives">' +
				'<input type="checkbox" id="basil" name="toppings" value="Basil" checked>' +
				'<input type="checkbox" id="pepper" name="toppings" value="Pepper" checked disabled></div>' +
				'<input type="checkbox" name="gift" value="on" checked>' +
				'<div id="size" data-bails-on-input="/p?e=size.input">' +
				'<input type="radio" id="s" name="size" value="S"><input type="radio" id="m" name="size" value="M" checked></div></form>'
		);
		const toggle = async (id: string): Promise<void> => {
			const box = document.getElementById(id) as HTMLInputElement;
			box.checked = !box.checked;
			box.dispatchEvent(new Event('input', { bubbles: true }));
			await server.answer();
		};

		await toggle('cheese');
		await toggle('olives');
		await toggle('olives');
		await toggle('basil');
		await toggle('s');

		expect(server.fields(0)).toEqual([['toppings', 'Basil']]);
		expect(server.fields(1)).toEqual([
			['toppings', 'Olives'],
			['toppings', 'Basil']
		]);
		expect(server.fields(2)).toEqual([['toppings', 'Basil']]);
		// None checked sends none, as a submit.
		expect(server.fields(3)).toEqual([]);
		expect(server.fields(4)).toEqual([['size', 'S']]);
	});
});

describe('an indicator', () => {
	test('shows in place of the veil from when a call waits until it is done, and the element is busy', async () => {
		page(
			`<button id="save" data-bails-on-click="/p?e=save.click" ${ajax({ click: { i: 'saving', ch: 'save|queue' } })}>Save</button>` +
				'<span id="saving" hidden>Saving…</span><button id="other" data-bails-on-click="/p?e=other.click">Other</button>'
		);
		const indicator = document.getElementById('saving')!;
		const save = document.getElementById('save')!;

		click('#save');
		click('#save');
		await vi.advanceTimersByTimeAsync(1000);

		expect(indicator.hidden).toBe(false);
		expect(save.getAttribute('aria-busy')).toBe('true');
		expect(document.querySelector('.bails-veil')).toBeNull();
		expect(document.documentElement.classList.contains('bails-busy')).toBe(false);

		await server.answer();
		expect(indicator.hidden).toBe(false);
		await server.answer();
		expect(indicator.hidden).toBe(true);
		expect(save.hasAttribute('aria-busy')).toBe(false);

		click('#other');
		expect(document.documentElement.classList.contains('bails-busy')).toBe(true);
		await server.answer();
	});

	test('hides when its call fails or the client stops', async () => {
		page(`<button id="save" data-bails-on-click="/p?e=save.click" ${ajax({ click: { i: 'saving' } })}>Save</button><span id="saving" hidden></span>`);
		vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const indicator = document.getElementById('saving')!;

		click('#save');
		expect(indicator.hidden).toBe(false);
		server.requests[0].answer(new Response('no', { status: 500 }));
		await settle();
		expect(indicator.hidden).toBe(true);
		document.querySelector<HTMLElement>('.bails-error')?.click();

		click('#save');
		expect(indicator.hidden).toBe(false);
		stop();
		expect(indicator.hidden).toBe(true);
		expect(document.getElementById('save')!.hasAttribute('aria-busy')).toBe(false);
		stop = () => undefined;
	});
});

describe('a veil of its own', () => {
	const markup =
		'<div id="table" data-bails-veil="" data-bails-on-action="/p?e=table.action">' +
		'<button id="tool" data-bails-on-click="/p?e=tool.click">Tool</button>' +
		'<div id="search" data-bails-veil="rows"><button id="find" data-bails-on-click="/p?e=find.click">Find</button></div>' +
		'<div id="rows" data-bails-veil=""></div></div>';
	const veils = (): number => document.querySelectorAll('.bails-local-veil').length;

	test('covers the element in place of the page, after the delay, until its last call is done', async () => {
		page(markup);

		click('#tool');
		click('#find');
		expect(veils()).toBe(0);
		await vi.advanceTimersByTimeAsync(1000);

		expect(veils()).toBe(2);
		expect(document.querySelector('.bails-veil')).toBeNull();
		expect(document.documentElement.classList.contains('bails-busy')).toBe(true);

		await server.answer();
		expect(veils()).toBe(1);
		await server.answer();
		expect(veils()).toBe(0);
	});

	test('covers the element a script names', async () => {
		page(markup);
		const rows = document.getElementById('rows')!;
		rows.getBoundingClientRect = () => new DOMRect(1, 2, 3, 4);

		client.fire(document.getElementById('table')!, 'action', {}, rows);
		await vi.advanceTimersByTimeAsync(1000);

		const veil = document.querySelector<HTMLElement>('.bails-local-veil')!;
		expect([veil.style.top, veil.style.left, veil.style.width, veil.style.height]).toEqual(['2px', '1px', '3px', '4px']);
		await server.answer();
		expect(veils()).toBe(0);
	});
});

describe('keys', () => {
	test('a key goes with the modifiers held, before the id of a child', async () => {
		page(`<p id="keys" data-bails-on-keydown="/p?e=keys.keydown" ${ajax({ keydown: { sel: 'input' } })}><input id="field"></p>`);
		const field = document.querySelector('#field')!;

		field.dispatchEvent(new KeyboardEvent('keydown', { key: 'K', ctrlKey: true, shiftKey: true, bubbles: true }));
		await server.answer();
		field.dispatchEvent(new KeyboardEvent('keydown', { key: '+', bubbles: true }));

		expect(server.fields(0)).toEqual([['bails-key', 'K'], ['bails-modifiers', 'ctrl shift'], ['bails-child', 'field']]);
		expect(server.fields(1)).toEqual([['bails-key', '+'], ['bails-modifiers', ''], ['bails-child', 'field']]);
	});
});
