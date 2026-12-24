import { readFileSync } from 'node:fs';

import { afterEach, describe, expect, test, vi } from 'vitest';

import { buildDebug, DEBUG_OUTPUT, OUTPUT } from '../scripts/build.mjs';
import type { Attributes } from '../src/client.ts';
import {
	BAR_CLASS,
	HIDDEN,
	cut,
	cutTokens,
	figuresOf,
	formatBytes,
	shownAnswer,
	shownFields,
	sizesOf,
	startBar,
	startLog,
	summary,
	type Events
} from '../src/debug.ts';
import { Topic, Topics } from '../src/topics.ts';

/** The events of a client, which the test publishes. */
function events(): { events: Events; topics: Topics } {
	const topics = new Topics();
	return { topics, events: { Topic, subscribe: (topic, subscriber) => topics.subscribe(topic, subscriber) } };
}

/** The attributes of a call of the element `#go` of a form with a password field, with `fields`. */
function attrs(fields: Attributes['ep'], more: Partial<Attributes> = {}): Attributes {
	const form = document.createElement('form');
	form.innerHTML = '<input name="user"><input type="password" name="secret"><a id="go" href="#">Go</a>';
	return {
		u: '/orders/7?e=go.click&s=7f3a9c21.4~r3nd3r',
		e: 'click',
		c: 'go',
		ep: fields,
		element: form.querySelector('#go')!,
		...more
	};
}

/** A console whose calls the test reads. */
function console(): Console & { lines: string[] } {
	const lines: string[] = [];
	const note =
		(kind: string) =>
		(...args: unknown[]): void => {
			lines.push(`${kind} ${args.map((arg) => (typeof arg === 'string' ? arg : JSON.stringify(arg))).join(' ')}`);
		};
	return {
		lines,
		groupCollapsed: note('group'),
		groupEnd: note('end'),
		log: note('log'),
		info: note('info'),
		warn: note('warn')
	} as unknown as Console & { lines: string[] };
}

afterEach(() => {
	document.head.innerHTML = '';
	document.body.innerHTML = '';
	vi.unstubAllGlobals();
});

describe('the tokens', () => {
	test('are cut to their first 4 characters', () => {
		expect(cut('7f3a9c21.4~r3nd3r')).toBe('7f3a…');
		expect(cut('abcd')).toBe('abcd');
		expect(cut('')).toBe('');
	});

	test('of a URL are cut: the state, the tickets, the keys, the marks, the cookie and the link keys', () => {
		expect(cutTokens('/orders/7?tab=lines&s=7f3a9c21.4~r3nd3r&e=add.click~ZSuNa1aZ_YA0')).toBe(
			'/orders/7?tab=lines&s=7f3a…&e=add.click~ZSuN…'
		);
		expect(cutTokens('/_bails/download?t=TICKETTICKET&k=KEYKEYKEY')).toBe('/_bails/download?t=TICK…&k=KEYK…');
		expect(cutTokens('/_bails/push?t=PUSHTOKEN&last=4&mark=MARKMARK&c=COOKIEVALUE')).toBe(
			'/_bails/push?t=PUSH…&last=4&mark=MARK…&c=COOK…'
		);
		expect(cutTokens('/c?e=go.click%7Ekeykeykey#top')).toBe('/c?e=go.click%7Ekeyk…#top');
		expect(cutTokens('the answer is 500: no page at /x?s=7f3a9c21.4 now')).toBe('the answer is 500: no page at /x?s=7f3a… now');
		// Parameters that only end as the tokens' do are left alone.
		expect(cutTokens('/search?tags=cats&ask=dogs&e=go.click')).toBe('/search?tags=cats&ask=dogs&e=go.click');
	});

	test('of the fields are cut, a password is hidden and a file told by its name and size', () => {
		const file = new File(['x'.repeat(2048)], 'photo.png');
		const shown = shownFields(
			attrs([
				{ name: 'bails-state', value: '7f3a9c21.4~r3nd3r' },
				{ name: 'bails-token', value: 'WwoHyaZMNHaHc2YX' },
				{ name: 'user', value: 'ana' },
				{ name: 'secret', value: 'hunter2' },
				{ name: 'photo', value: file }
			])
		);

		expect(shown).toEqual([
			{ name: 'bails-state', value: '7f3a…' },
			{ name: 'bails-token', value: 'WwoH…' },
			{ name: 'user', value: 'ana' },
			{ name: 'secret', value: HIDDEN },
			{ name: 'photo', value: 'photo.png (2.0 KiB)' }
		]);
	});

	test('of the fields inside an element without a form, a password is hidden, and so is one that sends itself', () => {
		const bar = document.createElement('div');
		bar.innerHTML = '<input name="user"><input type="password" name="secret">';
		const fields = [
			{ name: 'user', value: 'ana' },
			{ name: 'secret', value: 'hunter2' }
		];

		expect(shownFields(attrs(fields, { element: bar }))).toEqual([fields[0], { name: 'secret', value: HIDDEN }]);
		expect(shownFields(attrs([fields[1]!], { element: bar.lastElementChild! }))).toEqual([{ name: 'secret', value: HIDDEN }]);
	});

	test('of an answer are cut, and its updates told by their size', () => {
		const answer = {
			v: 1,
			state: '7f3a9c21.5~n3xt',
			url: '/orders/7?s=7f3a9c21.5',
			mark: 'MARKMARKMARK',
			updates: [{ id: 'bails-count', html: '<a href="/orders/7?s=7f3a9c21.5&amp;e=add.click~KEYKEY">1</a>' }],
			append: [{ name: 'go', args: ['/orders/7?s=7f3a9c21.5', 3] }],
			download: { url: '/_bails/download?t=TICKETTICKET', name: 'a.csv' },
			debug: { state: 120, session: 0, version: 5 }
		};

		const shown = shownAnswer(answer);

		expect(shown).toEqual({
			v: 1,
			state: '7f3a…',
			url: '/orders/7?s=7f3a…',
			mark: 'MARK…',
			updates: [{ id: 'bails-count', html: '(61 characters)' }],
			append: [{ name: 'go', args: ['/orders/7?s=7f3a…', 3] }],
			download: { url: '/_bails/download?t=TICK…', name: 'a.csv' },
			debug: { state: 120, session: 0, version: 5 }
		});
		expect(JSON.stringify(shown)).not.toMatch(/9c21|KEYKEY|TICKETTICKET|MARKMARK/);
		expect(answer.state, 'the answer itself is left as it was').toBe('7f3a9c21.5~n3xt');
	});
});

describe('the log', () => {
	test('tells each call as it goes and its answer as it comes, each in a group', () => {
		const { events: listened, topics } = events();
		const logged = console();
		startLog(listened, logged);
		const call = attrs([
			{ name: 'bails-state', value: '7f3a9c21.4~r3nd3r' },
			{ name: 'secret', value: 'hunter2' }
		]);

		topics.publish(Topic.AJAX_CALL_QUEUED, call, '');
		topics.publish(Topic.AJAX_CALL_QUEUED, call, 'save');
		topics.publish(Topic.AJAX_CALL_DROPPED, call, 'active');
		topics.publish(Topic.AJAX_CALL_BEFORE_SEND, call);
		topics.publish(Topic.AJAX_CALL_SUCCESS, call, { v: 1, state: '7f3a9c21.5', updates: [{ id: 'a', html: '<p>1</p>' }], append: [] }, 200);
		topics.publish(Topic.AJAX_CALL_SUCCESS, { ...call, c: '' }, { v: 1, reload: true }, 200);
		topics.publish(Topic.AJAX_CALL_SUCCESS, { ...call, c: '', u: '/orders/7' }, { v: 1, reload: true }, 200);
		topics.publish(Topic.AJAX_CALL_FAILURE, call, new Error('the answer is 500: at /orders/7?s=7f3a9c21.4'), 500);

		expect(logged.lines).toEqual([
			'info Bails: the Ajax calls are logged here (client_log, in development mode only)',
			'log Bails ▸ click #go waits',
			'log Bails ▸ click #go waits in the channel save',
			'log Bails ▸ click #go is dropped: active',
			'group Bails ▸ click #go → /orders/7?e=go.click&s=7f3a…',
			'log fields [{"name":"bails-state","value":"7f3a…"},{"name":"secret","value":"•••"}]',
			'end ',
			'group Bails ◂ 200 click #go: 1 update',
			'log answer {"v":1,"state":"7f3a…","updates":[{"id":"a","html":"(8 characters)"}],"append":[]}',
			'end ',
			'group Bails ◂ 200 click of go: reload',
			'log answer {"v":1,"reload":true}',
			'end ',
			'group Bails ◂ 200 click of the page: reload',
			'log answer {"v":1,"reload":true}',
			'end ',
			'warn Bails ◂ 500 click #go failed: Error: the answer is 500: at /orders/7?s=7f3a…'
		]);
		expect(logged.lines.join('\n')).not.toMatch(/9c21|hunter2/);
	});

	test('says what each answer does in a few words', () => {
		expect(summary({ v: 1, redirect: '/x' })).toBe('redirect');
		expect(summary({ v: 1, updates: [{}, {}], append: [{}], download: {} })).toBe('2 updates, 1 call, a download');
		expect(summary({ v: 1 })).toBe('nothing to apply');
		expect(summary('<html>')).toBe('no answer of the protocol');
	});
});

describe('the bar', () => {
	test('shows the page\'s sizes, then those of each answer, and hides', () => {
		const { events: listened, topics } = events();

		const bar = startBar(document, listened, { state: 512, session: 0, version: 0 });

		const element = document.querySelector(`.${BAR_CLASS}`)!;
		expect(element).toBe(bar.element);
		expect(element.textContent).toBe('Bailsstate 512 B · session 0 B · version 0×');
		topics.publish(Topic.AJAX_CALL_SUCCESS, attrs([]), { v: 1, debug: { state: 1536, session: 3 * 1024 * 1024, version: 1 } }, 200);
		expect(document.querySelector(`.${BAR_CLASS} span`)!.textContent).toBe('state 1.5 KiB · session 3.0 MiB · version 1');
		// An answer without sizes, or with what is not sizes, leaves them.
		topics.publish(Topic.AJAX_CALL_SUCCESS, attrs([]), { v: 1, debug: { state: -1, session: 'x', version: 2 } }, 200);
		topics.publish(Topic.AJAX_CALL_SUCCESS, attrs([]), { v: 1 }, 200);
		expect(document.querySelector(`.${BAR_CLASS} span`)!.textContent).toBe('state 1.5 KiB · session 3.0 MiB · version 1');
		expect(element.querySelectorAll('[style]')).toHaveLength(0);

		element.querySelector('button')!.click();

		expect(document.querySelector(`.${BAR_CLASS}`)).toBeNull();
	});

	test('shows the application\'s figures after the sizes, as text (#1149)', () => {
		const { events: listened, topics } = events();
		const sizes = { state: 1, session: 0, version: 0 };
		startBar(document, listened, sizes, [{ name: 'queries', value: '<img src=x>' }]);
		const shown = document.querySelector(`.${BAR_CLASS} span`)!;
		expect(shown.textContent).toBe('state 1 B · session 0 B · version 0 · queries <img src=x>');
		expect(shown.children).toHaveLength(0);
		topics.publish(Topic.AJAX_CALL_SUCCESS, attrs([]), { v: 1, debug: sizes, figures: [{ name: 'queries', value: '2' }] }, 200);
		expect(shown.textContent).toBe('state 1 B · session 0 B · version 0 · queries 2');
		topics.publish(Topic.AJAX_CALL_SUCCESS, attrs([]), { v: 1, debug: sizes }, 200);
		expect(shown.textContent).toBe('state 1 B · session 0 B · version 0');

		expect(figuresOf('[{"name":"a","value":"1"},{"name":"b","value":2},null]')).toEqual([{ name: 'a', value: '1' }]);
		for (const wrong of [null, '', '{', '{}', 3]) {
			expect(figuresOf(wrong), String(wrong)).toEqual([]);
		}
	});

	test('reads the sizes of the meta and of the answers, whole numbers only', () => {
		expect(sizesOf({ state: '120', session: '0', version: '3' })).toEqual({ state: 120, session: 0, version: 3 });
		expect(sizesOf({ state: 1, session: 2, version: 3 })).toEqual({ state: 1, session: 2, version: 3 });
		for (const wrong of [null, 'x', { state: '1' }, { state: '1.5', session: '0', version: '0' }, { state: '-1', session: '0', version: '0' }]) {
			expect(sizesOf(wrong), JSON.stringify(wrong)).toBeNull();
		}
		expect(formatBytes(1023)).toBe('1023 B');
		expect(formatBytes(1024)).toBe('1.0 KiB');
	});
});

describe('the built development aids', () => {
	test('are the build of the sources', async () => {
		expect(readFileSync(DEBUG_OUTPUT, 'utf8'), 'run `npm run build` in client/ and commit crates/bails/assets/debug.js').toBe(
			await buildDebug()
		);
	});

	test('start after the client what the page asks for, once, and log and show an event', async () => {
		document.head.innerHTML =
			'<meta name="bails-state" content="7f3a9c21.0~r3nd3r"><meta name="bails-token" content="WwoHyaZMNHaHc2YX">' +
			'<meta name="bails-debug" content="log bar" data-state="64" data-session="0" data-version="0">';
		document.body.innerHTML =
			'<span id="bails-count">4</span><a id="go" href="/c?e=go.click" data-bails-on-click="/c?e=go.click">+1</a>';
		const fetch = vi.fn(
			async () =>
				new Response(
					JSON.stringify({
						v: 1,
						state: '7f3a9c21.1~n3xt',
						updates: [{ id: 'bails-count', html: '<span id="bails-count">5</span>' }],
						debug: { state: 80, session: 12, version: 1 }
					}),
					{ headers: { 'Content-Type': 'application/json' } }
				)
		);
		vi.stubGlobal('fetch', fetch);
		const lines: unknown[][] = [];
		for (const method of ['groupCollapsed', 'log', 'info', 'warn'] as const) {
			vi.spyOn(globalThis.console, method).mockImplementation((...args: unknown[]) => {
				lines.push(args);
			});
		}
		vi.spyOn(globalThis.console, 'groupEnd').mockImplementation(() => {});

		new Function(readFileSync(OUTPUT, 'utf8'))();
		new Function(readFileSync(DEBUG_OUTPUT, 'utf8'))();
		new Function(readFileSync(DEBUG_OUTPUT, 'utf8'))();

		expect(document.querySelectorAll(`.${BAR_CLASS}`), 'once, however often the script loads').toHaveLength(1);
		expect(document.querySelector(`.${BAR_CLASS} span`)!.textContent).toBe('state 64 B · session 0 B · version 0');
		document.getElementById('go')!.click();
		await vi.waitFor(() => expect(document.getElementById('bails-count')!.textContent).toBe('5'));

		expect(document.querySelector(`.${BAR_CLASS} span`)!.textContent).toBe('state 80 B · session 12 B · version 1');
		const text = JSON.stringify(lines);
		expect(text).toContain('Bails ▸ click #go → /c?e=go.click');
		expect(text).toContain('"state":"7f3a…"');
		expect(text).toContain('Bails ◂ 200 click #go: 1 update');
		expect(text).not.toMatch(/9c21|HaZMN/);
		expect(lines.filter((line) => String(line[0]).startsWith('Bails ▸')), 'each call logged once').toHaveLength(1);
	});

	test('do nothing on a page that asks for none', () => {
		document.head.innerHTML = '<meta name="bails-state" content="1"><meta name="bails-token" content="t">';
		const info = vi.spyOn(globalThis.console, 'info').mockImplementation(() => {});

		new Function(readFileSync(DEBUG_OUTPUT, 'utf8'))();

		expect(info).not.toHaveBeenCalled();
		expect(document.querySelector(`.${BAR_CLASS}`)).toBeNull();
	});
});
