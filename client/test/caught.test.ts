import { afterEach, beforeEach, describe, expect, test } from 'vitest';

import { CaughtClicks } from '../src/caught.ts';

let caught: CaughtClicks;
let stop: () => void;
let clicks: string[];

function press(target: Element, type: 'pointerdown' | 'pointerup', button = 0): void {
	target.dispatchEvent(new PointerEvent(type, { bubbles: true, button }));
}

/** Puts up a veil over the page and returns it. */
function veil(): HTMLElement {
	const element = document.createElement('div');
	element.className = 'bails-veil';
	document.body.append(element);
	return element;
}

async function lowered(): Promise<void> {
	caught.lowered();
	await Promise.resolve();
}

beforeEach(() => {
	document.body.innerHTML = '<button id="go">Go</button><button id="other">Other</button>';
	clicks = [];
	for (const button of document.querySelectorAll('button')) {
		button.addEventListener('click', () => clicks.push(button.id));
	}
	caught = new CaughtClicks(document);
	stop = caught.start();
});

afterEach(() => {
	stop();
	document.body.innerHTML = '';
});

describe('the click a veil caught', () => {
	test('goes to the control pressed once the veil is down', async () => {
		const go = document.getElementById('go')!;
		press(go, 'pointerdown');
		const up = veil();
		press(up, 'pointerup');
		expect(clicks).toEqual([]);

		up.remove();
		await lowered();

		expect(clicks).toEqual(['go']);
		await lowered();
		expect(clicks).toEqual(['go']);
	});

	test('goes nowhere when the control left the page, is disabled or was pressed with another button', async () => {
		const go = document.getElementById('go')!;
		press(go, 'pointerdown');
		press(veil(), 'pointerup');
		go.remove();
		await lowered();

		const other = document.getElementById('other') as HTMLButtonElement;
		press(other, 'pointerdown');
		press(veil(), 'pointerup');
		other.disabled = true;
		await lowered();

		other.disabled = false;
		press(other, 'pointerdown', 2);
		press(veil(), 'pointerup', 2);
		await lowered();

		expect(clicks).toEqual([]);
	});

	test('is forgotten by a press elsewhere, and kept by one on a veil', async () => {
		const go = document.getElementById('go')!;
		press(go, 'pointerdown');
		const up = veil();
		press(up, 'pointerup');
		press(up, 'pointerdown');
		press(up, 'pointerup');
		await lowered();
		expect(clicks).toEqual(['go']);

		press(go, 'pointerdown');
		press(veil(), 'pointerup');
		press(document.body, 'pointerdown');
		await lowered();
		expect(clicks).toEqual(['go']);
	});

	test('goes nowhere once the page stops following the presses', async () => {
		press(document.getElementById('go')!, 'pointerdown');
		press(veil(), 'pointerup');
		stop();
		await lowered();

		expect(clicks).toEqual([]);
	});

	test('is no click when the press and the release are on the control', async () => {
		const go = document.getElementById('go')!;
		press(go, 'pointerdown');
		press(go, 'pointerup');
		await lowered();

		expect(clicks).toEqual([]);
	});
});

describe('a press on a veil', () => {
	/** Presses the mouse on `target`, and says whether the browser may move the focus there. */
	function movesFocus(target: Element): boolean {
		return target.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
	}

	test('leaves the focus where it is, on the spinner too (#1259)', () => {
		const over = veil();
		const spinner = over.appendChild(document.createElement('div'));

		expect(movesFocus(over)).toBe(false);
		expect(movesFocus(spinner)).toBe(false);
		over.className = 'bails-local-veil';
		expect(movesFocus(over)).toBe(false);
	});

	test('elsewhere, or once the page stops following the presses, moves it as ever', () => {
		const over = veil();
		expect(movesFocus(document.getElementById('go')!)).toBe(true);

		stop();
		expect(movesFocus(over)).toBe(true);
	});
});
