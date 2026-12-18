import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client, type Environment } from '../src/client.ts';
import {
	TAB_CHECK_WAIT,
	TAB_KEY,
	TAB_PAGES,
	TABS_CHANNEL,
	TABS_KEY,
	TabGuard,
	isMessage,
	openLine,
	tabEnvironment,
	type TabEnvironment,
	type TabLine,
	type TabMessage,
	type Verdict
} from '../src/tabs.ts';
import { Topic } from '../src/topics.ts';

/** The milliseconds a message takes from one tab to another. */
const DELAY = 5;

/** A tab's storage, in memory. */
class MemoryStorage implements Storage {
	#items = new Map<string, string>();

	get length(): number {
		return this.#items.size;
	}

	clear(): void {
		this.#items.clear();
	}

	getItem(key: string): string | null {
		return this.#items.get(key) ?? null;
	}

	key(index: number): string | null {
		return [...this.#items.keys()][index] ?? null;
	}

	removeItem(key: string): void {
		this.#items.delete(key);
	}

	setItem(key: string, value: string): void {
		this.#items.set(key, String(value));
	}

	/** A copy, as a duplicated tab's, or a window opened without `noopener`. */
	copy(): MemoryStorage {
		const copy = new MemoryStorage();
		for (const [key, value] of this.#items) {
			copy.setItem(key, value);
		}
		return copy;
	}

	record(): { id: string; pages: string[]; doc?: string } {
		return JSON.parse(this.getItem(TAB_KEY)!);
	}
}

/** The browser's channel between the documents of its tabs: each message reaches the others after {@link DELAY}. */
class Bus {
	readonly lines = new Set<{ receive: (data: unknown) => void }>();
	readonly sent: TabMessage[] = [];
	delay = DELAY;

	open(receive: (data: unknown) => void): TabLine {
		const own = { receive };
		this.lines.add(own);
		return {
			post: (message) => {
				this.sent.push(message);
				// Cloned, as a channel's messages are.
				const copy = structuredClone(message);
				for (const other of this.lines) {
					if (other !== own) {
						setTimeout(() => {
							if (this.lines.has(other)) {
								other.receive(copy);
							}
						}, this.delay);
					}
				}
			},
			close: () => this.lines.delete(own)
		};
	}
}

let bus: Bus;
let ids = 0;
let clock = 1000;

/** A document's environment, in the tab of `storage`, made after the ones before. */
function tab(storage = new MemoryStorage()): TabEnvironment & { storage: MemoryStorage } {
	return {
		storage,
		open: (receive) => bus.open(receive),
		born: clock++,
		random: () => `id${++ids}`
	};
}

/** A guard of `page`, and what it said. */
function guard(
	environment: TabEnvironment,
	page: string,
	fresh: boolean
): { guard: TabGuard; said: Verdict[] } {
	const said: Verdict[] = [];
	const made = new TabGuard(environment, page, fresh, (verdict) => said.push(verdict));
	made.start();
	return { guard: made, said };
}

beforeEach(() => {
	vi.useFakeTimers();
	bus = new Bus();
});

afterEach(() => {
	vi.clearAllTimers();
	vi.useRealTimers();
	vi.restoreAllMocks();
});

describe('the guard', () => {
	test('a fresh visit is the tab\'s own at once, and the tab remembers its page', () => {
		const first = tab();

		const { said } = guard(first, 'P1', true);

		expect(said).toEqual(['own']);
		expect(first.storage.record().pages).toEqual(['P1']);
		expect(bus.sent).toMatchObject([{ v: 1, t: 'hello', page: 'P1', tab: first.storage.record().id }]);
	});

	test('a reload is the tab\'s own once no other tab answered in time', async () => {
		const storage = new MemoryStorage();
		guard(tab(storage), 'P1', true).guard.pause();

		const { said } = guard(tab(storage), 'P1', false);

		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT - 1);
		expect(said).toEqual([]);
		await vi.advanceTimersByTimeAsync(1);
		expect(said).toEqual(['own']);
		expect(storage.record().pages).toEqual(['P1']);
	});

	test('a duplicated tab is the newer of two that hold one id: it takes another, and its page is a duplicate', async () => {
		const original = tab();
		const first = guard(original, 'P1', true);
		const copy = tab(original.storage.copy());

		const second = guard(copy, 'P1', false);
		await vi.advanceTimersByTimeAsync(DELAY * 2);

		expect(second.said).toEqual(['duplicate']);
		expect(copy.storage.record().id).not.toBe(original.storage.record().id);
		expect(copy.storage.record().pages).toEqual([]);
		// The original keeps its id and its page.
		expect(first.said).toEqual(['own']);
		expect(original.storage.record().pages).toEqual(['P1']);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);
		expect(second.said).toEqual(['duplicate']);
	});

	test('a ?s= URL opened in a new tab shows a page another live tab has: a duplicate, which keeps its own id', async () => {
		const owner = tab();
		guard(owner, 'P1', true);
		const other = tab();

		const { said } = guard(other, 'P1', false);
		const id = other.storage.record().id;
		await vi.advanceTimersByTimeAsync(DELAY * 2);

		expect(said).toEqual(['duplicate']);
		expect(other.storage.record()).toMatchObject({ id, pages: [] });
	});

	test('a page that no live tab has is the tab\'s own: one the server made after its event, or whose tab closed', async () => {
		const owner = tab();
		const closed = guard(owner, 'P1', true);
		guard(owner, 'P2', false);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);
		expect(owner.storage.record().pages).toEqual(['P1', 'P2']);
		closed.guard.stop();

		const other = tab();
		const { said } = guard(other, 'P3', false);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(said).toEqual(['own']);
		expect(other.storage.record().pages).toEqual(['P3']);
	});

	test.each([
		['the older', true],
		['the newer', false]
	])('a reload that meets a duplicate as both wait, %s first: the older stays, the newer goes', async (_, olderFirst) => {
		const original = tab();
		guard(original, 'P1', true).guard.stop();
		const copied = original.storage.copy();
		const reloaded = tab(original.storage);
		const copied2 = tab(copied);
		// The one that starts first opens its line before the other speaks: only it hears the other's hello.
		const [first, second] = olderFirst ? [reloaded, copied2] : [copied2, reloaded];
		const one = guard(first, 'P1', false);
		const two = guard(second, 'P1', false);
		const [reload, copy] = olderFirst ? [one, two] : [two, one];

		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(reload.said).toEqual(['own']);
		expect(copy.said).toEqual(['duplicate']);
		expect(copied.record().id).not.toBe(original.storage.record().id);
	});

	test.each([
		['the older', true],
		['the newer', false]
	])('two new tabs that open one ?s= URL at once, %s first: the older keeps the page', async (_, olderFirst) => {
		const older = tab();
		const newer = tab();
		const [first, second] = olderFirst ? [older, newer] : [newer, older];
		const one = guard(first, 'P1', false);
		const two = guard(second, 'P1', false);
		const [kept, gone] = olderFirst ? [one, two] : [two, one];

		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(kept.said).toEqual(['own']);
		expect(gone.said).toEqual(['duplicate']);
		expect(older.storage.record().pages).toEqual(['P1']);
		expect(newer.storage.record().pages).toEqual([]);
	});

	test('a tab that holds another\'s id while it shows a page of its own keeps the page, and takes an id of its own', async () => {
		const original = tab();
		guard(original, 'P1', true);
		const copy = tab(original.storage.copy());

		const { said } = guard(copy, 'P2', false);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(said).toEqual(['own']);
		expect(copy.storage.record().id).not.toBe(original.storage.record().id);
		expect(copy.storage.record().pages).toEqual(['P2']);
	});

	test('a document followed by another of its tab, which the browser shows before it took the first away, answers it not', async () => {
		const storage = new MemoryStorage();
		const before = guard(tab(storage), 'P1', true);

		// A reload or a link followed: the new document starts in the same tab, the first still live.
		const after = guard(tab(storage), 'P1', false);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(after.said).toEqual(['own']);
		expect(before.said).toEqual(['own']);
		expect(bus.sent.filter((message) => message.t === 'here')).toEqual([]);
	});

	test('a fresh visit in a duplicated tab stays: the tab takes an id of its own, with that page alone', async () => {
		const original = tab();
		guard(original, 'P1', true);
		const copy = tab(original.storage.copy());

		const { said } = guard(copy, 'P2', true);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(said).toEqual(['own']);
		expect(copy.storage.record().id).not.toBe(original.storage.record().id);
		expect(copy.storage.record().pages).toEqual(['P2']);
		expect(original.storage.record().pages).toEqual(['P1']);
	});

	test('a page shown again from the browser\'s cache asks again, and goes when another tab took it meanwhile', async () => {
		const first = tab();
		const shown = guard(first, 'P1', true);
		shown.guard.pause();
		// Closed while in the cache: the page another tab opens is not answered.
		const other = tab();
		const taken = guard(other, 'P1', false);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);
		expect(taken.said).toEqual(['own']);

		shown.guard.resume();
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(shown.said).toEqual(['own', 'duplicate']);
		expect(first.storage.record().pages).toEqual([]);
	});

	test('a page shown again from the cache that no other tab took is the tab\'s own again', async () => {
		const shown = guard(tab(), 'P1', false);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);
		shown.guard.pause();

		shown.guard.resume();
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(shown.said).toEqual(['own', 'own']);
	});

	test('a late answer still makes the page a duplicate', async () => {
		guard(tab(), 'P1', true);
		bus.delay = TAB_CHECK_WAIT * 2;

		const { said } = guard(tab(), 'P1', false);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);
		expect(said).toEqual(['own']);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT * 4);

		expect(said).toEqual(['own', 'duplicate']);
	});

	test('the tabs tell each other random ids and the pages\' public ids, nothing else', async () => {
		const original = tab();
		guard(original, 'P1', true);
		guard(tab(original.storage.copy()), 'P1', false);
		guard(tab(), 'P1', false);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(bus.sent.length).toBeGreaterThanOrEqual(5);
		for (const message of bus.sent) {
			expect(Object.keys(message).sort()).toEqual(
				message.t === 'hello' ? ['born', 'doc', 'page', 't', 'tab', 'v'] : ['born', 'doc', 'page', 't', 'tab', 'to', 'v']
			);
			expect(isMessage(message)).toBe(true);
		}
	});

	test('what is not a message of the tabs is not heard', async () => {
		const owner = tab();
		const { said } = guard(owner, 'P1', false);
		let receive: (data: unknown) => void = () => {};
		for (const line of bus.lines) {
			receive = line.receive;
		}

		for (const data of [
			null,
			'here',
			{ v: 2, t: 'here', tab: 'x', doc: 'y', born: 0, to: 'id2' },
			{ v: 1, t: 'here', tab: 'x', doc: 'y', born: 0, to: 'id2', page: 'a b' },
			{ v: 1, t: 'here', tab: 'x"<', doc: 'y', born: 0, to: 'id2' },
			{ v: 1, t: 'here', tab: 'x', doc: 'y', born: Number.NaN, to: 'id2' },
			{ v: 1, t: 'bye', tab: 'x', doc: 'y', born: 0, to: 'id2' }
		]) {
			receive(data);
		}
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(said).toEqual(['own']);
		expect(owner.storage.record().pages).toEqual(['P1']);
	});

	test('a tab remembers its last pages, and a record it cannot read is made anew', async () => {
		const storage = new MemoryStorage();
		for (let page = 0; page < TAB_PAGES + 3; page++) {
			guard(tab(storage), `P${page}`, true).guard.stop();
		}
		const pages = storage.record().pages;
		expect(pages).toHaveLength(TAB_PAGES);
		expect(pages[0]).toBe('P3');
		expect(pages.at(-1)).toBe(`P${TAB_PAGES + 2}`);

		storage.setItem(TAB_KEY, '{not json');
		guard(tab(storage), 'Q', true);
		expect(storage.record().pages).toEqual(['Q']);
	});
});

describe('the line', () => {
	test('a BroadcastChannel named after the origin', async () => {
		vi.useRealTimers();
		const heard: unknown[] = [];
		const named: string[] = [];
		class Channel {
			static all: Channel[] = [];
			onmessage: ((event: MessageEvent) => void) | null = null;
			closed = false;
			readonly name: string;
			constructor(name: string) {
				this.name = name;
				named.push(name);
				Channel.all.push(this);
			}
			postMessage(data: unknown): void {
				for (const other of Channel.all) {
					if (other !== this && !other.closed && other.name === this.name) {
						other.onmessage?.({ data } as MessageEvent);
					}
				}
			}
			close(): void {
				this.closed = true;
			}
		}
		const fake = { BroadcastChannel: Channel, location: { origin: 'https://app.example' } } as unknown as Window &
			typeof globalThis;
		const one = openLine(fake, (data) => heard.push(data))!;
		const two = openLine(fake, () => {})!;
		const message: TabMessage = { v: 1, t: 'hello', tab: 'a', doc: 'b', born: 1, page: 'c' };

		two.post(message);
		one.close();
		two.post(message);

		expect(named).toEqual([`${TABS_CHANNEL} https://app.example`, `${TABS_CHANNEL} https://app.example`]);
		expect(heard).toEqual([message]);
	});

	test('without a BroadcastChannel, the storage events of a key of the local storage', () => {
		const local = new MemoryStorage();
		const set = vi.spyOn(local, 'setItem');
		const target = new EventTarget();
		const fake = {
			localStorage: local,
			crypto: window.crypto,
			addEventListener: target.addEventListener.bind(target),
			removeEventListener: target.removeEventListener.bind(target)
		} as unknown as Window & typeof globalThis;
		const heard: unknown[] = [];
		const line = openLine(fake, (data) => heard.push(data))!;
		const message: TabMessage = { v: 1, t: 'hello', tab: 'a', doc: 'b', born: 1, page: 'c' };

		line.post(message);
		expect(set).toHaveBeenCalledWith(TABS_KEY, expect.stringContaining('"page":"c"'));
		expect(local.getItem(TABS_KEY)).toBeNull();

		const event = (key: string, newValue: string | null, storageArea: Storage): Event =>
			Object.assign(new Event('storage'), { key, newValue, storageArea });
		target.dispatchEvent(event(TABS_KEY, JSON.stringify(message), local));
		target.dispatchEvent(event(TABS_KEY, null, local));
		target.dispatchEvent(event('other', JSON.stringify(message), local));
		target.dispatchEvent(event(TABS_KEY, JSON.stringify(message), new MemoryStorage()));
		target.dispatchEvent(event(TABS_KEY, '{nope', local));
		line.close();
		target.dispatchEvent(event(TABS_KEY, JSON.stringify(message), local));

		expect(heard).toEqual([message]);
	});

	test('a frame, which shares its tab with the page around it, finds out nothing', () => {
		const frame = { parent: {} } as unknown as Window & typeof globalThis;

		expect(tabEnvironment(frame)).toBeNull();
		expect(tabEnvironment(window)).not.toBeNull();
	});
});

describe('the client', () => {
	let replace: ReturnType<typeof vi.fn>;
	let fetch: ReturnType<typeof vi.fn>;
	let stops: Array<() => void>;

	const COUNTER =
		'<a id="more" href="/counter?e=more.click" data-bails-on-click="/counter?e=more.click">+1</a>' +
		'<form id="form" data-bails-on-submit="/counter?e=form.submit"><button>Save</button></form>';

	function page(url: string, away = '/', calls = ''): void {
		history.replaceState(null, '', url);
		document.head.innerHTML =
			'<meta name="bails-state" content="7f3a.3~r"><meta name="bails-token" content="tok">' +
			`<meta name="bails-page" content="P1"><meta name="bails-away" content="${away}">${calls}`;
		document.body.innerHTML = COUNTER;
	}

	function start(environment: TabEnvironment | null): Client {
		const options: Environment = {
			window,
			fetch: fetch as unknown as Environment['fetch'],
			assign: vi.fn(),
			reload: vi.fn(),
			replace: replace as unknown as Environment['replace'],
			tabs: environment
		};
		const client = new Client(options);
		stops.push(client.listen());
		return client;
	}

	function click(selector: string): boolean {
		return document
			.querySelector(selector)!
			.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
	}

	beforeEach(() => {
		replace = vi.fn();
		fetch = vi.fn(() => new Promise<Response>(() => {}));
		stops = [];
	});

	afterEach(() => {
		for (const stop of stops) {
			stop();
		}
		document.head.innerHTML = '';
		document.body.innerHTML = '';
	});

	test('a page opened with its state token holds its events until it is the tab\'s own, then sends them', async () => {
		page('/counter?s=7f3a.3');
		start(tab());

		expect(click('#more')).toBe(false);
		expect(fetch).not.toHaveBeenCalled();
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(fetch).toHaveBeenCalledTimes(1);
		expect(replace).not.toHaveBeenCalled();
	});

	test('a fresh visit sends its events at once', async () => {
		page('/counter');
		start(tab());

		click('#more');
		await vi.advanceTimersByTimeAsync(0);

		expect(fetch).toHaveBeenCalledTimes(1);
	});

	test('a page whose state is kept per tab sends the tab\'s id with each event (#576)', async () => {
		page('/counter', '/', '<meta name="bails-tab-state" content="1">');
		const environment = tab();
		start(environment);

		click('#more');
		await vi.advanceTimersByTimeAsync(0);

		const id = JSON.parse(environment.storage.getItem(TAB_KEY)!).id;
		const body = new URLSearchParams(fetch.mock.calls[0][1].body as string);
		expect(body.getAll('bails-tab')).toEqual([id]);
	});

	test('a copy of a tab sends the id of its own once it took one (#576)', async () => {
		const owner = tab();
		guard(owner, 'P0', true);
		const ownerId = JSON.parse(owner.storage.getItem(TAB_KEY)!).id;
		page('/counter?s=7f3a.3', '/', '<meta name="bails-tab-state" content="1">');
		const copy = tab(owner.storage.copy());
		start(copy);

		click('#more');
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		const body = new URLSearchParams(fetch.mock.calls[0][1].body as string);
		const id = JSON.parse(copy.storage.getItem(TAB_KEY)!).id;
		expect(id).not.toBe(ownerId);
		expect(body.getAll('bails-tab')).toEqual([id]);
	});

	test('a page whose state is not kept per tab sends no tab', async () => {
		page('/counter');
		start(tab());

		click('#more');
		await vi.advanceTimersByTimeAsync(0);

		const body = new URLSearchParams(fetch.mock.calls[0][1].body as string);
		expect(body.has('bails-tab')).toBe(false);
	});

	test('a duplicate sends nothing, publishes /tab/duplicate, and goes to the URL the server named in its place', async () => {
		const owner = tab();
		guard(owner, 'P1', true);
		page('/counter?s=7f3a.3', '/home?x=1');
		const client = start(tab(owner.storage.copy()));
		const published: unknown[] = [];
		client.topics.subscribe(Topic.TAB_DUPLICATE, (_event, url) => {
			published.push(url);
		});

		click('#more');
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT * 2);

		expect(fetch).not.toHaveBeenCalled();
		expect(published).toEqual([`${location.origin}/home?x=1`]);
		expect(replace).toHaveBeenCalledExactlyOnceWith(`${location.origin}/home?x=1`);
		expect(client.fire(document.getElementById('more')!, 'click')).toBe(false);
	});

	describe('a page whose second tab gets a copy (#318)', () => {
		const FORK = '<meta name="bails-fork" content="1">';

		function answer(body: unknown, status = 200): Response {
			return new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });
		}

		test('a duplicate asks for the copy with the page\'s tokens, sends no event, and goes to it', async () => {
			guard(tab(), 'P1', true);
			page('/counter?s=7f3a.3', '/counter?from=mail', FORK);
			fetch.mockResolvedValue(answer({ redirect: '/counter?from=mail&s=9b.0' }));
			start(tab());

			click('#more');
			await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT * 2);

			expect(fetch).toHaveBeenCalledTimes(1);
			const [url, init] = fetch.mock.calls[0];
			expect(url).toBe(`${location.origin}/counter?from=mail`);
			expect(init.method).toBe('POST');
			expect([...new URLSearchParams(init.body)]).toEqual([
				['bails-state', '7f3a.3~r'],
				['bails-token', 'tok'],
				['bails-fork', '1']
			]);
			expect(replace).toHaveBeenCalledExactlyOnceWith(`${location.origin}/counter?from=mail&s=9b.0`);
		});

		test('a page that is the tab\'s own asks for none', async () => {
			page('/counter?s=7f3a.3', '/counter', FORK);
			start(tab());
			await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT * 2);

			expect(fetch).not.toHaveBeenCalled();
			expect(replace).not.toHaveBeenCalled();
		});

		test.each([
			['a refusal', () => Promise.resolve(answer({}, 403))],
			['a failed request', () => Promise.reject(new TypeError('offline'))],
			['a copy of another origin', () => Promise.resolve(answer({ redirect: '//evil.example/' }))],
			['an answer without one', () => Promise.resolve(answer({ reload: true }))]
		])('%s sends it to the URL the server named', async (_name, answered) => {
			vi.spyOn(console, 'error').mockImplementation(() => {});
			guard(tab(), 'P1', true);
			page('/counter?s=7f3a.3', '/counter', FORK);
			fetch.mockImplementation(answered);
			start(tab());
			await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT * 2);

			expect(replace).toHaveBeenCalledExactlyOnceWith(`${location.origin}/counter`);
		});

		test('a subscriber that returns false keeps the duplicate, which asks for none', async () => {
			guard(tab(), 'P1', true);
			page('/counter?s=7f3a.3', '/counter', FORK);
			start(tab()).topics.subscribe(Topic.TAB_DUPLICATE, () => false);
			await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT * 2);

			expect(fetch).not.toHaveBeenCalled();
			expect(replace).not.toHaveBeenCalled();
		});

		test('a client that stopped goes nowhere', async () => {
			guard(tab(), 'P1', true);
			page('/counter?s=7f3a.3', '/counter', FORK);
			let resolve: (response: Response) => void = () => {};
			fetch.mockReturnValue(new Promise<Response>((done) => (resolve = done)));
			start(tab());
			await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);
			expect(fetch).toHaveBeenCalledTimes(1);

			stops[0]();
			resolve(answer({ redirect: '/counter?s=9b.0' }));
			await vi.advanceTimersByTimeAsync(0);
			expect(replace).not.toHaveBeenCalled();
		});
	});

	test('a subscriber that returns false keeps the duplicate, whose links and forms send nothing', async () => {
		guard(tab(), 'P1', true);
		page('/counter?s=7f3a.3');
		const client = start(tab());
		client.topics.subscribe(Topic.TAB_DUPLICATE, () => false);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(replace).not.toHaveBeenCalled();
		expect(click('#more')).toBe(false);
		const submit = new Event('submit', { bubbles: true, cancelable: true });
		expect(document.getElementById('form')!.dispatchEvent(submit)).toBe(false);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);
		expect(fetch).not.toHaveBeenCalled();
	});

	test('a URL of another origin is never followed', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => {});
		guard(tab(), 'P1', true);
		page('/counter?s=7f3a.3', 'https://elsewhere.example/');
		const client = start(tab());
		const published: unknown[] = [];
		client.topics.subscribe(Topic.TAB_DUPLICATE, (_event, url) => {
			published.push(url);
		});
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(published).toEqual([null]);
		expect(replace).not.toHaveBeenCalled();
		expect(error).toHaveBeenCalled();
	});

	test('the calls kept for the page wait until it is the tab\'s own, and a duplicate makes none', async () => {
		const calls = '<meta name="bails-calls" content="[{&quot;name&quot;:&quot;hi&quot;}]">';
		page('/counter?s=7f3a.3', '/', calls);
		const hi = vi.fn();
		start(tab()).register('hi', hi);
		await vi.advanceTimersByTimeAsync(0);
		expect(hi).not.toHaveBeenCalled();
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);
		expect(hi).toHaveBeenCalledTimes(1);

		for (const stop of stops.splice(0)) {
			stop();
		}
		guard(tab(), 'P1', true);
		const other = vi.fn();
		start(tab()).register('hi', other);
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);
		expect(other).not.toHaveBeenCalled();
	});

	test('a page shown again from the browser\'s cache holds its events again while it asks', async () => {
		page('/counter');
		start(tab());
		window.dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
		window.dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));

		click('#more');
		await vi.advanceTimersByTimeAsync(0);
		expect(fetch).not.toHaveBeenCalled();
		await vi.advanceTimersByTimeAsync(TAB_CHECK_WAIT);

		expect(fetch).toHaveBeenCalledTimes(1);
	});

	test('a page without a public id, whose duplicates stay, finds out nothing', async () => {
		page('/counter?s=7f3a.3');
		document.head.querySelector('meta[name="bails-page"]')!.remove();
		const environment = tab();
		start(environment);

		click('#more');
		await vi.advanceTimersByTimeAsync(0);

		expect(fetch).toHaveBeenCalledTimes(1);
		expect(environment.storage.getItem(TAB_KEY)).toBeNull();
		expect(bus.sent).toEqual([]);
	});
});
