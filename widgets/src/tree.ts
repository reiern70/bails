/*
 * The trees of antilia-widgets (#114), Bails' own module. A click on a branch's toggle sends the tree's toggle and a
 * click on a node its select, by Ajax in place of their links, and a click on an element of a node with
 * data-antilia-tree-action its action; the keys of a WAI-ARIA tree move the focus among the nodes shown, open and
 * close a branch and select a node. A tree rendered on the server is rendered again by its events. A JSON tree opens
 * and closes its branches itself: it reads a branch's children the first time from the tree's resource, builds their
 * items from the tree's templates with the DOM, filling their fields as text alone, and tells the server what opened
 * or closed. It sets the indent of each node and the height of a tree by their styles, from their aria-level and
 * data-antilia-height, again after each Ajax call. In a tree with data-antilia-tree-multiple Ctrl, or Command, selects
 * one node more or leaves it out and Shift those from the last clicked (#1886).
 */

import { copyPart, drawIcon, fill, isNode, type JsonNode, keepIcons, MOST_LEVEL, MOST_NODES, nodeId, readChildren } from './shared/tree-nodes.ts';

/** A tree, the component's element. */
const TREE = '[data-antilia-tree]';

/** A tree's nodes. */
const ITEM = 'li[role="treeitem"][data-key]';

/** A branch's toggle. */
const TOGGLE = '.antilia-tree-toggle';

/** An element of a node that sends one of the tree's actions. */
const ACTION = '[data-antilia-tree-action]';

/** The links of a node, which the nodes stand for. */
const LINKS = 'a.antilia-tree-toggle, a.antilia-tree-content';

/** How a selection changes those there are, in a tree of several: one alone, one more or less, or a range. */
type Mode = 'one' | 'toggle' | 'range';

/** What a click on a node leaves to itself. */
const OWN_CLICK = 'input, select, textarea, button, label';

/** A level, as the server writes them. */
const LEVEL_PATTERN = /^\d{1,2}$/;

/** A height, as the server writes them: `240px`, `100%` or `80vh`. */
const HEIGHT_PATTERN = /^\d{1,4}(px|%|vh)$/;

/** The function the server calls once it rendered a node again, alone (#1192). */
const UPDATED_CALL = 'antilia-tree-node-updated';

/** The key of the node focused while its tree is rendered again, by the tree's id. */
const focused = new Map<string, string>();

function treeOf(element: Element): HTMLElement | null {
	return element.closest<HTMLElement>(TREE);
}

function isJson(tree: HTMLElement): boolean {
	return tree.hasAttribute('data-antilia-tree-children');
}

/** The nodes of a tree the user sees, every ancestor open, not those of a tree in it. */
function itemsOf(tree: HTMLElement): HTMLLIElement[] {
	return Array.from(tree.querySelectorAll<HTMLLIElement>(ITEM)).filter((item) => {
		if (treeOf(item) !== tree) {
			return false;
		}
		for (let parent = parentItem(item); parent; parent = parentItem(parent)) {
			if (parent.getAttribute('aria-expanded') !== 'true') {
				return false;
			}
		}
		return true;
	});
}

function parentItem(item: Element): HTMLLIElement | null {
	return item.parentElement?.closest<HTMLLIElement>(ITEM) ?? null;
}

function levelOf(item: Element): number {
	const level = item.getAttribute('aria-level') ?? '';
	return LEVEL_PATTERN.test(level) ? Number(level) : 1;
}

/** The group of an item's children, if it has one. */
function groupOf(item: HTMLLIElement): HTMLUListElement | null {
	return item.querySelector<HTMLUListElement>(':scope > ul[role="group"]');
}

/** The keys of an item's lineage, root first. */
function lineageOf(item: HTMLLIElement): string[] {
	const keys: string[] = [];
	for (let each: HTMLLIElement | null = item; each; each = parentItem(each)) {
		keys.unshift(each.getAttribute('data-key') ?? '');
	}
	return keys;
}

function send(item: HTMLLIElement, event: string, fields: Record<string, string> = {}): void {
	const tree = treeOf(item);
	const key = item.getAttribute('data-key');
	if (tree && key !== null) {
		window.Bails?.fire(tree, event, { key, ...fields });
	}
}

function focus(item: HTMLLIElement | undefined): void {
	if (!item) {
		return;
	}
	const tree = treeOf(item);
	for (const each of tree ? Array.from(tree.querySelectorAll<HTMLLIElement>(ITEM)) : []) {
		each.tabIndex = each === item ? 0 : -1;
	}
	item.focus();
}

/** The icon of an item: a leaf, or a branch closed or open. */
function setIcon(tree: HTMLElement, item: HTMLLIElement): void {
	drawIcon(tree, item.querySelector(':scope > .antilia-tree-row > .antilia-tree-icon'), item.getAttribute('aria-expanded'));
}

/** The item of `node`, at `level`, built from the tree's templates, with its children's if it has them. */
function build(tree: HTMLElement, node: JsonNode, level: number, count: { nodes: number }): HTMLLIElement {
	count.nodes += 1;
	const branch = !node.leaf;
	const selectable = !branch || tree.hasAttribute('data-antilia-tree-select-branches');
	const item = document.createElement('li');
	item.className = branch ? 'antilia-tree-item' : 'antilia-tree-item antilia-tree-item--leaf';
	item.setAttribute('role', 'treeitem');
	item.setAttribute('data-key', node.key);
	item.setAttribute('aria-level', String(level));
	item.tabIndex = -1;
	if (tree.hasAttribute('data-antilia-drag-area')) {
		item.draggable = true;
		item.setAttribute('data-antilia-drag', node.key);
		if (branch) {
			item.setAttribute('data-antilia-drop', 'on');
			item.setAttribute('data-antilia-onto', node.key);
		}
	}
	const expanded = branch && Array.isArray(node.children);
	if (branch) {
		item.setAttribute('aria-expanded', String(expanded));
	}
	if (selectable) {
		item.setAttribute('aria-selected', 'false');
	}
	const row = document.createElement('div');
	row.className = 'antilia-tree-row';
	row.id = nodeId(tree, node.key);
	row.style.setProperty('--antilia-tree-level', String(level));
	const toggle = document.createElement('span');
	toggle.className = 'antilia-tree-toggle';
	toggle.setAttribute('aria-hidden', 'true');
	if (branch) {
		toggle.append(copyPart(tree, 'toggle'));
	}
	const icon = document.createElement('span');
	icon.className = 'antilia-tree-icon';
	icon.setAttribute('aria-hidden', 'true');
	keepIcons(icon, node);
	const content = document.createElement('span');
	content.className = 'antilia-tree-content';
	const template = copyPart(tree, 'node');
	fill(template, node.data, { key: node.key, level: String(level) });
	content.append(template);
	row.append(toggle, icon, content);
	item.append(row);
	setIcon(tree, item);
	if (expanded) {
		item.append(group(tree, node.children ?? [], level + 1, count));
	}
	return item;
}

/** The group of `nodes`, at `level`: their items, or the text that there are none. */
function group(tree: HTMLElement, nodes: JsonNode[], level: number, count: { nodes: number }): HTMLUListElement {
	const list = document.createElement('ul');
	list.className = 'antilia-tree-group';
	list.setAttribute('role', 'group');
	const valid = nodes.filter((node) => count.nodes < MOST_NODES && level <= MOST_LEVEL && isNode(node));
	for (const node of valid) {
		if (count.nodes >= MOST_NODES) {
			break;
		}
		list.append(build(tree, node, level, count));
	}
	if (list.childElementCount === 0) {
		list.append(status(tree, 'empty', level));
	}
	return list;
}

/** An item that says a group is loading, or has nothing to show. */
function status(tree: HTMLElement, kind: 'empty' | 'loading', level: number): HTMLLIElement {
	const item = document.createElement('li');
	item.setAttribute('role', 'none');
	item.className = `antilia-tree-status antilia-tree-status--${kind}`;
	item.style.setProperty('--antilia-tree-level', String(level));
	item.textContent = tree.querySelector(':scope > .antilia-tree-status')?.getAttribute(`data-antilia-tree-${kind}`) ?? '';
	return item;
}

/** Reads the children of a JSON tree's branch `item` and puts their group into it. */
async function load(tree: HTMLElement, item: HTMLLIElement): Promise<void> {
	const url = tree.getAttribute('data-antilia-tree-children') ?? '';
	const toggle = item.querySelector(`:scope > .antilia-tree-row > ${TOGGLE}`);
	const level = levelOf(item) + 1;
	const waiting = document.createElement('ul');
	waiting.className = 'antilia-tree-group';
	waiting.setAttribute('role', 'group');
	waiting.append(status(tree, 'loading', level));
	item.append(waiting);
	toggle?.classList.add('antilia-tree-toggle--loading');
	const nodes = await readChildren(url, lineageOf(item));
	toggle?.classList.remove('antilia-tree-toggle--loading');
	waiting.remove();
	if (!item.isConnected) {
		return;
	}
	if (nodes === null) {
		expand(tree, item, false);
		send(item, 'toggle', { expanded: 'false' });
		return;
	}
	const built = group(tree, nodes, level, { nodes: 0 });
	built.hidden = item.getAttribute('aria-expanded') !== 'true';
	item.append(built);
	markSelected(tree);
}

/** Shows a JSON tree's branch open or closed. */
function expand(tree: HTMLElement, item: HTMLLIElement, open: boolean): void {
	item.setAttribute('aria-expanded', String(open));
	const children = groupOf(item);
	if (children) {
		children.hidden = !open;
	}
	setIcon(tree, item);
	const toggle = item.querySelector(`:scope > .antilia-tree-row > a${TOGGLE}`);
	const label = tree.getAttribute(open ? 'data-antilia-tree-collapse' : 'data-antilia-tree-expand');
	if (toggle && label) {
		toggle.setAttribute('aria-label', label);
	}
}

/** Opens or closes a branch, or swaps it with `open` not given. */
function toggle(item: HTMLLIElement, open?: boolean): void {
	const tree = treeOf(item);
	const expanded = item.getAttribute('aria-expanded');
	if (!tree || expanded === null) {
		return;
	}
	if (!isJson(tree)) {
		if (open === undefined || open !== (expanded === 'true')) {
			send(item, 'toggle');
		}
		return;
	}
	const now = open ?? expanded !== 'true';
	if (now === (expanded === 'true')) {
		return;
	}
	expand(tree, item, now);
	send(item, 'toggle', { expanded: String(now) });
	if (now && !groupOf(item)) {
		void load(tree, item);
	}
}

function isMultiple(tree: HTMLElement): boolean {
	return tree.hasAttribute('data-antilia-tree-multiple');
}

/** The keys of the nodes selected in a JSON tree. */
function selectionOf(tree: HTMLElement): Set<string> {
	if (!isMultiple(tree)) {
		const key = tree.getAttribute('data-antilia-tree-selected');
		return new Set(key === null ? [] : [key]);
	}
	try {
		const keys: unknown = JSON.parse(tree.getAttribute('data-antilia-tree-selection') ?? '[]');
		return new Set(Array.isArray(keys) ? keys.filter((key) => typeof key === 'string') : []);
	} catch {
		return new Set();
	}
}

/** Shows the nodes a JSON tree keeps selected so. */
function markSelected(tree: HTMLElement): void {
	const keys = selectionOf(tree);
	for (const item of Array.from(tree.querySelectorAll<HTMLLIElement>(ITEM))) {
		if (treeOf(item) !== tree || !item.hasAttribute('aria-selected')) {
			continue;
		}
		const selected = keys.has(item.getAttribute('data-key') ?? '');
		item.setAttribute('aria-selected', String(selected));
		item.classList.toggle('antilia-tree-item--selected', selected);
	}
}

/** Changes the nodes a JSON tree of several keeps selected, as the server does. */
function choose(tree: HTMLElement, item: HTMLLIElement, mode: Mode): void {
	const key = item.getAttribute('data-key') ?? '';
	let keys = selectionOf(tree);
	if (mode === 'toggle') {
		if (!keys.delete(key)) {
			keys.add(key);
		}
	} else if (mode === 'range') {
		const items = itemsOf(tree);
		const to = items.indexOf(item);
		const anchor = items.findIndex((each) => each.getAttribute('data-key') === tree.getAttribute('data-antilia-tree-anchor'));
		const from = anchor < 0 ? to : anchor;
		const range = items.slice(Math.min(from, to), Math.max(from, to) + 1).filter((each) => each.hasAttribute('aria-selected'));
		keys = new Set(range.map((each) => each.getAttribute('data-key') ?? ''));
	} else {
		keys = new Set([key]);
	}
	if (mode !== 'range') {
		tree.setAttribute('data-antilia-tree-anchor', key);
	}
	tree.setAttribute('data-antilia-tree-selection', JSON.stringify(Array.from(keys)));
}

function select(item: HTMLLIElement, mode: Mode = 'one'): void {
	const tree = treeOf(item);
	if (!tree || !item.hasAttribute('aria-selected')) {
		return;
	}
	if (isJson(tree)) {
		if (mode === 'one' && tree.hasAttribute('data-antilia-tree-open-on-select') && item.getAttribute('aria-expanded') === 'false') {
			toggle(item, true);
		}
		if (isMultiple(tree)) {
			choose(tree, item, mode);
		} else {
			tree.setAttribute('data-antilia-tree-selected', item.getAttribute('data-key') ?? '');
		}
		markSelected(tree);
	}
	send(item, 'select', mode === 'one' ? {} : { mode });
}

function prepare(tree: HTMLElement): void {
	const height = tree.getAttribute('data-antilia-height') ?? '';
	if (HEIGHT_PATTERN.test(height)) {
		tree.style.height = height;
	}
	for (const item of Array.from(tree.querySelectorAll<HTMLLIElement>(ITEM))) {
		if (treeOf(item) !== tree) {
			continue;
		}
		item.querySelector<HTMLElement>(':scope > .antilia-tree-row')?.style.setProperty('--antilia-tree-level', String(levelOf(item)));
		item.querySelectorAll<HTMLElement>(`:scope > .antilia-tree-row > :is(${LINKS})`).forEach((link) => {
			link.tabIndex = -1;
		});
		if (item.getAttribute('aria-selected') === 'true' && !tree.hasAttribute('data-antilia-tree-selected')) {
			tree.setAttribute('data-antilia-tree-selected', item.getAttribute('data-key') ?? '');
		}
	}
	const key = tree.id ? focused.get(tree.id) : undefined;
	if (key !== undefined) {
		focused.delete(tree.id);
		focus(itemsOf(tree).find((item) => item.getAttribute('data-key') === key));
	}
}

/**
 * Settles a node rendered again: one the server no longer shows leaves the tree, or, in a branch closed, the branch
 * forgets its children, which it reads again as it opens.
 */
function updated({ id }: { id: string }): void {
	const row = document.getElementById(id);
	const item = row?.closest<HTMLLIElement>(ITEM);
	const tree = item && treeOf(item);
	if (!row || !item || !tree || !row.hidden) {
		return;
	}
	let closed: HTMLLIElement | null = null;
	for (let parent = parentItem(item); parent; parent = parentItem(parent)) {
		if (parent.getAttribute('aria-expanded') === 'false') {
			closed = parent;
		}
	}
	if (closed) {
		groupOf(closed)?.remove();
		return;
	}
	const items = itemsOf(tree);
	const next = items.slice(items.indexOf(item)).find((each) => !item.contains(each)) ?? items[items.indexOf(item) - 1];
	const stop = item.tabIndex === 0 || item.querySelector('[tabindex="0"]') !== null;
	if (item.contains(document.activeElement)) {
		focus(next);
	} else if (stop && next) {
		next.tabIndex = 0;
	}
	item.remove();
}

function scan(root: ParentNode): void {
	const trees = Array.from(root.querySelectorAll<HTMLElement>(TREE));
	if (root instanceof HTMLElement && root.matches(TREE)) {
		trees.unshift(root);
	}
	trees.forEach(prepare);
}

/** Whether a click on `target` with Ctrl or Shift selects its node beside others, in place of what the browser does. */
function selectsSeveral(tree: HTMLElement, item: HTMLLIElement, target: Element): boolean {
	return isMultiple(tree) && item.hasAttribute('aria-selected') && !target.closest(`${ACTION}, ${TOGGLE}, ${OWN_CLICK}`);
}

/** Keeps a click with Shift from selecting the text between. */
function mousedown(event: MouseEvent): void {
	const target = event.target instanceof Element ? event.target : null;
	const item = target?.closest<HTMLLIElement>(ITEM);
	const tree = item && treeOf(item);
	if (event.shiftKey && target && item && tree && selectsSeveral(tree, item, target)) {
		event.preventDefault();
	}
}

function click(event: MouseEvent): void {
	const target = event.target instanceof Element ? event.target : null;
	const item = target?.closest<HTMLLIElement>(ITEM);
	const tree = item && treeOf(item);
	if (!target || !item || !tree || event.button !== 0) {
		return;
	}
	if (event.ctrlKey || event.metaKey || event.shiftKey) {
		if (selectsSeveral(tree, item, target)) {
			event.preventDefault();
			focus(item);
			select(item, event.shiftKey ? 'range' : 'toggle');
		}
		return;
	}
	const action = target.closest(ACTION);
	if (action && item.contains(action)) {
		event.preventDefault();
		send(item, 'action', { action: action.getAttribute('data-antilia-tree-action') ?? '' });
	} else if (target.closest(TOGGLE) && item.hasAttribute('aria-expanded')) {
		event.preventDefault();
		toggle(item);
	} else if (item.hasAttribute('aria-selected') && !target.closest(OWN_CLICK)) {
		event.preventDefault();
		select(item);
	} else if (item.hasAttribute('aria-expanded') && !target.closest(OWN_CLICK)) {
		event.preventDefault();
		toggle(item);
	}
}

function keydown(event: KeyboardEvent): void {
	const item = event.target instanceof HTMLLIElement && event.target.matches(ITEM) ? event.target : null;
	const tree = item && treeOf(item);
	if (!item || !tree || event.altKey) {
		return;
	}
	const several = isMultiple(tree);
	if ((event.ctrlKey || event.metaKey) && !(several && event.key === ' ')) {
		return;
	}
	const items = itemsOf(tree);
	const at = items.indexOf(item);
	const expanded = item.getAttribute('aria-expanded');
	let handled = true;
	switch (event.key) {
		case 'ArrowDown':
		case 'ArrowUp': {
			const next = items[event.key === 'ArrowDown' ? at + 1 : at - 1];
			focus(next);
			if (next && several && event.shiftKey) {
				select(next, 'range');
			}
			break;
		}
		case 'Home':
			focus(items[0]);
			break;
		case 'End':
			focus(items[items.length - 1]);
			break;
		case 'ArrowRight':
			if (expanded === 'false') {
				toggle(item, true);
			} else if (expanded === 'true' && items[at + 1] && parentItem(items[at + 1]) === item) {
				focus(items[at + 1]);
			}
			break;
		case 'ArrowLeft':
			if (expanded === 'true') {
				toggle(item, false);
			} else {
				focus(parentItem(item) ?? undefined);
			}
			break;
		case 'Enter':
		case ' ':
			if (item.hasAttribute('aria-selected')) {
				select(item, !several || event.key === 'Enter' ? 'one' : event.shiftKey ? 'range' : 'toggle');
			} else if (expanded !== null) {
				toggle(item);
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
	document.addEventListener('mousedown', mousedown);
	document.addEventListener('click', click);
	document.addEventListener('keydown', keydown);
	const bails = window.Bails;
	bails?.onNodeRemoving((element) => {
		const active = document.activeElement;
		const item = active instanceof HTMLLIElement && element.contains(active) ? active : null;
		const tree = item && treeOf(item);
		const key = item?.getAttribute('data-key');
		if (tree?.id && key != null) {
			focused.set(tree.id, key);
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
