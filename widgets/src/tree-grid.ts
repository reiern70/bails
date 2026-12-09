/*
 * The tree grids of antilia-widgets (#416), Bails' own module: a click on a branch's toggle sends the grid's toggle
 * and a click on a row its select, by Ajax in place of their links; the keys of a WAI-ARIA tree grid move the focus
 * among the rows, open and close a branch and select a row; the focus stays on its row while the server renders the
 * grid again. It writes no markup: it sets the indent of each row and the height of a grid by their styles, from
 * their aria-level and data-antilia-height, again after each Ajax call, as an update that morphs a grid takes its
 * styles away, and leaves the rows the grid's single stop of the Tab key.
 */

/** A tree grid, the component's element. */
const GRID = '[data-antilia-tree-grid]';

/** A grid's rows. */
const ROW = 'tr[data-key]';

/** A branch's toggle. */
const TOGGLE = 'a.antilia-tree-toggle';

/** The links of a row, which the rows stand for. */
const LINKS = 'a.antilia-tree-toggle, a.antilia-tree-content';

/** What a click on a row leaves to itself. */
const OWN_CLICK = 'input, select, textarea, button, label, .antilia-col-resizer';

/** A level, as the server writes them. */
const LEVEL_PATTERN = /^\d{1,2}$/;

/** A height in whole pixels. */
const HEIGHT_PATTERN = /^\d{1,4}$/;

/** The key of the row focused while its grid is rendered again, by the grid's id. */
const focused = new Map<string, string>();

function gridOf(element: Element): HTMLElement | null {
	return element.closest<HTMLElement>(GRID);
}

/** The rows of a grid, not those of a grid in it. */
function rowsOf(grid: HTMLElement): HTMLTableRowElement[] {
	return Array.from(grid.querySelectorAll<HTMLTableRowElement>(ROW)).filter((row) => gridOf(row) === grid);
}

function levelOf(row: Element): number {
	const level = row.getAttribute('aria-level') ?? '';
	return LEVEL_PATTERN.test(level) ? Number(level) : 1;
}

function send(row: HTMLTableRowElement, event: 'toggle' | 'select'): void {
	const grid = gridOf(row);
	const key = row.getAttribute('data-key');
	if (grid && key !== null) {
		window.Bails?.fire(grid, event, { key });
	}
}

function focus(row: HTMLTableRowElement | undefined): void {
	if (!row) {
		return;
	}
	const grid = gridOf(row);
	for (const each of grid ? rowsOf(grid) : []) {
		each.tabIndex = each === row ? 0 : -1;
	}
	row.focus();
}

function prepare(grid: HTMLElement): void {
	const height = grid.getAttribute('data-antilia-height') ?? '';
	if (HEIGHT_PATTERN.test(height)) {
		grid.style.height = `${height}px`;
	}
	for (const row of rowsOf(grid)) {
		row.querySelector<HTMLElement>('.antilia-tree-row')?.style.setProperty('--antilia-tree-level', String(levelOf(row)));
		row.querySelectorAll<HTMLElement>(LINKS).forEach((link) => (link.tabIndex = -1));
	}
	const key = grid.id ? focused.get(grid.id) : undefined;
	if (key !== undefined) {
		focused.delete(grid.id);
		focus(rowsOf(grid).find((row) => row.getAttribute('data-key') === key));
	}
}

function scan(root: ParentNode): void {
	const grids = Array.from(root.querySelectorAll<HTMLElement>(GRID));
	if (root instanceof HTMLElement && root.matches(GRID)) {
		grids.unshift(root);
	}
	grids.forEach(prepare);
}

function click(event: MouseEvent): void {
	const target = event.target instanceof Element ? event.target : null;
	const row = target?.closest<HTMLTableRowElement>(ROW);
	if (!target || !row || !gridOf(row) || event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey) {
		return;
	}
	if (target.closest(TOGGLE)) {
		event.preventDefault();
		send(row, 'toggle');
	} else if (row.hasAttribute('aria-selected') && !target.closest(OWN_CLICK)) {
		event.preventDefault();
		send(row, 'select');
	}
}

/** The row a key moves the focus to from `row`, or what it sends. */
function keydown(event: KeyboardEvent): void {
	const row = event.target instanceof HTMLTableRowElement && event.target.matches(ROW) ? event.target : null;
	const grid = row && gridOf(row);
	if (!row || !grid || event.altKey || event.ctrlKey || event.metaKey) {
		return;
	}
	const rows = rowsOf(grid);
	const at = rows.indexOf(row);
	const level = levelOf(row);
	const expanded = row.getAttribute('aria-expanded');
	let handled = true;
	switch (event.key) {
		case 'ArrowDown':
			focus(rows[at + 1]);
			break;
		case 'ArrowUp':
			focus(rows[at - 1]);
			break;
		case 'Home':
			focus(rows[0]);
			break;
		case 'End':
			focus(rows[rows.length - 1]);
			break;
		case 'ArrowRight':
			if (expanded === 'false') {
				send(row, 'toggle');
			} else if (expanded === 'true' && rows[at + 1] && levelOf(rows[at + 1]) > level) {
				focus(rows[at + 1]);
			}
			break;
		case 'ArrowLeft':
			if (expanded === 'true') {
				send(row, 'toggle');
			} else {
				focus(rows.slice(0, at).reverse().find((each) => levelOf(each) < level));
			}
			break;
		case 'Enter':
		case ' ':
			if (row.hasAttribute('aria-selected')) {
				send(row, 'select');
			} else if (expanded !== null) {
				send(row, 'toggle');
			}
			break;
		default:
			handled = false;
	}
	if (handled) {
		event.preventDefault();
	}
}

function start(): void {
	document.addEventListener('click', click);
	document.addEventListener('keydown', keydown);
	const bails = window.Bails;
	bails?.onNodeRemoving((element) => {
		const active = document.activeElement;
		const row = active instanceof HTMLTableRowElement && element.contains(active) ? active : null;
		const grid = row && gridOf(row);
		const key = row?.getAttribute('data-key');
		if (grid?.id && key != null) {
			focused.set(grid.id, key);
		}
	});
	bails?.onNodeAdded((element) => scan(element));
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE ?? '/ajax/call/done', () => scan(document));
	scan(document);
}

if (document.readyState === 'loading') {
	document.addEventListener('DOMContentLoaded', start, { once: true });
} else {
	start();
}
