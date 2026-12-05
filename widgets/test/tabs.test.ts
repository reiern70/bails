import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import type { BailsApi } from '../src/host.ts';
import type { Started } from '../src/mount.ts';

/** The tabs' module, loaded once the page has its client, as a page loads it. */
async function tabs() {
	return import('../src/widgets/tabs.ts');
}

const OPTIONS = { selected: 'profile', orientation: 'horizontal', design: 'tabs', all: 'All tabs' } as const;

/** A tab's link, as bails_widgets::tabs::Tabs writes it. */
function tab(key: string, title: string, selected: boolean): string {
	return (
		`<div class="antilia-tab" role="presentation" data-tab="${key}"${selected ? ' data-selected' : ''}>` +
		`<a class="antilia-tab-button" role="tab" id="settings-tab-${key}" href="/settings?tab=${key}" ` +
		`aria-selected="${selected}" aria-controls="settings-${key}" tabindex="${selected ? 0 : -1}">` +
		`<span class="antilia-tab-title">${title}</span></a></div>`
	);
}

/** The tabs' element, as the server writes it: the profile chosen, the history a lazy tab not rendered yet. */
const TABS =
	'<div id="settings" class="antilia-tabs antilia-tabs-horizontal antilia-tabs-tabs" data-antilia="tabs" ' +
	'data-bails-on-select="/settings?e=tabs.select">' +
	'<div class="antilia-tabs-list" role="tablist" aria-orientation="horizontal">' +
	tab('profile', 'Profile', true) +
	tab('billing', 'Billing', false) +
	tab('history', 'History', false) +
	'</div><div class="antilia-tabs-panels">' +
	'<div id="settings-profile" class="antilia-tabs-panel" data-tab="profile" role="tabpanel">Ana</div>' +
	'<div id="settings-billing" class="antilia-tabs-panel" data-tab="billing" role="tabpanel" hidden>Free</div>' +
	'<div id="settings-history" class="antilia-tabs-panel" data-tab="history" role="tabpanel" hidden data-load></div>' +
	'</div></div>';

let fire: ReturnType<typeof vi.fn<BailsApi['fire']>>;
let started: Started | undefined;

beforeEach(() => {
	fire = vi.fn(() => true);
	const bails: BailsApi = {
		register: vi.fn(),
		onNodeAdded: () => () => undefined,
		onNodeRemoving: () => () => undefined,
		onMessage: () => () => undefined,
		fire
	};
	window.Bails = bails;
	document.body.innerHTML = '';
});

afterEach(() => {
	started?.destroy();
	started = undefined;
	delete window.Bails;
});

/**
 * Clicks the billing tab's link with `click`, its link going to the page itself, which jsdom can follow.
 *
 * @returns whether the click's default was prevented
 */
function clickBilling(click: MouseEvent): boolean {
	const link = document.getElementById('settings-tab-billing')!;
	link.setAttribute('href', '#billing');
	link.dispatchEvent(click);
	return click.defaultPrevented;
}

/** Puts the tabs into the page and starts them, as the mounter does. */
async function start() {
	const { startTabs } = await tabs();
	document.body.innerHTML = TABS;
	const element = document.getElementById('settings')!;
	started = startTabs(element, { ...OPTIONS });
	const link = (key: string) => document.getElementById(`settings-tab-${key}`)!;
	const panel = (key: string) => document.getElementById(`settings-${key}`)!;
	return { element, link, panel };
}

describe('the tabs', () => {
	test('show the panel of the tab chosen and keep the ids the server wrote', async () => {
		const { link, panel } = await start();

		expect(panel('profile').hidden).toBe(false);
		expect(panel('billing').hidden).toBe(true);
		expect(link('billing').getAttribute('aria-controls')).toBe('settings-billing');
		expect(panel('billing').getAttribute('aria-labelledby')).toBe('settings-tab-billing');
		expect(fire).not.toHaveBeenCalled();
	});

	test('choose a tab in place on a click and send its key with their event', async () => {
		const { element, link, panel } = await start();
		const click = new MouseEvent('click', { bubbles: true, cancelable: true, button: 0 });

		link('billing').dispatchEvent(click);

		expect(click.defaultPrevented).toBe(true);
		expect(panel('billing').hidden).toBe(false);
		expect(panel('profile').hidden).toBe(true);
		expect(link('billing').getAttribute('aria-selected')).toBe('true');
		expect(fire).toHaveBeenCalledExactlyOnceWith(element, 'select', { tab: 'billing', from: 'profile' });
	});

	test("mark a lazy tab's panel busy until the answer of their event brings it", async () => {
		const { element, link, panel } = await start();

		link('history').click();

		expect(fire).toHaveBeenCalledExactlyOnceWith(element, 'select', { tab: 'history', from: 'profile' });
		expect(panel('history').getAttribute('aria-busy')).toBe('true');

		// The answer renders the panel, without data-load.
		panel('history').removeAttribute('data-load');
		panel('history').textContent = '3 visits';
		await vi.waitFor(() => expect(panel('history').hasAttribute('aria-busy')).toBe(false));

		link('billing').click();
		expect(fire).toHaveBeenLastCalledWith(element, 'select', { tab: 'billing', from: 'history' });
	});

	test("mark a tab whose panel has changes not saved, and tell it again when an update renders its fields", async () => {
		const { element, panel } = await start();
		const marked = () =>
			element.querySelector('.antilia-tab[data-tab="profile"]')!.classList.contains('antilia-tab-modified');
		panel('profile').innerHTML = '<input name="name" value="Ana">';
		const field = panel('profile').querySelector('input')!;

		field.value = 'Eva';
		field.dispatchEvent(new Event('input', { bubbles: true }));
		expect(marked()).toBe(true);

		// The client's update renders the field with the value the server took, as its morph does.
		field.setAttribute('value', 'Eva');
		await vi.waitFor(() => expect(marked()).toBe(false));

		field.value = 'Eve';
		field.dispatchEvent(new Event('input', { bubbles: true }));
		expect(marked()).toBe(true);
		// An update that takes the field away.
		field.remove();
		await vi.waitFor(() => expect(marked()).toBe(false));
	});

	test('leave a click to open a tab elsewhere to the browser', async () => {
		const { panel } = await start();
		const click = new MouseEvent('click', { bubbles: true, cancelable: true, button: 0, ctrlKey: true });

		expect(clickBilling(click)).toBe(false);
		expect(panel('billing').hidden).toBe(true);
		expect(fire).not.toHaveBeenCalled();
	});

	test('start on the page with the menu of all tabs, and stop when destroyed', async () => {
		document.body.innerHTML = TABS.replace(
			'data-antilia="tabs"',
			`data-antilia="tabs" data-antilia-options='${JSON.stringify(OPTIONS)}'`
		);
		const { startTabs } = await tabs();
		const element = document.getElementById('settings')!;
		started = startTabs(element, { ...OPTIONS });
		const menu = element.querySelector('button[aria-label="All tabs"], [title="All tabs"]');
		expect(menu).not.toBeNull();

		started.destroy();
		started = undefined;
		const click = new MouseEvent('click', { bubbles: true, cancelable: true, button: 0 });

		expect(clickBilling(click)).toBe(false);
		expect(fire).not.toHaveBeenCalled();
	});
});
