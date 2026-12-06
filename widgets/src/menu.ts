/*
 * The menu of antilia-widgets in the browser (#229): Bails' own module, with no code of Advanced Widgets.
 *
 * The server writes the menu, `[data-antilia-menu]`, whole, in the markup Advanced Widgets' style sheets draw: its bar,
 * a `menubar` of items, each a link to a page, the link of an event of the menu, or the item of a submenu, which is a
 * `menu` next to its item, `hidden` until it opens. It writes the roles and the states too: `aria-haspopup`,
 * `aria-controls` and `aria-expanded` on the item of a submenu, `aria-current` on the item of the page shown, and the
 * one item of the bar that takes the focus with Tab. A menu whose submenus open in place has those holding the current
 * item written open. Without this module the bar's links are followed, and its events sent as plain requests.
 *
 * This module does what only the browser can:
 *
 * - a click on the item of a submenu opens it, and another closes it; an item chosen, a click outside the menu, the
 *   focus leaving it, and Tab close the submenus that pop up. A menu that says so (`data-open-on-hover`) opens the
 *   submenus of its bar as the pointer rests on their items; those of submenus always do;
 * - the keys of the WAI-ARIA menu bar: the arrows of the bar's orientation move along it, the others open a submenu at
 *   its first or its last item, and move up and down in it, into the submenu beside an item and out of it; Home and End
 *   go to the first and the last item, a letter to the next item whose label starts with it, Escape closes a submenu,
 *   and Enter and Space choose an item. A menu whose submenus open in place is walked as a tree: up and down through
 *   the items shown, across to open and close a submenu;
 * - a submenu that pops up is placed below its item on a bar along the top, else beside it, on the side with room,
 *   inside the window, as the page scrolls and the window changes size;
 * - an update of the menu, which writes it as the server renders it, keeps the submenus the user opened or closed, and
 *   the item of the bar that takes the focus with Tab.
 *
 * It writes no markup and no text: it sets attributes of the server's elements, and the position of a submenu with the
 * style sheet's custom properties, through the CSSOM. The events of the items are the client's, as any link's.
 */

/** The attribute of the menu's element. */
const HOST = 'data-antilia-menu';

/** The attribute of a menu whose bar opens its submenus as the pointer rests on their items. */
const HOVER = 'data-open-on-hover';

/** The classes of the parts this module reads, Advanced Widgets' own. */
const BAR = 'antilia-menu-list';
const INLINE = 'antilia-menu-inline';
const LABEL = 'antilia-menu-label';

/** The selector of the items of a list, among its children. */
const ITEM = ':scope > li:not([hidden]) > [role="menuitem"]';

/** The custom properties that place a submenu, as its style sheet reads them. */
const MENU_X = '--antilia-menu-x';
const MENU_Y = '--antilia-menu-y';
const MENU_MAX_HEIGHT = '--antilia-menu-max-height';

/** The pixels a submenu keeps from the edges of the window. */
const MARGIN = 8;

/** How long the pointer rests on an item before its submenu opens, in milliseconds. */
const REST = 150;

/** How long the pointer is away from a menu that opens on hover before its submenus close, in milliseconds. */
const AWAY = 400;

/**
 * How long after the pointer opened a submenu of the bar a click on its item leaves it open, in milliseconds: the click
 * of a user who did not wait for it.
 */
const GRACE = 600;

/** What this module keeps of a menu between the server's renders. */
interface Memory {
	/** The submenus that pop up which are open, by their ids. */
	popups: Set<string>;
	/** The submenus that open in place which the user opened, `true`, or closed, `false`, by their ids. */
	inPlace: Map<string, boolean>;
	/** The id of the item of the bar that takes the focus with Tab, once the focus was in the menu. */
	roving: string | null;
	/** When the pointer opened a submenu, by its id. */
	hovered: Map<string, number>;
	/** The timer of the pointer resting on an item, and of it being away from the menu. */
	resting: number;
	away: number;
	/** Watches the menu for the updates that write it again. */
	observer: MutationObserver | null;
}

/** The menus started, by their elements. */
const memories = new WeakMap<HTMLElement, Memory>();

/** The menus with a submenu that pops up open, which follow the window's scroll and size. */
const following = new Set<HTMLElement>();
let frame = 0;

/** The menu that `node` is in. */
function rootOf(node: EventTarget | null): HTMLElement | null {
	return node instanceof Element ? node.closest<HTMLElement>(`[${HOST}]`) : null;
}

/** The memory of `root`, which starts it if it was not. */
function memoryOf(root: HTMLElement): Memory {
	let memory = memories.get(root);
	if (!memory) {
		memory = {
			popups: new Set(),
			inPlace: new Map(),
			roving: null,
			hovered: new Map(),
			resting: 0,
			away: 0,
			observer: null
		};
		memories.set(root, memory);
	}
	return memory;
}

/** The bar of `root`. */
function barOf(root: HTMLElement): HTMLElement | null {
	return root.querySelector<HTMLElement>(`:scope > .${BAR}`);
}

/** Whether the submenus of `root` open in place. */
function inline(root: HTMLElement): boolean {
	return root.classList.contains(INLINE);
}

/** Whether the bar of `root` lays its items along the top. */
function horizontal(root: HTMLElement): boolean {
	return barOf(root)?.getAttribute('aria-orientation') !== 'vertical';
}

/** The items of `list`, a bar or a submenu, in their order. */
function itemsOf(list: Element | null): HTMLElement[] {
	return list ? Array.from(list.querySelectorAll<HTMLElement>(ITEM)) : [];
}

/** The list that holds `link`: its bar or its submenu. */
function listOf(link: HTMLElement): HTMLElement | null {
	return link.parentElement?.parentElement ?? null;
}

/** Whether `link` is an item of the bar. */
function onBar(link: HTMLElement): boolean {
	return listOf(link)?.classList.contains(BAR) === true;
}

/** The submenu of `link`, if it has one, in `root`. */
function submenuOf(root: HTMLElement, link: HTMLElement): HTMLElement | null {
	const id = link.getAttribute('aria-controls');
	const submenu = id ? document.getElementById(id) : null;
	return submenu && root.contains(submenu) && submenu.parentElement === link.parentElement ? submenu : null;
}

/** The item of `root` whose submenu is `list`, which names it back; none for the bar. */
function triggerOf(root: HTMLElement, list: HTMLElement | null): HTMLElement | null {
	const id = list?.getAttribute('aria-labelledby');
	const trigger = id ? document.getElementById(id) : null;
	return trigger && root.contains(trigger) && trigger.getAttribute('aria-controls') === list?.id ? trigger : null;
}

/** The item of the bar that holds `link`: the link itself on the bar, else the one whose submenus hold it. */
function barItemOf(root: HTMLElement, link: HTMLElement): HTMLElement {
	let item = link;
	while (!onBar(item)) {
		const trigger = triggerOf(root, listOf(item));
		if (!trigger) {
			break;
		}
		item = trigger;
	}
	return item;
}

/** Whether the submenu of `link` is open. */
function expanded(link: HTMLElement): boolean {
	return link.getAttribute('aria-expanded') === 'true';
}

/** Whether the user may not choose `link`. */
function disabled(link: HTMLElement): boolean {
	return link.getAttribute('aria-disabled') === 'true';
}

/** The item of the menu `root` that `target` is in. */
function itemOf(root: HTMLElement, target: EventTarget | null): HTMLElement | null {
	const link = target instanceof Element ? target.closest<HTMLElement>('[role="menuitem"]') : null;
	return link && rootOf(link) === root ? link : null;
}

/** Whether the reading direction at `element` goes from right to left. */
function rtl(element: Element): boolean {
	return getComputedStyle(element).direction === 'rtl';
}

/** Whether a submenu of the bar of `root` pops up open. */
function anyOpen(root: HTMLElement): boolean {
	return !inline(root) && itemsOf(barOf(root)).some(expanded);
}

/**
 * Opens the submenu of `link`, in `root`, closing those of the other items of its list when they pop up, and focuses
 * its item `focus`, if any.
 */
function open(root: HTMLElement, link: HTMLElement, focus: 'first' | 'last' | null = null): void {
	const submenu = submenuOf(root, link);
	if (!submenu || disabled(link)) {
		return;
	}
	const memory = memoryOf(root);
	if (!inline(root)) {
		for (const other of itemsOf(listOf(link))) {
			if (other !== link) {
				close(root, other);
			}
		}
	}
	if (!expanded(link)) {
		link.setAttribute('aria-expanded', 'true');
		submenu.hidden = false;
		memory.hovered.delete(submenu.id);
		if (inline(root)) {
			memory.inPlace.set(submenu.id, true);
		} else {
			memory.popups.add(submenu.id);
			place(root, submenu);
			follow(root, true);
		}
	}
	const items = itemsOf(submenu);
	const target = focus === 'first' ? items[0] : focus === 'last' ? items.at(-1) : undefined;
	target?.focus();
}

/** Closes the submenu of `link`, in `root`, and those open in it. */
function close(root: HTMLElement, link: HTMLElement): void {
	const submenu = submenuOf(root, link);
	if (!submenu || !expanded(link)) {
		return;
	}
	for (const inner of itemsOf(submenu)) {
		close(root, inner);
	}
	const memory = memoryOf(root);
	link.setAttribute('aria-expanded', 'false');
	submenu.hidden = true;
	memory.popups.delete(submenu.id);
	if (inline(root)) {
		memory.inPlace.set(submenu.id, false);
	} else if (memory.popups.size === 0) {
		follow(root, false);
	}
}

/** Closes the submenus of `root` that pop up; those that open in place stay. The focus in one goes back to the bar. */
function closeAll(root: HTMLElement): void {
	const memory = memoryOf(root);
	clearTimeout(memory.resting);
	clearTimeout(memory.away);
	if (inline(root)) {
		return;
	}
	const items = itemsOf(barOf(root));
	const openItem = items.find(expanded);
	if (!openItem) {
		return;
	}
	const inside = submenuOf(root, openItem)?.contains(document.activeElement) === true;
	for (const link of items) {
		close(root, link);
	}
	if (inside) {
		openItem.focus({ preventScroll: true });
	}
}

/**
 * Places `submenu`, in `root`: below its item on a bar along the top, its start under the item's start, or above it
 * when it fits there and not below; else beside its item, after it in the reading direction or before it when only that
 * fits, its first item level with it. Always inside the window, and as high as the window at most.
 */
function place(root: HTMLElement, submenu: HTMLElement): void {
	const link = triggerOf(root, submenu);
	if (!link) {
		return;
	}
	const style = submenu.style;
	const width = document.documentElement.clientWidth || window.innerWidth;
	const height = window.innerHeight;
	// Measured at the corner of the window, where it has all the room there is.
	style.setProperty(MENU_MAX_HEIGHT, `${Math.max(0, height - 2 * MARGIN)}px`);
	style.setProperty(MENU_X, '0px');
	style.setProperty(MENU_Y, '0px');
	const size = { width: submenu.offsetWidth, height: submenu.offsetHeight };
	const at = link.getBoundingClientRect();
	const backwards = rtl(link);
	let x: number;
	let y: number;
	if (onBar(link) && horizontal(root)) {
		x = backwards ? at.right - size.width : at.left;
		if (!backwards && x + size.width > width - MARGIN) {
			x = at.right - size.width;
		} else if (backwards && x < MARGIN) {
			x = at.left;
		}
		y = at.bottom;
		if (y + size.height > height - MARGIN && at.top - size.height >= MARGIN) {
			y = at.top - size.height;
		}
	} else {
		const after = backwards ? at.left - size.width : at.right;
		const before = backwards ? at.right : at.left - size.width;
		const fits = (left: number) => left >= MARGIN && left + size.width <= width - MARGIN;
		x = fits(after) || !fits(before) ? after : before;
		y = at.top - (parseFloat(getComputedStyle(submenu).paddingTop) || 0);
	}
	x = Math.min(Math.max(x, MARGIN), Math.max(MARGIN, width - MARGIN - size.width));
	y = Math.min(Math.max(y, MARGIN), Math.max(MARGIN, height - MARGIN - size.height));
	style.setProperty(MENU_X, `${Math.round(x)}px`);
	style.setProperty(MENU_Y, `${Math.round(y)}px`);
	// Inside an element that places it other than the window, as a transformed one, it lands off by as much.
	const landed = submenu.getBoundingClientRect();
	const dx = landed.left - Math.round(x);
	const dy = landed.top - Math.round(y);
	if (size.width > 0 && (Math.abs(dx) >= 1 || Math.abs(dy) >= 1)) {
		style.setProperty(MENU_X, `${Math.round(x - dx)}px`);
		style.setProperty(MENU_Y, `${Math.round(y - dy)}px`);
	}
}

/** Places the open submenus of `root` that pop up again, the outer ones first. */
function placeAll(root: HTMLElement): void {
	for (const submenu of root.querySelectorAll<HTMLElement>('[role="menu"]')) {
		if (!submenu.hidden) {
			place(root, submenu);
		}
	}
}

/** Makes `root` follow the window's scroll and size while a submenu of it pops up, or stop. */
function follow(root: HTMLElement, on: boolean): void {
	if (on) {
		following.add(root);
	} else {
		following.delete(root);
	}
}

/** Places the submenus that pop up again at the next frame, once for many scrolls. */
function replace(event: Event): void {
	if (following.size === 0) {
		return;
	}
	// A submenu taller than the window scrolls its items: that moves nothing.
	if (event.target instanceof Element && event.target.closest(`[${HOST}] [role="menu"]`)) {
		return;
	}
	cancelAnimationFrame(frame);
	frame = requestAnimationFrame(() => {
		for (const root of Array.from(following)) {
			if (root.isConnected) {
				placeAll(root);
			} else {
				following.delete(root);
			}
		}
	});
}

/** Focuses `link`, an item of `root`; on the bar, while a submenu of it is open, opens the item's instead. */
function moveTo(root: HTMLElement, link: HTMLElement | undefined): void {
	if (!link) {
		return;
	}
	if (onBar(link) && anyOpen(root)) {
		if (submenuOf(root, link) && !disabled(link)) {
			open(root, link);
		} else {
			closeAll(root);
		}
	}
	link.focus();
}

/** Goes from an item of a submenu of `root` to the next or the previous item of its bar, opening its submenu. */
function alongBar(root: HTMLElement, link: HTMLElement, step: 1 | -1): void {
	const items = itemsOf(barOf(root));
	const at = items.indexOf(barItemOf(root, link));
	const next = items[(at + step + items.length) % items.length];
	if (!next) {
		return;
	}
	closeAll(root);
	next.focus();
	open(root, next, 'first');
}

/** The text of the label of `link`. */
function labelOf(link: HTMLElement): string {
	return (link.querySelector(`.${LABEL}`)?.textContent ?? link.textContent ?? '').trim();
}

/**
 * The next item of `items` after the one at `at` whose label starts with the letter `key`, round to the start; none
 * for a key that is not a letter.
 */
function typed(key: string, items: HTMLElement[], at: number): HTMLElement | undefined {
	if ([...key].length !== 1 || key.trim() === '') {
		return undefined;
	}
	const letter = key.toLocaleLowerCase();
	for (let step = 1; step <= items.length; step++) {
		const item = items[(at + step) % items.length];
		if (item && labelOf(item).toLocaleLowerCase().startsWith(letter)) {
			return item;
		}
	}
	return undefined;
}

/** Takes `key` on `link`, an item of `root`, whose submenus pop up: whether the menu took it. */
function popupKey(root: HTMLElement, link: HTMLElement, key: string): boolean {
	const list = listOf(link);
	const items = itemsOf(list);
	const at = items.indexOf(link);
	const bar = onBar(link);
	const along = horizontal(root);
	const across = bar && along;
	// The arrows across the page, the way of reading, after and before.
	const after = rtl(link) ? 'ArrowLeft' : 'ArrowRight';
	const before = rtl(link) ? 'ArrowRight' : 'ArrowLeft';
	const submenu = submenuOf(root, link);
	switch (key) {
		case across ? after : 'ArrowDown':
			moveTo(root, items[(at + 1) % items.length]);
			return true;
		case across ? before : 'ArrowUp':
			moveTo(root, items[(at - 1 + items.length) % items.length]);
			return true;
		case 'Home':
			moveTo(root, items[0]);
			return true;
		case 'End':
			moveTo(root, items.at(-1));
			return true;
		case across ? 'ArrowDown' : after:
			if (submenu) {
				open(root, link, 'first');
			} else if (!bar && along) {
				alongBar(root, link, 1);
			}
			return true;
		case across ? 'ArrowUp' : before: {
			if (across) {
				if (submenu) {
					open(root, link, 'last');
				}
				return true;
			}
			const parent = triggerOf(root, list);
			if (parent && onBar(parent) && along) {
				alongBar(root, link, -1);
			} else if (parent) {
				close(root, parent);
				parent.focus();
			}
			return true;
		}
		case 'Escape': {
			const parent = bar ? (submenu && expanded(link) ? link : null) : triggerOf(root, list);
			if (!parent) {
				return false;
			}
			close(root, parent);
			parent.focus();
			return true;
		}
		default: {
			const found = typed(key, items, at);
			moveTo(root, found);
			return found !== undefined;
		}
	}
}

/** The items of `list` shown, and those of the submenus open in it, from top to bottom. */
function shownIn(root: HTMLElement, list: Element | null): HTMLElement[] {
	const shown: HTMLElement[] = [];
	for (const link of itemsOf(list)) {
		shown.push(link);
		const submenu = submenuOf(root, link);
		if (submenu && !submenu.hidden) {
			shown.push(...shownIn(root, submenu));
		}
	}
	return shown;
}

/** Takes `key` on `link`, an item of `root`, whose submenus open in place, as a tree: whether the menu took it. */
function inlineKey(root: HTMLElement, link: HTMLElement, key: string): boolean {
	const shown = shownIn(root, barOf(root));
	const at = shown.indexOf(link);
	const submenu = submenuOf(root, link);
	const after = rtl(link) ? 'ArrowLeft' : 'ArrowRight';
	const before = rtl(link) ? 'ArrowRight' : 'ArrowLeft';
	switch (key) {
		case 'ArrowDown':
			shown[Math.min(at + 1, shown.length - 1)]?.focus();
			return true;
		case 'ArrowUp':
			shown[Math.max(at - 1, 0)]?.focus();
			return true;
		case 'Home':
			shown[0]?.focus();
			return true;
		case 'End':
			shown.at(-1)?.focus();
			return true;
		case after:
			if (submenu && !expanded(link)) {
				open(root, link);
			} else if (submenu) {
				itemsOf(submenu)[0]?.focus();
			}
			return true;
		case before:
			if (submenu && expanded(link)) {
				close(root, link);
			} else if (!onBar(link)) {
				triggerOf(root, listOf(link))?.focus();
			}
			return true;
		default: {
			const found = typed(key, shown, at);
			found?.focus();
			return found !== undefined;
		}
	}
}

/** Makes `link`, an item of `root`, the item of its bar that takes the focus with Tab. */
function rove(root: HTMLElement, link: HTMLElement): void {
	const roving = barItemOf(root, link);
	for (const item of itemsOf(barOf(root))) {
		item.tabIndex = item === roving ? 0 : -1;
	}
	memoryOf(root).roving = roving.id || null;
}

/** Sets a timer of `root` that waits for the pointer to rest on an item. */
function wait(root: HTMLElement, action: () => void, delay: number): void {
	const memory = memoryOf(root);
	clearTimeout(memory.resting);
	memory.resting = window.setTimeout(action, delay);
}

/** The pointer rests on `link`, an item of `root`: its submenu opens, those of the other items close. */
function rest(root: HTMLElement, link: HTMLElement): void {
	if (!link.isConnected) {
		return;
	}
	const bar = onBar(link);
	// The focus follows the pointer in a submenu when it is in the menu already, so the keys go on from there.
	if (!bar && root.contains(document.activeElement)) {
		link.focus({ preventScroll: true });
	}
	const submenu = submenuOf(root, link);
	if (submenu && !disabled(link)) {
		if (!expanded(link)) {
			open(root, link);
			memoryOf(root).hovered.set(submenu.id, Date.now());
		}
	} else if (bar) {
		closeAll(root);
	} else {
		for (const other of itemsOf(listOf(link))) {
			if (other !== link) {
				close(root, other);
			}
		}
	}
}

/** Sets attribute `name` of `element` to `value`, unless it has it already. */
function set(element: Element, name: string, value: string): void {
	if (element.getAttribute(name) !== value) {
		element.setAttribute(name, value);
	}
}

/** Shows `submenu`, the submenu of `link`, or hides it, unless it is so already. */
function show(link: HTMLElement, submenu: HTMLElement, open: boolean): void {
	set(link, 'aria-expanded', String(open));
	if ((submenu.hidden !== false) === open) {
		submenu.hidden = !open;
	}
}

/**
 * Brings `root` back to what this module keeps of it, after an update wrote it again as the server renders it, or after
 * the module changed it itself, which changes nothing then: the submenus the user opened or closed are so again, and
 * the item of the bar that took the focus with Tab takes it still.
 */
function restore(root: HTMLElement): void {
	if (!root.isConnected) {
		return;
	}
	const memory = memoryOf(root);
	// The submenu `id` of `root` and its item.
	const found = (id: string): [HTMLElement, HTMLElement] | null => {
		const submenu = document.getElementById(id);
		const link = submenu && root.contains(submenu) ? triggerOf(root, submenu) : null;
		return submenu && link && submenuOf(root, link) === submenu ? [submenu, link] : null;
	};
	if (inline(root)) {
		for (const [id, opened] of memory.inPlace) {
			const parts = found(id);
			if (parts) {
				show(parts[1], parts[0], opened && !disabled(parts[1]));
			} else {
				memory.inPlace.delete(id);
			}
		}
	} else {
		let placed = false;
		// The outer ones first, as they opened: a submenu stays open only in one that is.
		for (const id of Array.from(memory.popups)) {
			const parts = found(id);
			const list = parts && listOf(parts[1]);
			if (!parts || !list || disabled(parts[1]) || (!onBar(parts[1]) && list.hidden)) {
				memory.popups.delete(id);
				continue;
			}
			placed ||= parts[0].hidden !== false;
			show(parts[1], parts[0], true);
		}
		if (memory.popups.size === 0) {
			follow(root, false);
		} else if (placed) {
			placeAll(root);
		}
	}
	const roving = memory.roving ? document.getElementById(memory.roving) : null;
	const items = itemsOf(barOf(root));
	if (roving && items.includes(roving)) {
		for (const item of items) {
			set(item, 'tabindex', item === roving ? '0' : '-1');
		}
	}
	// What it changed is its own.
	memory.observer?.takeRecords();
}

/** Starts the menu `root`: watches it for the updates that write it again. */
function start(root: HTMLElement): void {
	const memory = memoryOf(root);
	if (memory.observer) {
		return;
	}
	memory.observer = new MutationObserver(() => restore(root));
	memory.observer.observe(root, {
		subtree: true,
		childList: true,
		attributes: true,
		attributeFilter: ['hidden', 'aria-expanded', 'tabindex', 'aria-disabled']
	});
}

/** Stops the menu `root`, which an update takes out of the page. */
function stop(root: HTMLElement): void {
	const memory = memories.get(root);
	if (!memory) {
		return;
	}
	clearTimeout(memory.resting);
	clearTimeout(memory.away);
	memory.observer?.disconnect();
	memories.delete(root);
	following.delete(root);
}

/** Starts the menus in `element`, or around it, which an update put into the page. */
function added(element: Element): void {
	const around = rootOf(element);
	if (around) {
		start(around);
	}
	for (const root of element.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
		start(root);
	}
}

/** Stops the menus in `element`, which an update takes out of the page. */
function removing(element: Element): void {
	const roots = element.hasAttribute(HOST)
		? [element as HTMLElement]
		: Array.from(element.querySelectorAll<HTMLElement>(`[${HOST}]`));
	roots.forEach(stop);
}

document.addEventListener('click', (event) => {
	const root = rootOf(event.target);
	const link = root && itemOf(root, event.target);
	if (!root || !link) {
		return;
	}
	if (disabled(link)) {
		event.preventDefault();
		return;
	}
	const memory = memoryOf(root);
	// A click comes before the pointer resting on the item would have done anything.
	clearTimeout(memory.resting);
	const submenu = submenuOf(root, link);
	if (!submenu) {
		// An item chosen: the submenus that pop up close, and the client or the browser takes the click.
		closeAll(root);
		return;
	}
	event.preventDefault();
	if (!expanded(link)) {
		// A click of the keys goes into a submenu that pops up, at its first item.
		open(root, link, event.detail === 0 && !inline(root) ? 'first' : null);
		return;
	}
	const hovered = memory.hovered.get(submenu.id);
	memory.hovered.delete(submenu.id);
	if (hovered === undefined || Date.now() - hovered > GRACE) {
		close(root, link);
	}
});

document.addEventListener('keydown', (event) => {
	const root = rootOf(event.target);
	const link = root && itemOf(root, event.target);
	if (!root || !link || event.target !== link || event.defaultPrevented) {
		return;
	}
	if (event.altKey || event.ctrlKey || event.metaKey) {
		return;
	}
	if (event.key === 'Tab') {
		// The focus goes on from the menu: the submenus that pop up close.
		closeAll(root);
		return;
	}
	if (event.key === 'Enter' || event.key === ' ') {
		// A link with an address follows it on Enter; the others are clicked, as a button is.
		if (event.key === ' ' || !link.hasAttribute('href')) {
			event.preventDefault();
			link.click();
		}
		return;
	}
	if (inline(root) ? inlineKey(root, link, event.key) : popupKey(root, link, event.key)) {
		event.preventDefault();
		event.stopPropagation();
	}
});

document.addEventListener('focusin', (event) => {
	const root = rootOf(event.target);
	const link = root && itemOf(root, event.target);
	if (root && link) {
		rove(root, link);
	}
});

document.addEventListener('focusout', (event) => {
	const root = rootOf(event.target);
	const next = event.relatedTarget;
	if (root && next instanceof Node && !root.contains(next)) {
		closeAll(root);
	}
});

document.addEventListener(
	'pointerdown',
	(event) => {
		for (const root of Array.from(following)) {
			if (!(event.target instanceof Node && root.contains(event.target))) {
				closeAll(root);
			}
		}
	},
	true
);

document.addEventListener('pointerover', (event) => {
	const root = rootOf(event.target);
	if (!root || event.pointerType !== 'mouse') {
		return;
	}
	const memory = memoryOf(root);
	clearTimeout(memory.away);
	const link = itemOf(root, event.target);
	if (!link || inline(root) || (event.relatedTarget instanceof Node && link.contains(event.relatedTarget))) {
		return;
	}
	if (!onBar(link)) {
		wait(root, () => rest(root, link), REST);
		return;
	}
	const armed = anyOpen(root);
	if (armed || root.hasAttribute(HOVER)) {
		wait(root, () => rest(root, link), armed ? 0 : REST);
	} else {
		clearTimeout(memory.resting);
	}
});

document.addEventListener('pointerout', (event) => {
	const root = rootOf(event.target);
	const next = event.relatedTarget;
	if (!root || event.pointerType !== 'mouse' || (next instanceof Node && root.contains(next))) {
		return;
	}
	// The pointer left the menu.
	const memory = memoryOf(root);
	clearTimeout(memory.resting);
	if (root.hasAttribute(HOVER) && !inline(root)) {
		clearTimeout(memory.away);
		memory.away = window.setTimeout(() => closeAll(root), AWAY);
	}
});

// A submenu that pops up stays by its item as the page scrolls and the window changes size.
window.addEventListener('scroll', replace, true);
window.addEventListener('resize', replace);

// The client is loaded before the widgets' modules; without it, the menus still open and close.
const client = window.Bails;
if (client) {
	client.onNodeAdded(added);
	client.onNodeRemoving(removing);
}
for (const root of document.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
	start(root);
}
