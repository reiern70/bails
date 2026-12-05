import { DynamicDataTable } from '@antilia/core/data-table';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import type { BailsApi } from '../src/host.ts';

/** The table's module, loaded once the page has its client, as a page loads it. */
async function dataTable() {
	return import('../src/widgets/data-table.ts');
}

const OPTIONS = {
	id: 'bails-people',
	dataUrl: '/people?r=people.rows',
	columns: [
		{
			template:
				'<input type="checkbox" class="ant-data-table-select" data-dt-action="_antilia-select" ' +
				'data-dt-action-unchecked="_antilia-deselect" aria-label="Select row">',
			cssClass: 'ant-data-table-selection'
		},
		{ template: '{{name}}', cssClass: 'name' },
		{ template: '<button type="button" data-dt-action="greet">Greet</button>' }
	],
	selection: 'many'
};

/** The table's element, as bails_widgets::table::AntiliaTable writes it. */
const TABLE =
	`<table id="bails-people" class="ant-data-table" data-antilia="data-table" data-bails-on-action="/people?e=people.action">` +
	'<thead><tr class="navigation"><td colspan="3"><div class="ant-data-table-navigation"><div class="ant-data-table-paging">' +
	'<div class="navigatorLabel"><div data-bails-navigation="label" role="status"></div></div><div class="navigator"><div>' +
	'<a class="first" data-dt-action="_bails-first" aria-disabled="true">&lt;&lt;</a>' +
	'<a class="prev" data-dt-action="_bails-previous" aria-disabled="true">&lt;</a>' +
	'<a class="next" data-dt-action="_bails-next" aria-disabled="true">&gt;</a>' +
	'<a class="last" data-dt-action="_bails-last" aria-disabled="true">&gt;&gt;</a>' +
	'</div></div></div></div></td></tr>' +
	'<tr class="ant-data-table-headers"><th class="ant-data-table-selection"><input type="checkbox" ' +
	'class="ant-data-table-select-page" data-dt-action="_antilia-select-page" data-dt-action-unchecked="_antilia-deselect-page"></th>' +
	'<th class="name">Name</th><th></th></tr></thead><tbody></tbody></table>';

/** The rows of a page of a thousand people, `first` the place of the first. */
function page(first: number, page: number, count = 2) {
	const rows = Array.from({ length: count }, (_, i) => ({
		key: String(first + i + 1),
		number: first + i + 1,
		selected: false,
		data: { id: first + i + 1, name: `Person ${first + i + 1}` }
	}));
	return {
		rows,
		itemCount: 1000,
		currentPage: page,
		navigation: { label: `Showing ${first + 1} to ${first + count} of 1000`, page, pages: 500 }
	};
}

let registered: Map<string, (...args: unknown[]) => unknown>;
let fire: ReturnType<typeof vi.fn>;
let fetched: string[];
let answers: unknown[];

beforeEach(() => {
	registered = new Map();
	fire = vi.fn(() => true);
	const bails: BailsApi & { fire: typeof fire } = {
		register: (name, fn) => void registered.set(name, fn as (...args: unknown[]) => unknown),
		onNodeAdded: () => () => undefined,
		onNodeRemoving: () => () => undefined,
		onMessage: () => () => undefined,
		fire
	};
	window.Bails = bails;
	fetched = [];
	answers = [];
	window.fetch = vi.fn(async (url: string | URL | Request) => {
		fetched.push(String(url));
		const answer = answers.shift() ?? page(0, 0);
		return { ok: true, status: 200, json: async () => answer } as Response;
	}) as typeof window.fetch;
	document.head.innerHTML = '<meta name="bails-state" content="7.1">';
	document.body.innerHTML = '';
});

afterEach(() => {
	for (const id of Object.keys(DynamicDataTable.instances)) {
		DynamicDataTable.instances[id].destroy();
	}
	delete window.Bails;
});

/** Puts the table into the page and starts it, as the mounter does. */
async function start(options: object = OPTIONS) {
	const { startTable } = await dataTable();
	document.body.innerHTML = TABLE;
	const element = document.getElementById('bails-people')!;
	const table = startTable(element, options as Parameters<typeof startTable>[1]);
	await vi.waitFor(() => expect(element.querySelectorAll('tbody tr[data-key]').length).toBeGreaterThan(0));
	return { element, table };
}

/** The query of the URL of a load. */
function query(url: string): Record<string, string> {
	return Object.fromEntries(new URL(url).searchParams);
}

describe('the data table', () => {
	test('loads its rows with the page state token and tells what its navigation says', async () => {
		answers.push(page(20, 10));

		const { element } = await start();

		expect(fetched).toHaveLength(1);
		expect(new URL(fetched[0]).pathname).toBe('/people');
		expect(query(fetched[0])).toEqual({ r: 'people.rows', s: '7.1' });
		const keys = Array.from(element.querySelectorAll('tbody tr[data-key]'), (row) => row.getAttribute('data-key'));
		expect(keys).toEqual(['21', '22']);
		expect(element.querySelector('tbody tr td.name')!.textContent).toBe('Person 21');
		expect(element.querySelector('[data-bails-navigation="label"]')!.textContent).toBe('Showing 21 to 22 of 1000');
		for (const action of ['_bails-first', '_bails-previous', '_bails-next', '_bails-last']) {
			const button = element.querySelector(`[data-dt-action="${action}"]`)!;
			expect(button.getAttribute('href'), action).toBe('#');
			expect(button.hasAttribute('aria-disabled'), action).toBe(false);
		}
	});

	test('disables the buttons of the pages there is none to go to', async () => {
		const { navigate } = await dataTable();
		document.body.innerHTML = TABLE;
		const element = document.getElementById('bails-people')!;

		navigate(element, { label: 'Showing 1 to 20 of 30', page: 0, pages: 2 });

		const enabled = (action: string) =>
			element.querySelector(`[data-dt-action="${action}"]`)!.getAttribute('aria-disabled') !== 'true';
		expect([enabled('_bails-first'), enabled('_bails-previous')]).toEqual([false, false]);
		expect([enabled('_bails-next'), enabled('_bails-last')]).toEqual([true, true]);

		navigate(element, { label: 'No Records Found', page: 0, pages: 0 });
		expect(element.querySelector('[data-bails-navigation="label"]')!.textContent).toBe('No Records Found');
		expect(['_bails-first', '_bails-previous', '_bails-next', '_bails-last'].map(enabled)).toEqual([
			false,
			false,
			false,
			false
		]);
	});

	test("sends a row's action and key with the table's event", async () => {
		const { element } = await start();

		(element.querySelector('tbody tr[data-key="2"] button') as HTMLElement).click();

		expect(fire).toHaveBeenCalledWith(element, 'action', { action: 'greet', key: '2' });
	});

	test('sends the buttons of the navigation and the headers with no key, and how many rows it shows', async () => {
		const { element } = await start();

		(element.querySelector('[data-dt-action="_bails-next"]') as HTMLElement).click();
		expect(fire).toHaveBeenLastCalledWith(element, 'action', { action: '_bails-next', key: '' });

		(element.querySelector('.ant-data-table-select-page') as HTMLElement).click();
		expect(fire).toHaveBeenLastCalledWith(element, 'action', {
			action: '_antilia-select-page',
			key: '',
			shown: 2
		});
	});

	test('starts on the page, and loads the rows again when an answer calls antilia.data-table.reload', async () => {
		// The module anew, which registers its function with this test's client and starts the table on the page.
		vi.resetModules();
		document.body.innerHTML = TABLE.replace(
			'data-antilia="data-table"',
			`data-antilia="data-table" data-antilia-options='${JSON.stringify(OPTIONS)}'`
		);
		const element = document.getElementById('bails-people')!;
		await dataTable();
		await vi.waitFor(() => expect(element.querySelectorAll('tbody tr[data-key]').length).toBe(2));
		document.head.innerHTML = '<meta name="bails-state" content="7.2">';
		answers.push(page(20, 10));

		const reload = registered.get('antilia.data-table.reload')!;
		expect(reload).toBeTypeOf('function');
		await reload('bails-people', { top: true });

		expect(fetched).toHaveLength(2);
		expect(query(fetched[1])).toEqual({ r: 'people.rows', s: '7.2' });
		expect(element.querySelector('tbody tr[data-key]')!.getAttribute('data-key')).toBe('21');
	});

	test('loads the rows after those it shows for an infinite list', async () => {
		const { table } = await start({ ...OPTIONS, infinite: true });

		await table.cfg.load!(true);

		expect(query(fetched[1])).toEqual({ r: 'people.rows', s: '7.1', more: 'true', first: '2' });
	});
});
