import { afterEach, beforeAll, beforeEach, describe, expect, test, vi } from 'vitest';

import type { BailsApi } from '../src/host.ts';

/** The page's client: the events fired, and the listeners of the nodes the updates add. */
const fire = vi.fn((_element: Element, _event: string) => true);
const added = new Set<(element: Element) => void>();
const bails: BailsApi = {
	fire,
	register: vi.fn(),
	onNodeAdded: (listener) => (added.add(listener), () => void added.delete(listener)),
	onNodeRemoving: () => () => undefined,
	onMessage: () => () => undefined
};

/** The dialog's module and the mounter, loaded once the page has its client, as a page loads them. */
async function modules() {
	const [dialog, mount] = await Promise.all([import('../src/widgets/dialog.ts'), import('../src/mount.ts')]);
	return { ...dialog, mounter: mount.mounter };
}

/** The markup bails_widgets::Dialog writes, with the content of a template: a title, a close button and a field. */
function dialog(id: string, open: boolean, inside = ''): string {
	const options = JSON.stringify({ open, closeOnEscape: true, trapFocus: true, closeLabel: 'Cerrar' });
	const content =
		`<div class="modal-dialog-overlay"><div class="modal-dialog" role="dialog" aria-modal="true">` +
		`<div class="modal-dialog-content"><div class="modal-dialog-header"><h2 class="modal-dialog-title">${id}</h2>` +
		`<button type="button" class="modal-dialog-close">×</button></div>` +
		`<div class="modal-dialog-body"><input id="${id}-field">${inside}</div></div></div></div>`;
	return (
		`<div id="${id}" class="dialog-theme-default" data-antilia="dialog" data-antilia-options='${options}'>` +
		`${open ? content : ''}</div>`
	);
}

function escape(target: Element) {
	target.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
}

beforeAll(() => {
	window.Bails = bails;
});

beforeEach(() => {
	fire.mockClear();
});

afterEach(async () => {
	(await modules()).mounter.stop(document.documentElement);
	document.body.innerHTML = '';
});

describe('the dialog', () => {
	test('an open one starts on the page, closes with Escape at once, and fires close at its element', async () => {
		document.body.innerHTML = '<button id="opener">Open</button>' + dialog('edit', true);
		const { mounter } = await modules();
		mounter.start(document.documentElement);
		const element = document.getElementById('edit')!;
		const overlay = element.querySelector<HTMLElement>('.modal-dialog-overlay')!;

		escape(document.getElementById('edit-field')!);

		expect(overlay.hidden).toBe(true);
		expect(fire).toHaveBeenCalledTimes(1);
		expect(fire).toHaveBeenCalledWith(element, 'close');

		escape(document.getElementById('edit-field')!);
		element.querySelector<HTMLElement>('.modal-dialog-close')!.click();
		expect(fire, 'closed once, until the server writes it again').toHaveBeenCalledTimes(1);
	});

	test('its close button closes it too', async () => {
		document.body.innerHTML = dialog('edit', true);
		const { mounter } = await modules();
		mounter.start(document.documentElement);

		document.querySelector<HTMLElement>('#edit .modal-dialog-close')!.click();

		expect(fire).toHaveBeenCalledWith(document.getElementById('edit'), 'close');
	});

	test('a closed one starts nothing', async () => {
		const { startDialog } = await modules();
		document.body.innerHTML = dialog('edit', false);

		expect(startDialog(document.getElementById('edit')!, { open: false })).toBeUndefined();
		expect(startDialog(document.getElementById('edit')!, null)).toBeUndefined();
	});

	test('is named by its title, and titles its close button, as Wicket does', async () => {
		document.body.innerHTML = dialog('edit', true, dialog('confirm', true));
		document.querySelector('#confirm .modal-dialog-close')!.setAttribute('title', 'No');
		const { mounter } = await modules();
		mounter.start(document.documentElement);

		const named = document.querySelector('#edit .modal-dialog')!;
		const title = document.querySelector('#edit .modal-dialog-title')!;
		expect(title.id).not.toBe('');
		expect(named.getAttribute('aria-labelledby')).toBe(title.id);
		const close = document.querySelector('#edit .modal-dialog-close')!;
		expect(close.getAttribute('title')).toBe('Cerrar');
		expect(close.getAttribute('aria-label')).toBe('Cerrar');
		expect(
			document.querySelector('#confirm .modal-dialog-close')!.getAttribute('title'),
			'the template gives its title'
		).toBe('No');
	});

	test('one over another: Escape closes the one on top, then the one below', async () => {
		document.body.innerHTML = dialog('edit', true, dialog('confirm', true));
		const { mounter } = await modules();
		mounter.start(document.documentElement);

		escape(document.getElementById('confirm-field')!);
		expect(fire).toHaveBeenCalledTimes(1);
		expect(fire).toHaveBeenLastCalledWith(document.getElementById('confirm'), 'close');

		// the server writes the one on top again, closed, and the client replaces it
		const confirm = document.getElementById('confirm')!;
		mounter.stop(confirm);
		confirm.outerHTML = dialog('confirm', false);

		escape(document.getElementById('edit-field')!);
		expect(fire).toHaveBeenCalledTimes(2);
		expect(fire).toHaveBeenLastCalledWith(document.getElementById('edit'), 'close');
	});

	test('taken out by an update, it fires nothing and gives the focus back', async () => {
		document.body.innerHTML = '<button id="opener">Open</button>' + dialog('edit', true);
		document.getElementById('opener')!.focus();
		const { mounter } = await modules();
		const listening = added.size;
		mounter.start(document.documentElement);
		expect(added.size, 'it listens to the updates, which may change its content').toBe(listening + 1);

		mounter.stop(document.getElementById('edit')!);

		expect(fire).not.toHaveBeenCalled();
		expect(document.activeElement?.id).toBe('opener');
		expect(added.size, 'it stops listening to them').toBe(listening);
	});
});
