import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { Client } from '../src/client.ts';

let stop: () => void;
const focus = vi.fn();
const open = vi.fn();

const LINK = (more = '', popup = 'popup,width=640,height=480,left=-9,scrollbars') =>
	`<a href="/help?a=1" target="help" data-bails-popup="${popup}" ${more}><b>Help</b></a>`;

/** Clicks the link's text; whether the browser follows the link. */
function follows(html: string, more: MouseEventInit = {}): boolean {
	document.body.innerHTML = html;
	let followed = false;
	const last = (event: Event): void => {
		followed = !event.defaultPrevented;
		event.preventDefault();
	};
	window.addEventListener('click', last, { once: true });
	const event = new MouseEvent('click', { bubbles: true, cancelable: true, ...more });
	document.querySelector('b')!.dispatchEvent(event);
	return followed;
}

beforeEach(() => {
	focus.mockClear();
	open.mockReset().mockReturnValue({ focus });
	vi.spyOn(window, 'open').mockImplementation(open);
	stop = new Client({ window, fetch: vi.fn(), assign: vi.fn(), reload: vi.fn() }).listen();
});

afterEach(() => {
	stop();
	vi.restoreAllMocks();
	document.body.innerHTML = '';
});

test('a click opens the page in the named window, and brings it to the front', () => {
	expect(follows(LINK())).toBe(false);
	expect(open).toHaveBeenCalledExactlyOnceWith(
		new URL('/help?a=1', document.baseURI).href,
		'help',
		'popup,width=640,height=480,left=-9,scrollbars'
	);
	expect(focus).toHaveBeenCalledOnce();
});

test('the browser follows the link when it blocked the popup', () => {
	open.mockReturnValue(null);
	expect(follows(LINK())).toBe(true);
	expect(open).toHaveBeenCalledOnce();
});

test.each([
	['another origin', LINK().replace('/help', 'https://example.com/help'), {}],
	['a script', LINK().replace('/help?a=1', 'javascript:alert(1)'), {}],
	['features the server never writes', LINK('', 'popup,noopener=0'), {}],
	['a window of the browser', LINK().replace('"help"', '"_top"'), {}],
	['a click that opens a tab', LINK(), { ctrlKey: true }]
])('the client leaves %s to the browser', (_, html, more) => {
	expect(follows(html, more)).toBe(true);
	expect(open).not.toHaveBeenCalled();
});
