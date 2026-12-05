import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import type { BailsApi } from '../src/host.ts';
import type { Started } from '../src/mount.ts';

/** The clipboard's module, loaded once the page has its client, as a page loads it. */
async function clipboard() {
	return import('../src/widgets/clipboard.ts');
}

let writeText: ReturnType<typeof vi.fn>;

beforeEach(() => {
	const bails: BailsApi = {
		fire: vi.fn(() => true),
		register: vi.fn(),
		onNodeAdded: () => () => undefined,
		onNodeRemoving: () => () => undefined,
		onMessage: () => () => undefined
	};
	window.Bails = bails;
	writeText = vi.fn(async () => undefined);
	Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
	document.body.innerHTML = '';
});

afterEach(() => {
	delete window.Bails;
});

describe('the clipboard', () => {
	test('starts on the page, and copies its text when its element is clicked', async () => {
		document.body.innerHTML =
			'<button type="button" id="copy" data-antilia="clipboard" data-antilia-options=\'{"text":"A-42","on":"click"}\'>Copy</button>';

		await clipboard();
		document.getElementById('copy')!.click();

		await vi.waitFor(() => expect(writeText).toHaveBeenCalledWith('A-42'));
		expect(document.getElementById('copy')!.getAttribute('data-antilia-copy')).toBe('A-42');
	});

	test('copies on a double click when its options say so', async () => {
		const { startClipboard } = await clipboard();
		document.body.innerHTML = '<span id="cell">B-7</span>';
		const cell = document.getElementById('cell')!;
		startClipboard(cell, { text: 'B-7', on: 'dblclick', copied: 'Copiado' });

		cell.click();
		await Promise.resolve();
		expect(writeText).not.toHaveBeenCalled();

		cell.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
		await vi.waitFor(() => expect(writeText).toHaveBeenCalledWith('B-7'));
		await vi.waitFor(() => expect(document.getElementById('antilia-clipboard-status')?.textContent).toBe('Copiado'));
	});

	test('copies nothing once destroyed', async () => {
		const { startClipboard } = await clipboard();
		document.body.innerHTML = '<button id="gone">Copy</button>';
		const button = document.getElementById('gone')!;
		const started: Started = startClipboard(button, { text: 'C-1' });

		started.destroy();
		button.click();
		await Promise.resolve();

		expect(writeText).not.toHaveBeenCalled();
	});
});
