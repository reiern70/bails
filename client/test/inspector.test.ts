import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import { BAR_CLASS, startBar, type Events } from '../src/debug.ts';
import { MARK_CLASS, PANEL_CLASS, PICK_CLASS, elementsOf, formatTime, merged, renderOf, shortType, type Rendered } from '../src/inspector.ts';
import { Topic, Topics } from '../src/topics.ts';

const SIZES = { state: 1, session: 0, version: 0 };

function component(path: string, time = 0, own = time, more: Partial<Rendered> = {}): Rendered {
	return { path, type: 'shop::Part', location: 'shop.html:1:1', visible: true, enabled: true, time, own, ...more };
}

const PAGE = [
	component('', 900, 100, { type: 'shop::ShopView' }),
	component('form', 700, 200),
	component('form:name', 500, 500, { type: 'bails::form::TextField<shop::Name>', location: 'shop.html:4:7' }),
	component('form:save', 0, 0, { visible: false, enabled: false }),
	component('total', 100, 100)
];

function start(render = { components: PAGE, leftOut: 0 }): Topics {
	const topics = new Topics();
	const events: Events = { Topic, subscribe: (topic, subscriber) => topics.subscribe(topic, subscriber) };
	startBar(document, events, SIZES, [], render);
	return topics;
}

function button(text: string): HTMLButtonElement {
	return [...document.querySelectorAll<HTMLButtonElement>(`.${BAR_CLASS} button`)].find((found) => found.textContent === text)!;
}

function rows(): HTMLTableRowElement[] {
	return [...document.querySelectorAll<HTMLTableRowElement>(`.${PANEL_CLASS} tbody tr`)];
}

const paths = (): Array<string | undefined> => rows().map((row) => row.dataset.path);
const marked = (): string[] => [...document.querySelectorAll(`.${MARK_CLASS}`)].map((element) => element.id);

beforeEach(() => {
	Element.prototype.scrollIntoView = vi.fn();
	document.body.innerHTML =
		'<form bails:path="form" id="f"><input bails:path="form:name" id="n" class="own"></form><p bails:path="total" id="t"><b id="b">3</b></p>';
});

afterEach(() => {
	document.body.innerHTML = '';
});

describe('the panel of the components', () => {
	test('opens on their tree, with types, places, times and what is hidden or disabled', () => {
		start();
		expect(rows()).toHaveLength(0);

		button('Components').click();

		expect(button('Components').getAttribute('aria-expanded')).toBe('true');
		expect(paths()).toEqual(['', 'form', 'form:name', 'form:save', 'total']);
		expect([...rows()[2]!.cells].map((cell) => cell.textContent)).toEqual(['    name', 'TextField<Name>', 'shop.html:4:7', '500 µs', '500 µs', '']);
		expect(rows()[2]!.cells[1]!.title).toBe('bails::form::TextField<shop::Name>');
		expect(rows()[3]!.cells[5]!.textContent).toBe('hidden, disabled');

		button('Components').click();

		expect(document.querySelector<HTMLElement>(`.${PANEL_CLASS}`)!.hidden).toBe(true);
	});

	test('puts the slowest first, with and without those inside each', () => {
		start({ components: PAGE, leftOut: 7 });
		button('Components').click();

		button('Slowest').click();
		expect(paths()).toEqual(['', 'form', 'form:name', 'total', 'form:save']);
		button('Slowest alone').click();
		expect(paths()).toEqual(['form:name', 'form', '', 'total', 'form:save']);
		expect(button('Slowest alone').getAttribute('aria-pressed')).toBe('true');
		expect(document.querySelector(`.${PANEL_CLASS} small`)!.textContent).toBe('the last render left out its 7 fastest');
	});

	test('shows what an answer rendered alone among the slowest, and in its place in the tree', () => {
		const topics = start();
		button('Components').click();
		const rendered = { components: [component('form', 50, 20), component('form:mail', 30)], left_out: 0 };

		topics.publish(Topic.AJAX_CALL_SUCCESS, {}, { v: 1, rendered }, 200);

		expect(paths()).toEqual(['', 'form', 'form:mail', 'total']);
		expect(rows().map((row) => row.classList.contains('bails-debug-latest'))).toEqual([false, true, true, false]);
		button('Slowest').click();
		expect(paths()).toEqual(['form', 'form:mail']);

		topics.publish(Topic.LAZY_SUCCESS, { v: 1, rendered: { components: [component('total', 5)], left_out: 0 } });
		expect(paths()).toEqual(['total']);
		topics.publish(Topic.AJAX_CALL_SUCCESS, {}, { v: 1 }, 200);
		expect(paths()).toEqual(['total']);
	});

	test('marks the elements of the row pointed at, and leaves them as they were', () => {
		start();
		button('Components').click();
		const before = document.getElementById('f')!.outerHTML;

		rows()[2]!.dispatchEvent(new MouseEvent('mouseenter'));
		expect(marked()).toEqual(['n']);
		rows()[1]!.dispatchEvent(new MouseEvent('mouseenter'));
		expect(marked()).toEqual(['f']);
		rows()[1]!.dispatchEvent(new MouseEvent('mouseleave'));

		expect(document.getElementById('f')!.outerHTML).toBe(before);
		// The page's root writes no element: those outermost in it stand for it.
		rows()[0]!.dispatchEvent(new MouseEvent('mouseenter'));
		expect(marked()).toEqual(['f', 't']);
		button('×').click();
		expect(marked()).toEqual([]);
	});

	test('finds the row of the element picked, of which the page hears nothing', () => {
		start();
		button('Components').click();
		button('Slowest').click();
		const heard = vi.fn();
		document.getElementById('t')!.addEventListener('click', heard);

		button('Pick').click();
		const shield = document.querySelector(`.${PICK_CLASS}`)!;
		expect(document.querySelector<HTMLElement>(`.${PANEL_CLASS}`)!.hidden, 'the panel leaves the page to the pointer').toBe(true);
		document.elementsFromPoint = () => [shield, document.querySelector(`.${BAR_CLASS} span`)!, document.getElementById('b')!, document.getElementById('t')!];
		shield.dispatchEvent(new MouseEvent('mousemove'));
		expect(marked()).toEqual(['t']);
		shield.dispatchEvent(new MouseEvent('click', { bubbles: true }));

		expect(heard).not.toHaveBeenCalled();
		expect(document.querySelector(`.${PICK_CLASS}`)).toBeNull();
		expect(document.querySelector<HTMLElement>(`.${PANEL_CLASS}`)!.hidden).toBe(false);
		expect(paths()).toHaveLength(5);
		expect(document.activeElement).toBe(rows()[4]!.querySelector('button'));

		button('Pick').click();
		document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
		expect(document.querySelector(`.${PICK_CLASS}`)).toBeNull();
	});

	test('writes what the server gives as text, and reads nothing else', () => {
		start({ components: [component('<img src=x>', 1, 1, { type: '<b>', location: '<i>' })], leftOut: 0 });
		button('Components').click();
		expect(document.querySelector(`.${PANEL_CLASS} :is(img, b, i)`)).toBeNull();

		expect(renderOf(JSON.stringify({ components: [PAGE[1], { path: 'x' }, null, component('y', -1)], left_out: 2 }))).toEqual({
			components: [PAGE[1]],
			leftOut: 2
		});
		for (const wrong of [null, undefined, '', '{', '[]', 3, {}]) {
			expect(renderOf(wrong), String(wrong)).toBeNull();
		}
	});
});

test('an answer goes into the tree at its paths', () => {
	const after = (...rendered: Rendered[]): string[] => merged(PAGE, rendered).map(({ path }) => path);
	expect(after(component('form:name'), component('total'), component('total:sum'))).toEqual(['', 'form', 'form:name', 'form:save', 'total', 'total:sum']);
	expect(after(component('form:new'))).toEqual(['', 'form', 'form:name', 'form:save', 'form:new', 'total']);
	expect(after(component('last'))).toEqual(['', 'form', 'form:name', 'form:save', 'total', 'last']);
});

test('types and times read short', () => {
	expect(shortType('bails::Link<shop::Cart, shop::view::{{closure}}>')).toBe('Link<Cart, {{closure}}>');
	expect(shortType(`shop::View<${'x'.repeat(80)}>`)).toHaveLength(61);
	expect(formatTime(999)).toBe('999 µs');
	expect(formatTime(1250)).toBe('1.25 ms');
	expect(elementsOf(document, 'none')).toEqual([]);
});
