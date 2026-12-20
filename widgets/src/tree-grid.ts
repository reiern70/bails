/*
 * The tree grids of antilia-widgets (#416), Bails' own module: a click on a branch's toggle sends the grid's toggle
 * and a click on a row its select, and one on a sortable header its sort, by Ajax in place of their links, and a click on an element of a row with
 * data-antilia-tree-action its action; the keys of a WAI-ARIA tree grid move the focus
 * among the rows, open and close a branch and select a row; the focus stays on its row while the server renders the
 * grid again. A grid made from JSON (#1024) opens and closes its branches itself: it reads a branch's children the
 * first time from the grid's resource, builds their rows from the grid's template with the DOM, filling their fields as
 * text alone, and tells the server what opened or closed. It sets the indent of each row and the height of a grid by their styles, from
 * their aria-level and data-antilia-height, again after each Ajax call, as an update that morphs a grid takes its
 * styles away, and leaves the rows the grid's single stop of the Tab key.
 */

import { copyPart, drawIcon, fill, isNode, type JsonNode, keepIcons, MOST_LEVEL, MOST_NODES, nodeId, readChildren } from './shared/tree-nodes.ts';

/** A tree grid, the component's element. */
const GRID = '[data-antilia-tree-grid]';

/** A grid's rows. */
const ROW = 'tr[data-key]';

/** A branch's toggle. */
const TOGGLE = '.antilia-tree-toggle';

/** An element of a row that sends one of the grid's actions. */
const ACTION = '[data-antilia-tree-action]';

/** The links of a row, which the rows stand for. */
const LINKS = 'a.antilia-tree-toggle, a.antilia-tree-content';

/** The link of a sortable column's header, which names the key it sorts by. */
const SORT = 'a.antilia-tree-grid-sort[href]';

/** What a click on a row leaves to itself. */
const OWN_CLICK = 'input, select, textarea, button, label, .antilia-col-resizer';

/** A level, as the server writes them. */
const LEVEL_PATTERN = /^\d{1,2}$/;

/** A height, as the server writes them: `240px`, `100%` or `80vh`. */
const HEIGHT_PATTERN = /^\d{1,4}(px|%|vh)$/;

/** The function the server calls once it rendered a row again, alone (#1192). */
const UPDATED_CALL = 'antilia-tree-grid-node-updated';

/** The key of the row focused while its grid is rendered again, by the grid's id. */
const focused = new Map<string, string>();

/** The levels of the rows, by their ids. */
const levels = new Map<string, number>();

function gridOf(element: Element): HTMLElement | null {
	return element.closest<HTMLElement>(GRID);
}

function isJson(grid: HTMLElement): boolean {
	return grid.hasAttribute('data-antilia-tree-children');
}

/** The rows of a grid, also those of the branches closed, not those of a grid in it. */
function allRowsOf(grid: HTMLElement): HTMLTableRowElement[] {
	return Array.from(grid.querySelectorAll<HTMLTableRowElement>(ROW)).filter((row) => gridOf(row) === grid);
}

/** The rows of a grid the user sees. */
function rowsOf(grid: HTMLElement): HTMLTableRowElement[] {
	return allRowsOf(grid).filter((row) => !row.hidden);
}

/** The level of a row, kept for one the server wrote again without it, as it no longer shows its node. */
function levelOf(row: Element): number {
	const written = row.getAttribute('aria-level') ?? '';
	if (!LEVEL_PATTERN.test(written)) {
		return levels.get(row.id) ?? 1;
	}
	levels.set(row.id, Number(written));
	return Number(written);
}

function send(row: HTMLTableRowElement, event: 'toggle' | 'select' | 'action', fields: Record<string, string> = {}): void {
	const grid = gridOf(row);
	const key = row.getAttribute('data-key');
	if (grid && key !== null) {
		window.Bails?.fire(grid, event, { key, ...fields });
	}
}

function focus(row: HTMLTableRowElement | undefined): void {
	if (!row) {
		return;
	}
	const grid = gridOf(row);
	for (const each of grid ? allRowsOf(grid) : []) {
		each.tabIndex = each === row ? 0 : -1;
	}
	row.focus();
}

/** The rows of a branch's descendants, also those hidden. */
function descendantsOf(grid: HTMLElement, row: HTMLTableRowElement): HTMLTableRowElement[] {
	const rows = allRowsOf(grid);
	const after = rows.slice(rows.indexOf(row) + 1);
	const end = after.findIndex((each) => levelOf(each) <= levelOf(row));
	return end < 0 ? after : after.slice(0, end);
}

/** The keys of a row's lineage, root first. */
function lineageOf(grid: HTMLElement, row: HTMLTableRowElement): string[] {
	const keys = [row.getAttribute('data-key') ?? ''];
	let level = levelOf(row);
	for (const each of allRowsOf(grid).slice(0, allRowsOf(grid).indexOf(row)).reverse()) {
		if (levelOf(each) < level) {
			level = levelOf(each);
			keys.unshift(each.getAttribute('data-key') ?? '');
		}
	}
	return keys;
}

/** The icon of a row: a leaf, or a branch closed or open. */
function setIcon(grid: HTMLElement, row: HTMLTableRowElement): void {
	drawIcon(grid, row.querySelector('.antilia-tree-icon'), row.getAttribute('aria-expanded'));
}

/** The rows of `nodes`, at `level`, built from the grid's template, each followed by its children's. */
function build(grid: HTMLElement, nodes: JsonNode[], level: number, rows: HTMLTableRowElement[] = []): HTMLTableRowElement[] {
	for (const node of nodes) {
		if (rows.length >= MOST_NODES || level > MOST_LEVEL) {
			break;
		}
		const row = isNode(node) ? copyPart(grid, 'row').querySelector('tr') : null;
		if (!row) {
			continue;
		}
		fill(row, node.data, { key: node.key, level: String(level) });
		const branch = !node.leaf;
		row.className = branch ? 'antilia-tree-item antilia-tree-grid-row' : 'antilia-tree-item antilia-tree-grid-row antilia-tree-item--leaf';
		row.id = nodeId(grid, node.key);
		row.setAttribute('role', 'row');
		row.setAttribute('data-key', node.key);
		row.setAttribute('aria-level', String(level));
		row.tabIndex = -1;
		if (branch) {
			row.setAttribute('aria-expanded', String(Array.isArray(node.children)));
			row.querySelector(TOGGLE)?.append(copyPart(grid, 'toggle'));
		}
		if (!branch || grid.hasAttribute('data-antilia-tree-select-branches')) {
			row.setAttribute('aria-selected', 'false');
		}
		row.querySelector<HTMLElement>('.antilia-tree-row')?.style.setProperty('--antilia-tree-level', String(level));
		keepIcons(row.querySelector('.antilia-tree-icon'), node);
		setIcon(grid, row);
		rows.push(row);
		build(grid, node.children ?? [], level + 1, rows);
	}
	return rows;
}

/** Shows the rows whose ancestors are all open, hides the others, and keeps one shown the stop of the Tab key. */
function show(grid: HTMLElement, changed: HTMLTableRowElement): void {
	let closed = Infinity;
	for (const row of allRowsOf(grid)) {
		const level = levelOf(row);
		if (level <= closed) {
			closed = row.getAttribute('aria-expanded') === 'false' ? level : Infinity;
			row.hidden = false;
		} else {
			if (row === document.activeElement) {
				focus(changed);
			}
			row.hidden = true;
		}
	}
	if (!rowsOf(grid).some((row) => row.tabIndex === 0)) {
		allRowsOf(grid).forEach((row) => (row.tabIndex = row === changed ? 0 : -1));
	}
}

/** Shows a JSON grid's branch open or closed. */
function expand(grid: HTMLElement, row: HTMLTableRowElement, open: boolean): void {
	row.setAttribute('aria-expanded', String(open));
	setIcon(grid, row);
	const label = grid.getAttribute(open ? 'data-antilia-tree-collapse' : 'data-antilia-tree-expand');
	if (label) {
		row.querySelector(`a${TOGGLE}`)?.setAttribute('aria-label', label);
	}
	show(grid, row);
}

/** The row a JSON grid shows selected: the one whose key the grid keeps. */
function markSelected(grid: HTMLElement): void {
	const key = grid.getAttribute('data-antilia-tree-selected');
	for (const row of allRowsOf(grid).filter((each) => each.hasAttribute('aria-selected'))) {
		const selected = row.getAttribute('data-key') === key;
		row.setAttribute('aria-selected', String(selected));
		row.classList.toggle('antilia-tree-item--selected', selected);
	}
}

/** Reads the children of a JSON grid's branch `row` and puts their rows after it. */
async function load(grid: HTMLElement, row: HTMLTableRowElement): Promise<void> {
	const toggle = row.querySelector(TOGGLE);
	toggle?.classList.add('antilia-tree-toggle--loading');
	row.setAttribute('aria-busy', 'true');
	const nodes = await readChildren(grid.getAttribute('data-antilia-tree-children') ?? '', lineageOf(grid, row));
	toggle?.classList.remove('antilia-tree-toggle--loading');
	row.removeAttribute('aria-busy');
	if (!row.isConnected) {
		return;
	}
	if (nodes === null) {
		expand(grid, row, false);
		send(row, 'toggle', { expanded: 'false' });
		return;
	}
	row.setAttribute('data-antilia-tree-loaded', '');
	const shown = new Set(allRowsOf(grid).map((each) => each.getAttribute('data-key')));
	row.after(...build(grid, nodes, levelOf(row) + 1).filter((each) => !shown.has(each.getAttribute('data-key'))));
	markSelected(grid);
	show(grid, row);
}

/** Opens or closes a branch, a JSON grid's in the browser. */
function toggle(row: HTMLTableRowElement): void {
	const grid = gridOf(row);
	if (!grid || !isJson(grid)) {
		send(row, 'toggle');
		return;
	}
	const open = row.getAttribute('aria-expanded') !== 'true';
	expand(grid, row, open);
	send(row, 'toggle', { expanded: String(open) });
	if (open && !row.hasAttribute('data-antilia-tree-loaded') && !row.hasAttribute('aria-busy') &&
		descendantsOf(grid, row).length === 0) {
		void load(grid, row);
	}
}

function select(row: HTMLTableRowElement): void {
	const grid = gridOf(row);
	if (grid && isJson(grid)) {
		if (grid.hasAttribute('data-antilia-tree-open-on-select') && row.getAttribute('aria-expanded') === 'false') {
			toggle(row);
		}
		grid.setAttribute('data-antilia-tree-selected', row.getAttribute('data-key') ?? '');
		markSelected(grid);
	}
	send(row, 'select');
}

function prepare(grid: HTMLElement): void {
	const height = grid.getAttribute('data-antilia-height') ?? '';
	if (HEIGHT_PATTERN.test(height)) {
		grid.style.height = height;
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

/**
 * Settles a row rendered again: the stop of the Tab key stays on it if it was there; one the server no longer shows
 * leaves the grid, or, in a branch closed, the branch forgets its children, which it reads again as it opens.
 */
function updated({ id }: { id: string }): void {
	const row = document.getElementById(id);
	const grid = row && gridOf(row);
	if (!(row instanceof HTMLTableRowElement) || !grid) {
		return;
	}
	const focusedRow = document.activeElement === row;
	if (row.hasAttribute('aria-level')) {
		if (!rowsOf(grid).some((each) => each.tabIndex === 0)) {
			row.tabIndex = 0;
		}
		return;
	}
	const rows = allRowsOf(grid);
	let closed: HTMLTableRowElement | undefined;
	let level = levelOf(row);
	for (const each of rows.slice(0, rows.indexOf(row)).reverse()) {
		if (levelOf(each) < level) {
			level = levelOf(each);
			closed = each.getAttribute('aria-expanded') === 'false' ? each : closed;
		}
	}
	if (closed) {
		descendantsOf(grid, closed).forEach((each) => each.remove());
		closed.removeAttribute('data-antilia-tree-loaded');
		return;
	}
	const at = rows.indexOf(row);
	[row, ...descendantsOf(grid, row)].forEach((each) => each.remove());
	const next = rowsOf(grid).find((each) => rows.indexOf(each) > at) ?? rowsOf(grid).pop();
	if (focusedRow) {
		focus(next);
	} else if (next && !rowsOf(grid).some((each) => each.tabIndex === 0)) {
		next.tabIndex = 0;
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
	if (!target || event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey) {
		return;
	}
	const header = target.closest(SORT);
	const sorted = header && gridOf(header);
	if (sorted) {
		event.preventDefault();
		window.Bails?.fire(sorted, 'sort', { key: header.getAttribute('data-antilia-sort') ?? '' });
		return;
	}
	const row = target.closest<HTMLTableRowElement>(ROW);
	if (!row || !gridOf(row)) {
		return;
	}
	const action = target.closest(ACTION);
	if (action && row.contains(action)) {
		event.preventDefault();
		send(row, 'action', { action: action.getAttribute('data-antilia-tree-action') ?? '' });
		return;
	}
	const arrow = target.closest(TOGGLE);
	if (arrow && row.hasAttribute('aria-expanded') && (arrow instanceof HTMLAnchorElement || isJson(gridOf(row)!))) {
		event.preventDefault();
		if (isJson(gridOf(row)!)) {
			focus(row);
		}
		toggle(row);
	} else if (row.hasAttribute('aria-selected') && !target.closest(OWN_CLICK)) {
		event.preventDefault();
		select(row);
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
				toggle(row);
			} else if (expanded === 'true' && rows[at + 1] && levelOf(rows[at + 1]) > level) {
				focus(rows[at + 1]);
			}
			break;
		case 'ArrowLeft':
			if (expanded === 'true') {
				toggle(row);
			} else {
				focus(rows.slice(0, at).reverse().find((each) => levelOf(each) < level));
			}
			break;
		case 'Enter':
		case ' ':
			if (row.hasAttribute('aria-selected')) {
				select(row);
			} else if (expanded !== null) {
				toggle(row);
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
	bails?.register(UPDATED_CALL, updated as (...args: never[]) => unknown);
	bails?.onNodeAdded((element) => scan(element));
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE ?? '/ajax/call/done', () => scan(document));
	scan(document);
}

if (document.readyState === 'loading') {
	document.addEventListener('DOMContentLoaded', start, { once: true });
} else {
	start();
}
