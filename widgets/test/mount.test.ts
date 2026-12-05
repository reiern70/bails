import { getHost } from '@antilia/core/host';
import { Scrollbar } from '@antilia/core/scrollbar';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import type { BailsApi } from '../src/host.ts';
import { Mounter } from '../src/mount.ts';

/** A Bails client that the tests drive: its updates add and take out elements when the test says so. */
function fakeBails() {
	const added = new Set<(element: Element) => void>();
	const removing = new Set<(element: Element) => void>();
	const registered = new Map<string, (...args: never[]) => unknown>();
	const api: BailsApi = {
		fire: () => true,
		register: (name, fn) => void registered.set(name, fn),
		onNodeAdded: (listener) => (added.add(listener), () => void added.delete(listener)),
		onNodeRemoving: (listener) => (removing.add(listener), () => void removing.delete(listener)),
		onMessage: () => () => undefined
	};
	return {
		api,
		registered,
		/** An update puts the element into the page. */
		add(html: string): HTMLElement {
			const template = document.createElement('template');
			template.innerHTML = html;
			const element = template.content.firstElementChild as HTMLElement;
			document.body.append(element);
			added.forEach((listener) => listener(element));
			return element;
		},
		/** An update takes the element out of the page. */
		remove(element: Element) {
			removing.forEach((listener) => listener(element));
			element.remove();
		},
		/** An update replaces the element whole, as the client does when a widget's version changes. */
		replace(element: Element, html: string): HTMLElement {
			this.remove(element);
			return this.add(html);
		}
	};
}

/** A widget that counts its starts and stops, with the options each start got. */
function counting() {
	const started: Array<{ element: HTMLElement; options: unknown }> = [];
	const destroyed: HTMLElement[] = [];
	const start = (element: HTMLElement, options: unknown) => {
		started.push({ element, options });
		return { element, destroy: () => destroyed.push(element) };
	};
	return { start, started, destroyed };
}

let bails: ReturnType<typeof fakeBails>;
let mounter: Mounter;

beforeEach(() => {
	document.body.innerHTML = '';
	bails = fakeBails();
	window.Bails = bails.api;
	mounter = new Mounter(window);
});

afterEach(() => {
	delete window.Bails;
	vi.restoreAllMocks();
});

describe('the mounter', () => {
	test('starts a widget on the elements of the page that name it, with their options, once defined', () => {
		document.body.innerHTML =
			'<button id="a" data-antilia="counting" data-antilia-options=\'{"text":"one"}\'></button>' +
			'<div><span id="b" data-antilia="counting" data-antilia-options="[1,2]"></span></div>' +
			'<i id="c" data-antilia="other" data-antilia-options="{}"></i>';
		const widget = counting();

		mounter.define('counting', widget.start);

		expect(widget.started.map(({ element, options }) => [element.id, options])).toEqual([
			['a', { text: 'one' }],
			['b', [1, 2]]
		]);
		expect(mounter.instance(document.getElementById('a')!)).toMatchObject({ element: document.getElementById('a') });
		expect(mounter.instance(document.getElementById('c')!)).toBeUndefined();
	});

	test('starts a widget an update adds, on the element added or inside it, and the others it holds', () => {
		const widget = counting();
		mounter.define('counting', widget.start);

		const one = bails.add('<button data-antilia="counting" data-antilia-options="1"></button>');
		const box = bails.add(
			'<div><span data-antilia="counting" data-antilia-options="2"></span><span data-antilia="counting"></span></div>'
		);

		expect(widget.started.map(({ options }) => options)).toEqual([1, 2, null]);
		expect(widget.started[0].element).toBe(one);
		expect(widget.started[1].element.parentElement).toBe(box);
	});

	test('destroys a widget an update takes out, on the element or inside it, and not twice', () => {
		const widget = counting();
		mounter.define('counting', widget.start);
		const one = bails.add('<button data-antilia="counting"></button>');
		const box = bails.add('<div><span data-antilia="counting"></span></div>');
		const inside = box.firstElementChild!;

		bails.remove(one);
		bails.remove(box);
		mounter.stop(box);

		expect(widget.destroyed).toEqual([one, inside]);
		expect(mounter.instance(one)).toBeUndefined();
	});

	test('restarts a widget whose element an update replaces whole, with its new options', () => {
		const widget = counting();
		mounter.define('counting', widget.start);
		const old = bails.add('<button id="x" data-antilia="counting" data-antilia-options=\'"old"\'></button>');

		const replaced = bails.replace(old, '<button id="x" data-antilia="counting" data-antilia-options=\'"new"\'></button>');

		expect(widget.destroyed).toEqual([old]);
		expect(widget.started.map(({ options }) => options)).toEqual(['old', 'new']);
		expect(mounter.instance(replaced)).toBeDefined();
	});

	test('starts a widget once, however often its element is added', () => {
		const widget = counting();
		mounter.define('counting', widget.start);
		const one = bails.add('<button data-antilia="counting"></button>');

		mounter.start(one);
		mounter.define('counting', widget.start);

		expect(widget.started).toHaveLength(1);
	});

	test('takes a function or nothing for what destroys a widget', () => {
		const stopped = vi.fn();
		mounter.define('function', () => stopped);
		mounter.define('nothing', () => undefined);
		const one = bails.add('<div><b data-antilia="function"></b><i data-antilia="nothing"></i></div>');

		bails.remove(one);

		expect(stopped).toHaveBeenCalledOnce();
	});

	test('logs options that are not JSON, and a widget that fails to start or to stop, and goes on', () => {
		const errors = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		const widget = counting();
		mounter.define('counting', widget.start);
		mounter.define('failing', () => {
			throw new Error('no');
		});
		mounter.define('stuck', () => () => {
			throw new Error('stuck');
		});

		const box = bails.add(
			'<div><b data-antilia="counting" data-antilia-options="{nope"></b><i data-antilia="failing"></i>' +
				'<u data-antilia="stuck"></u><s data-antilia="counting" data-antilia-options="3"></s></div>'
		);
		bails.remove(box);

		expect(widget.started.map(({ options }) => options)).toEqual([3]);
		expect(errors.mock.calls.map(([message]) => message)).toEqual([
			'antilia: the options of a counting are not JSON',
			'antilia: a failing did not start',
			'antilia: a stuck did not stop'
		]);
	});

	test('is the host of @antilia/core, backed by the client', () => {
		mounter.define('counting', counting().start);
		const removed = vi.fn();
		getHost().onNodeRemoving(removed);
		const one = bails.add('<p></p>');

		bails.remove(one);

		expect(removed).toHaveBeenCalledWith(one);
	});

	test('waits for the page to be parsed', () => {
		const widget = counting();
		vi.spyOn(document, 'readyState', 'get').mockReturnValue('loading');
		mounter.define('counting', widget.start);
		document.body.innerHTML = '<button data-antilia="counting"></button>';
		expect(widget.started).toHaveLength(0);

		document.dispatchEvent(new Event('DOMContentLoaded'));

		expect(widget.started).toHaveLength(1);
	});
});

describe('the functions of the widgets', () => {
	test('are registered with the client as antilia.<widget>.<what>', () => {
		const reload = vi.fn(() => 'reloaded');
		mounter.register('data-table', 'reload', reload);

		expect([...bails.registered.keys()]).toEqual(['antilia.data-table.reload']);
		expect((bails.registered.get('antilia.data-table.reload') as (a: string) => unknown)('x')).toBe('reloaded');
		expect(reload).toHaveBeenCalledWith('x');
	});

	test('about one widget get what its start gave and its element, by the id the call gives first', () => {
		const widget = counting();
		mounter.define('counting', widget.start);
		const one = bails.add('<button id="bails-copy" data-antilia="counting"></button>');
		const flash = vi.fn((instance: { element: HTMLElement }, element: HTMLElement, times: number) =>
			instance.element === element ? times : -1
		);

		mounter.registerFor('counting', 'flash', flash);
		const call = bails.registered.get('antilia.counting.flash') as (...args: unknown[]) => unknown;

		expect(call('bails-copy', 3)).toBe(3);
		expect(flash).toHaveBeenCalledWith(expect.objectContaining({ element: one }), one, 3);
	});

	test('about one widget log a call for an element without it', () => {
		const errors = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		mounter.define('counting', counting().start);
		bails.add('<p id="plain"></p>');
		const flash = vi.fn();
		mounter.registerFor('counting', 'flash', flash);
		const call = bails.registered.get('antilia.counting.flash') as (...args: unknown[]) => unknown;

		call('plain');
		call('missing');

		expect(flash).not.toHaveBeenCalled();
		expect(errors).toHaveBeenCalledTimes(2);
	});
});

describe('a change of look', () => {
	/** The look classes of `look`, as bails_widgets::Look writes them. */
	const look = (name: string) => `antilia-theme antilia-theme-${name}`;

	/** A list with the scroll bars of @antilia/core, in a box of the page, whose updates the test counts. */
	function scrolling(box: Element) {
		const list = document.createElement('div');
		box.append(list);
		return { update: vi.spyOn(Scrollbar.attach(list, { axis: 'y' })!, 'update') };
	}

	/** Lets the mutation observers hear of the changes made so far. */
	const observed = () => new Promise((resolve) => setTimeout(resolve));

	/** The page in the look `name`, once the mounters of the tests before heard of it. */
	async function page(name: string, html = '') {
		document.body.className = look(name);
		document.body.innerHTML = html;
		await observed();
		mounter.define('counting', counting().start);
	}

	afterEach(() => {
		[...Scrollbar.instances].forEach((bars) => bars.destroy());
	});

	test('fits the scroll bars inside an element to the look an update gives it, and those outside not', async () => {
		await page('light', '<main class="page"></main><aside></aside>');
		const inside = scrolling(document.querySelector('main')!);
		const outside = scrolling(document.querySelector('aside')!);

		document.querySelector('main')!.className = `page ${look('dark')}`;
		await observed();

		expect(inside.update).toHaveBeenCalled();
		expect(outside.update).not.toHaveBeenCalled();

		inside.update.mockClear();
		document.body.className = `${look('dark')} wide`;
		await observed();

		expect(inside.update).toHaveBeenCalled();
		expect(outside.update).toHaveBeenCalled();
	});

	test('leaves the scroll bars alone when an element changes other classes than its look', async () => {
		await page('dark');
		const { update } = scrolling(document.body);

		document.body.className = 'wide antilia-theme-dark antilia-theme';
		document.body.classList.add('busy');
		document.body.classList.remove('wide');
		await observed();

		expect(update).not.toHaveBeenCalled();
	});

	test("fits every scroll bar to the browser's look when the browser prefers other colors", async () => {
		const scheme = new EventTarget();
		const queries: string[] = [];
		window.matchMedia = ((query: string) => (queries.push(query), scheme)) as unknown as typeof window.matchMedia;
		try {
			await page('browser');
			const { update } = scrolling(document.body);

			scheme.dispatchEvent(new Event('change'));

			expect(queries).toEqual(['(prefers-color-scheme: dark)']);
			expect(update).toHaveBeenCalled();
		} finally {
			delete (window as { matchMedia?: unknown }).matchMedia;
		}
	});

	test('logs scroll bars that fail to take the new look, and goes on', async () => {
		const errors = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		await page('light');
		const failing = scrolling(document.body);
		failing.update.mockImplementation(() => {
			throw new Error('no');
		});
		const other = scrolling(document.body);

		document.body.className = look('dark');
		await observed();

		expect(other.update).toHaveBeenCalled();
		expect(errors.mock.calls.map(([message]) => message)).toContain('antilia: scroll bars did not take the new look');
	});
});

describe('a page without the client', () => {
	test('starts the widgets it has, and logs that it has no client', () => {
		const errors = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		delete window.Bails;
		document.body.innerHTML = '<button data-antilia="counting"></button>';
		const widget = counting();

		mounter.define('counting', widget.start);
		mounter.register('counting', 'flash', () => undefined);

		expect(widget.started).toHaveLength(1);
		expect(errors.mock.calls.map(([message]) => message)).toEqual([
			'antilia: the page has no Bails client; its widgets start only when it loads',
			'antilia.counting.flash: the page has no Bails client to register it with'
		]);
	});
});
