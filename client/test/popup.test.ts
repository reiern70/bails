import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { Client } from '../src/client.ts';

let stop: () => void;
let client: Client;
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
	client = new Client({ window, fetch: vi.fn(), assign: vi.fn(), reload: vi.fn() });
	stop = client.listen();
});

afterEach(() => {
	stop();
	vi.useRealTimers();
	vi.restoreAllMocks();
	Reflect.deleteProperty(window, 'closed');
	window.opener = null;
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

/** Makes the window one a script opened, or not; `window.close` then closes it, as the browser does. */
function closable(opened: boolean): ReturnType<typeof vi.fn> {
	let closed = false;
	window.opener = opened ? {} : null;
	Object.defineProperty(window, 'closed', { configurable: true, get: () => closed });
	const close = vi.fn(() => {
		closed = true;
	});
	vi.spyOn(window, 'close').mockImplementation(close);
	return close;
}

const CLOSE = '<a href="/orders" data-bails-popup-close=""><b>Close</b></a>';

test('a link closes the popup it is in (#1395)', () => {
	const close = closable(true);
	expect(follows(CLOSE)).toBe(false);
	expect(close).toHaveBeenCalledOnce();
});

test.each([
	['in a window of the user', CLOSE, false, {}],
	['without the attribute', '<a href="/orders"><b>Orders</b></a>', true, {}],
	['with a click that opens a tab', CLOSE, true, { ctrlKey: true }]
])('the browser follows a link %s, and nothing closes (#1395)', (_, html, opened, more) => {
	const close = closable(opened);
	expect(follows(html, more)).toBe(true);
	expect(close).not.toHaveBeenCalled();
});

test('the browser follows the link when the window stays open (#1395)', () => {
	closable(true);
	vi.spyOn(window, 'close').mockImplementation(() => {});
	expect(follows(CLOSE)).toBe(true);
});

test('the page hears once that its popup closed (#1395)', () => {
	vi.useFakeTimers();
	const popup = { focus, closed: false };
	open.mockReturnValue(popup);
	const heard = vi.fn();
	client.api().Event.subscribe('/orders/closed', heard as never);
	const link = LINK('data-bails-popup-closed="/orders/closed"');
	follows(link);
	follows(link);
	vi.advanceTimersByTime(1000);
	expect(heard).not.toHaveBeenCalled();
	popup.closed = true;
	vi.advanceTimersByTime(1000);
	expect(heard).toHaveBeenCalledExactlyOnceWith({ type: '/orders/closed' }, 'help');
	expect(vi.getTimerCount()).toBe(0);
});

test.each([[''], ['data-bails-popup-closed="*"']])('no topic, or one the server never writes, starts no watch: %s (#1395)', (more) => {
	vi.useFakeTimers();
	open.mockReturnValue({ focus, closed: true });
	const heard = vi.fn();
	client.api().Event.subscribe('*', heard as never);
	const before = vi.getTimerCount();
	follows(LINK(more));
	expect(vi.getTimerCount()).toBe(before);
	expect(heard).not.toHaveBeenCalled();
});
