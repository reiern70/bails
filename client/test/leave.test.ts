/** The events sent as the page is left (#1219): at once, in a request that outlives the page. */
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { Client } from '../src/client.ts';
import { LEAVING_LIMIT } from '../src/protocol.ts';
import { Topic } from '../src/topics.ts';

interface Sent {
	url: string;
	init: RequestInit;
	answer(): Promise<void>;
}

let sent: Sent[];
let client: Client;
let stop: () => void;

function editor(): HTMLElement {
	return document.getElementById('editor')!;
}

beforeEach(() => {
	sent = [];
	document.head.innerHTML = '<meta name="bails-state" content="7f3a.3~r"><meta name="bails-token" content="tok">';
	document.body.innerHTML = '<div id="editor" data-bails-on-change-text="/notes?e=editor.change-text"><p id="in"></p></div><p id="out"></p>';
	client = new Client({
		window,
		fetch: (url, init) =>
			new Promise<Response>((resolve) => {
				sent.push({
					url,
					init,
					answer: async () => {
						resolve(new Response('{"v":1}', { status: 200, headers: { 'Content-Type': 'application/json' } }));
						await new Promise((done) => setTimeout(done));
					}
				});
			}),
		assign: vi.fn(),
		reload: vi.fn()
	});
	stop = client.listen();
});

afterEach(() => {
	stop();
	document.head.innerHTML = '';
	document.body.innerHTML = '';
});

describe('Bails.leave (#1219)', () => {
	test('goes at once, beside the call on its way, in a request that outlives the page, and tells no topic', () => {
		const bails = client.api();
		bails.fire(editor(), 'change-text', { text: 'a' });
		const init = vi.fn();
		bails.Event.subscribe(Topic.AJAX_CALL_INIT, init);

		expect(bails.leave(document.getElementById('in')!, 'change-text', { text: 'a b' })).toBe(true);

		expect(sent).toHaveLength(2);
		expect(sent[0].init.keepalive).toBeUndefined();
		expect(sent[1].url).toBe('/notes?e=editor.change-text');
		expect(sent[1].init.keepalive).toBe(true);
		expect(String(sent[1].init.body)).toMatch(
			/^bails-state=7f3a\.3%7Er&bails-token=tok&text=a\+b&bails-leaving=1&bails-leaving-id=[\w-]{22}$/
		);
		expect(init).not.toHaveBeenCalled();
	});

	test('past what the browser lets outlive a page, the request is a plain one, until the others end', async () => {
		const bails = client.api();
		const text = 'x'.repeat(LEAVING_LIMIT - 1000);

		bails.leave(editor(), 'change-text', { text });
		bails.leave(editor(), 'change-text', { text });
		await sent[0].answer();
		bails.leave(editor(), 'change-text', { text });

		expect(sent.map((each) => each.init.keepalive)).toEqual([true, false, true]);
	});

	test('names in a cookie the events no answer came for yet, beside those of other tabs (#1704)', async () => {
		const bails = client.api();
		const idOf = (at: number): string | null => new URLSearchParams(String(sent[at].init.body)).get('bails-leaving-id');
		document.cookie = 'bails-leaving=other; Path=/';

		bails.leave(editor(), 'change-text', { text: 'a' });
		bails.leave(editor(), 'change-text', { text: 'b' });
		expect(idOf(0)).not.toBe(idOf(1));
		expect(document.cookie).toBe(`bails-leaving=other.${idOf(0)}.${idOf(1)}`);

		await sent[0].answer();
		expect(document.cookie).toBe(`bails-leaving=other.${idOf(1)}`);
		document.cookie = `bails-leaving=${idOf(1)}; Path=/`;
		await sent[1].answer();
		expect(document.cookie).toBe('');
	});

	test('sends nothing without the attribute, nor once the client stopped', () => {
		const bails = client.api();
		expect(bails.leave(document.getElementById('out')!, 'change-text')).toBe(false);
		expect(() => bails.leave(editor(), 'change text')).toThrow(TypeError);
		stop();
		expect(bails.leave(editor(), 'change-text')).toBe(false);
		expect(sent).toEqual([]);
	});
});
