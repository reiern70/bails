/*
 * The tabs of antilia-widgets in the browser (#229): Bails' own module, with no code of Advanced Widgets.
 *
 * The server writes the tabs, `[data-antilia-tabs]`, in the markup Advanced Widgets' style sheets draw: their list of
 * tabs, each a link to the page at it; at the end of the list, the menu of all tabs, `hidden`, whose entries are links
 * to the same pages; and their panels, the panel of each tab not chosen `hidden`, and a lazy tab's not chosen empty,
 * marked `data-load`. Without this module the links are followed, and the page loads at the tab.
 *
 * This module does what only the browser can:
 *
 * - a click on a tab, or on its entry in the menu, shows its panel at once and sends the tabs' event `select`, with the
 *   tab and the tab shown before; a lazy tab's panel is `aria-busy` until the answer brings it. A select the server
 *   refuses, as a tab it no longer shows, chooses the tab shown before again, which the focus goes back to when it was
 *   on the tab refused;
 * - the arrow keys of the tabs' orientation, Home and End, move between the tabs and choose the tab the focus goes to;
 * - the button of the menu shows while the tabs overflow their list; it opens the menu, whose entries the arrow keys,
 *   Home and End move between, and which Escape, a click outside it, a scroll or a resize close.
 *
 * It writes no markup and no text: it sets attributes and classes of the server's elements, and the position of the
 * menu with the style sheets' custom properties. Tabs without the event, disabled, keep their links, as without it.
 */

/** The attribute of the tabs' element. */
const HOST = 'data-antilia-tabs';

/** The tabs' event, and the attribute of its URL. */
const SELECT = 'select';
const EVENT = 'data-bails-on-select';

/** The classes of the parts this module reads, Advanced Widgets' own. */
const LIST = 'antilia-tabs-list';
const TAB = 'antilia-tab';
const BUTTON = 'antilia-tab-button';
const PANELS = 'antilia-tabs-panels';
const PANEL = 'antilia-tabs-panel';
const OVERFLOW = 'antilia-tabs-overflow';
const OVERFLOW_BUTTON = 'antilia-tabs-overflow-button';
const SUBMENU = 'antilia-menu-submenu';
const ENTRY = 'antilia-menu-submenu-link';

/** The attribute of the menu whose value is the classes of its current entry, in the tabs' look. */
const CURRENT_CLASSES = 'data-current-classes';

/** The attribute of a lazy tab's panel that waits for its content. */
const LOAD = 'data-load';

/** The custom properties that place the menu, as its style sheet reads them. */
const MENU_X = '--antilia-menu-x';
const MENU_Y = '--antilia-menu-y';
const MENU_MAX_HEIGHT = '--antilia-menu-max-height';

/** The pixels the menu keeps from the edges of the window. */
const MARGIN = 4;

/** An Ajax call, as the client's topics give it: its event, its element and its fields. */
interface Call {
	e: string;
	element: Element;
	ep: Array<{ name: string; value: unknown }>;
}

/** What this module keeps of tabs while their selects are on their way. */
interface Choosing {
	/** The selects sent and not done yet. */
	pending: number;
	/** The tab to choose again when the selects end refused: the server's last. */
	back: string;
	/** Whether a select was refused since the selects began. */
	refused: boolean;
}

/** The tabs whose selects are on their way, by their elements. */
const choosing = new WeakMap<Element, Choosing>();

/** The selects the server took. */
const taken = new WeakSet<object>();

/** The menu open, and its tabs; one at a time. */
let open: { root: HTMLElement; menu: HTMLElement } | null = null;

/** The tabs whose overflow is looked at again at the next frame. */
const looked = new Set<HTMLElement>();
let looking = false;

/** The tabs that `node` is in. */
function rootOf(node: EventTarget | null): HTMLElement | null {
	return node instanceof Element ? node.closest<HTMLElement>(`[${HOST}]`) : null;
}

/** The list of tabs of `root`. */
function listOf(root: HTMLElement): HTMLElement | null {
	return root.querySelector<HTMLElement>(`:scope > .${LIST}`);
}

/** The links of the tabs of `root`, in their order. */
function linksOf(root: HTMLElement): HTMLAnchorElement[] {
	return Array.from(root.querySelectorAll<HTMLAnchorElement>(`:scope > .${LIST} > .${TAB} > a.${BUTTON}`));
}

/** The key of the tab whose link is `link`. */
function keyOf(link: Element): string {
	return link.parentElement?.getAttribute('data-tab') ?? '';
}

/** The link of tab `key` of `root`. */
function linkOf(root: HTMLElement, key: string): HTMLAnchorElement | undefined {
	return linksOf(root).find((link) => keyOf(link) === key);
}

/** The key of the tab `root` shows. */
function shownOf(root: HTMLElement): string {
	const link = linksOf(root).find((each) => each.getAttribute('aria-selected') === 'true');
	return link ? keyOf(link) : '';
}

/** The panels of `root`. */
function panelsOf(root: HTMLElement): HTMLElement[] {
	return Array.from(root.querySelectorAll<HTMLElement>(`:scope > .${PANELS} > .${PANEL}`));
}

/** The menu of all tabs of `root`, its button and its entries. */
function menuOf(root: HTMLElement): { container: HTMLElement; button: HTMLButtonElement; menu: HTMLElement } | null {
	const container = root.querySelector<HTMLElement>(`:scope > .${LIST} > .${OVERFLOW}`);
	const button = container?.querySelector<HTMLButtonElement>(`.${OVERFLOW_BUTTON}`);
	const menu = container?.querySelector<HTMLElement>(`.${SUBMENU}`);
	return container && button && menu ? { container, button, menu } : null;
}

/** The entries of `menu`. */
function entriesOf(menu: HTMLElement): HTMLAnchorElement[] {
	return Array.from(menu.querySelectorAll<HTMLAnchorElement>(`a.${ENTRY}`));
}

/** Whether `root` lays its tabs down the side. */
function vertical(root: HTMLElement): boolean {
	return listOf(root)?.getAttribute('aria-orientation') === 'vertical';
}

/** Shows tab `key` of `root`: its link chosen and focusable, its panel shown, the others hidden, its entry current. */
function show(root: HTMLElement, key: string): void {
	for (const link of linksOf(root)) {
		const chosen = keyOf(link) === key;
		link.setAttribute('aria-selected', String(chosen));
		link.tabIndex = chosen ? 0 : -1;
		link.parentElement?.toggleAttribute('data-selected', chosen);
		const panel = document.getElementById(link.getAttribute('aria-controls') ?? '');
		if (panel) {
			panel.hidden = !chosen;
		}
	}
	const parts = menuOf(root);
	if (parts) {
		const current = (parts.container.getAttribute(CURRENT_CLASSES) ?? '').split(/\s+/).filter(Boolean);
		for (const entry of entriesOf(parts.menu)) {
			const chosen = entry.getAttribute('data-tab') === key;
			for (const name of current) {
				entry.classList.toggle(name, chosen);
			}
			if (chosen) {
				entry.setAttribute('aria-current', 'true');
			} else {
				entry.removeAttribute('aria-current');
			}
		}
	}
}

/** Scrolls the list of `root` so that `link`'s tab shows, clear of the menu's button at its end. */
function reveal(root: HTMLElement, link: HTMLElement): void {
	const list = listOf(root);
	const tab = link.parentElement;
	if (!list || !tab) {
		return;
	}
	const container = menuOf(root)?.container;
	const end = container && !container.hidden ? container.getBoundingClientRect() : null;
	const box = list.getBoundingClientRect();
	const at = tab.getBoundingClientRect();
	if (vertical(root)) {
		const bottom = end ? end.top : box.bottom;
		if (at.top < box.top) {
			list.scrollTop -= box.top - at.top;
		} else if (at.bottom > bottom) {
			list.scrollTop += at.bottom - bottom;
		}
	} else if (getComputedStyle(list).direction === 'rtl') {
		const left = end ? end.right : box.left;
		if (at.right > box.right) {
			list.scrollLeft += at.right - box.right;
		} else if (at.left < left) {
			list.scrollLeft -= left - at.left;
		}
	} else {
		const right = end ? end.left : box.right;
		if (at.left < box.left) {
			list.scrollLeft -= box.left - at.left;
		} else if (at.right > right) {
			list.scrollLeft += at.right - right;
		}
	}
}

/**
 * Chooses tab `key` of `root`: shows it at once and sends the select, which the server may refuse. The focus goes to
 * its link when `focus`.
 */
function choose(root: HTMLElement, key: string, focus: boolean): void {
	const link = linkOf(root, key);
	if (!link) {
		return;
	}
	const from = shownOf(root);
	if (focus) {
		link.focus({ preventScroll: true });
	}
	reveal(root, link);
	if (key === from) {
		return;
	}
	show(root, key);
	const panel = document.getElementById(link.getAttribute('aria-controls') ?? '');
	if (panel?.hasAttribute(LOAD)) {
		panel.setAttribute('aria-busy', 'true');
	}
	const state = choosing.get(root) ?? { pending: 0, back: from, refused: false };
	if (state.pending === 0) {
		state.back = from;
		state.refused = false;
	}
	state.pending += 1;
	choosing.set(root, state);
	if (!window.Bails?.fire(root, SELECT, { tab: key, from })) {
		state.pending -= 1;
		state.refused = true;
		settle(root, state);
	}
}

/** Once no select of `root` is on its way, chooses the server's last tab again when one was refused. */
function settle(root: HTMLElement, state: Choosing): void {
	if (state.pending > 0 || !state.refused) {
		return;
	}
	state.refused = false;
	const refused = linksOf(root).find((link) => link === document.activeElement);
	const menu = menuOf(root);
	const inMenu = menu !== null && menu.container.contains(document.activeElement);
	show(root, state.back);
	for (const panel of panelsOf(root)) {
		panel.removeAttribute('aria-busy');
	}
	const back = linkOf(root, state.back);
	if (back) {
		if (refused || inMenu) {
			back.focus({ preventScroll: true });
		}
		reveal(root, back);
	}
}

/** The field `name` of `call`. */
function field(call: Call, name: string): string {
	const found = call.ep.find((each) => each.name === name);
	return found === undefined ? '' : String(found.value);
}

/** Notes the selects the server took, and what tab it took. */
function taking(_event: unknown, call: Call): void {
	if (call?.e === SELECT && call.element instanceof Element && call.element.hasAttribute(HOST)) {
		taken.add(call);
		const state = choosing.get(call.element);
		if (state) {
			state.back = field(call, 'tab');
		}
	}
}

/** A select is over: when no other is on its way and one was refused, the server's last tab is chosen again. */
function done(_event: unknown, call: Call): void {
	if (call?.e !== SELECT || !(call.element instanceof HTMLElement) || !call.element.hasAttribute(HOST)) {
		return;
	}
	const state = choosing.get(call.element);
	if (!state) {
		return;
	}
	state.pending = Math.max(0, state.pending - 1);
	if (!taken.has(call)) {
		state.refused = true;
	}
	settle(call.element, state);
}

/**
 * Opens the menu of `root`, below its button or above it, where it fits, and focuses its entry `at`; opened by the
 * pointer, the focus stays on the button.
 */
function openMenu(root: HTMLElement, at: 'current' | 'first' | 'last' | 'none'): void {
	const parts = menuOf(root);
	if (!parts) {
		return;
	}
	if (open && open.menu !== parts.menu) {
		closeMenu(false);
	}
	const { button, menu } = parts;
	menu.hidden = false;
	button.setAttribute('aria-expanded', 'true');
	open = { root, menu };
	place(button, menu);
	const entries = entriesOf(menu);
	const current = entries.find((entry) => entry.getAttribute('aria-current') === 'true');
	const targets = { none: undefined, first: entries[0], last: entries.at(-1), current: current ?? entries[0] };
	targets[at]?.focus();
}

/** Places `menu` under `button`, or above it when it fits better there, within the window. */
function place(button: HTMLElement, menu: HTMLElement): void {
	const around = button.getBoundingClientRect();
	menu.style.setProperty(MENU_MAX_HEIGHT, 'none');
	const width = menu.offsetWidth;
	const height = menu.offsetHeight;
	const below = window.innerHeight - around.bottom - MARGIN;
	const above = around.top - MARGIN;
	// Under the button's start, or, where it does not fit, its end under the button's end.
	const x = Math.max(MARGIN, around.left + width > window.innerWidth - MARGIN ? around.right - width : around.left);
	let y = around.bottom;
	let room = below;
	if (height > below && above > below) {
		room = above;
		y = Math.max(MARGIN, around.top - height);
	}
	menu.style.setProperty(MENU_X, `${Math.round(x)}px`);
	menu.style.setProperty(MENU_Y, `${Math.round(y)}px`);
	menu.style.setProperty(MENU_MAX_HEIGHT, `${Math.max(0, Math.floor(room))}px`);
}

/** Closes the menu open, the focus back on its button when `focus`. */
function closeMenu(focus: boolean): void {
	if (!open) {
		return;
	}
	const { root, menu } = open;
	open = null;
	menu.hidden = true;
	const button = menuOf(root)?.button;
	button?.setAttribute('aria-expanded', 'false');
	if (focus) {
		button?.focus();
	}
}

/** Shows the button of the menu of `root` while its tabs overflow their list. */
function measure(root: HTMLElement): void {
	const list = listOf(root);
	const container = menuOf(root)?.container;
	if (!list || !container || !root.isConnected) {
		return;
	}
	// Measured without the button, the list's scroll is clamped to what fits: it is put back with the button.
	const { scrollLeft, scrollTop } = list;
	container.hidden = true;
	const overflows = vertical(root)
		? list.scrollHeight > list.clientHeight + 1
		: list.scrollWidth > list.clientWidth + 1;
	container.hidden = !overflows;
	list.scrollLeft = scrollLeft;
	list.scrollTop = scrollTop;
	if (!overflows && open?.root === root) {
		closeMenu(false);
	}
}

/** Measures the tabs of `root` at the next frame, once for many changes. */
function look(root: HTMLElement): void {
	looked.add(root);
	if (!looking) {
		looking = true;
		requestAnimationFrame(() => {
			looking = false;
			const roots = Array.from(looked);
			looked.clear();
			roots.forEach(measure);
		});
	}
}

/** Measures the tabs whose list, menu or tabs changed size: a resize, a title, the menu hidden by an update. */
const sizes = typeof ResizeObserver === 'function'
	? new ResizeObserver((entries) => {
			for (const entry of entries) {
				const root = rootOf(entry.target);
				if (root) {
					look(root);
				}
			}
		})
	: null;

/** Starts the tabs of `root`: watches the sizes that make it overflow, and brings its chosen tab into view. */
function start(root: HTMLElement): void {
	const list = listOf(root);
	if (!list) {
		return;
	}
	if (sizes) {
		sizes.observe(list);
		for (const tab of list.querySelectorAll(`:scope > .${TAB}, :scope > .${OVERFLOW}`)) {
			sizes.observe(tab);
		}
	}
	measure(root);
	const shown = linkOf(root, shownOf(root));
	if (shown) {
		reveal(root, shown);
	}
}

/** Starts the tabs in `element`, or around it, which an update put into the page. */
function added(element: Element): void {
	const around = rootOf(element);
	const roots = new Set<HTMLElement>(around ? [around] : []);
	for (const root of element.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
		roots.add(root);
	}
	roots.forEach(start);
}

/** Forgets the tabs in `element`, which an update takes out of the page. */
function removing(element: Element): void {
	if (open && element.contains(open.menu)) {
		open = null;
	}
	if (!sizes) {
		return;
	}
	const roots = element.hasAttribute(HOST)
		? [element]
		: Array.from(element.querySelectorAll(`[${HOST}]`));
	for (const root of roots) {
		for (const watched of root.querySelectorAll(`:scope > .${LIST}, :scope > .${LIST} > *`)) {
			sizes.unobserve(watched);
		}
	}
}

/** Whether `event` is a plain click of the main button, which a link follows in the same page. */
function plain(event: MouseEvent): boolean {
	return event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey;
}

document.addEventListener('click', (event) => {
	const target = event.target instanceof Element ? event.target : null;
	if (open && !open.menu.contains(target) && !menuOf(open.root)?.button.contains(target)) {
		closeMenu(false);
	}
	const root = rootOf(target);
	if (!root || event.defaultPrevented) {
		return;
	}
	const parts = menuOf(root);
	if (parts && parts.button.contains(target)) {
		event.preventDefault();
		if (open?.menu === parts.menu) {
			closeMenu(true);
		} else {
			// A click the keyboard made, Enter or Space, takes the focus into the menu.
			openMenu(root, event.detail === 0 ? 'current' : 'none');
		}
		return;
	}
	const link = target?.closest<HTMLAnchorElement>(`a.${BUTTON}, a.${ENTRY}`);
	if (!link || !root.hasAttribute(EVENT) || !plain(event) || rootOf(link) !== root) {
		return;
	}
	const key = link.classList.contains(ENTRY) ? (link.getAttribute('data-tab') ?? '') : keyOf(link);
	if (!linkOf(root, key)) {
		return;
	}
	event.preventDefault();
	if (link.classList.contains(ENTRY)) {
		closeMenu(false);
	}
	choose(root, key, true);
});

document.addEventListener('keydown', (event) => {
	const target = event.target instanceof HTMLElement ? event.target : null;
	const root = rootOf(target);
	if (!root || !target || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) {
		return;
	}
	const parts = menuOf(root);
	if (parts && target === parts.button) {
		if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
			event.preventDefault();
			openMenu(root, event.key === 'ArrowDown' ? 'first' : 'last');
		} else if (event.key === 'Escape' && open?.menu === parts.menu) {
			event.preventDefault();
			closeMenu(true);
		}
		return;
	}
	if (parts && target.classList.contains(ENTRY) && parts.menu.contains(target)) {
		const entries = entriesOf(parts.menu);
		const at = entries.indexOf(target as HTMLAnchorElement);
		const to: Record<string, number> = {
			ArrowDown: (at + 1) % entries.length,
			ArrowUp: (at - 1 + entries.length) % entries.length,
			Home: 0,
			End: entries.length - 1
		};
		if (event.key in to) {
			event.preventDefault();
			entries[to[event.key]]?.focus();
		} else if (event.key === 'Escape') {
			event.preventDefault();
			event.stopPropagation();
			closeMenu(true);
		} else if (event.key === 'Tab') {
			closeMenu(false);
		} else if (event.key === ' ') {
			event.preventDefault();
			target.click();
		}
		return;
	}
	if (!target.classList.contains(BUTTON) || target.getAttribute('role') !== 'tab') {
		return;
	}
	const links = linksOf(root);
	const at = links.indexOf(target as HTMLAnchorElement);
	if (at < 0) {
		return;
	}
	const down = vertical(root);
	const rtl = !down && getComputedStyle(target).direction === 'rtl';
	const next = down ? 'ArrowDown' : rtl ? 'ArrowLeft' : 'ArrowRight';
	const previous = down ? 'ArrowUp' : rtl ? 'ArrowRight' : 'ArrowLeft';
	let to = -1;
	if (event.key === next) {
		to = (at + 1) % links.length;
	} else if (event.key === previous) {
		to = (at - 1 + links.length) % links.length;
	} else if (event.key === 'Home') {
		to = 0;
	} else if (event.key === 'End') {
		to = links.length - 1;
	}
	const link = links[to];
	if (!link) {
		return;
	}
	event.preventDefault();
	if (root.hasAttribute(EVENT)) {
		choose(root, keyOf(link), true);
	} else {
		link.focus();
	}
});

// The menu stays where its button was: a scroll of the page, or a resize, closes it.
window.addEventListener(
	'scroll',
	(event) => {
		if (open && !(event.target instanceof Node && open.menu.contains(event.target))) {
			closeMenu(false);
		}
	},
	true
);
window.addEventListener('resize', () => closeMenu(false));

// The client is loaded before the widgets' modules; without it, the links are followed and the menu still opens.
const client = window.Bails;
if (client) {
	const { Topic } = client.Event;
	client.Event.subscribe(Topic.AJAX_CALL_SUCCESS, taking);
	client.Event.subscribe(Topic.AJAX_CALL_DONE, done);
	client.onNodeAdded(added);
	client.onNodeRemoving(removing);
}
for (const root of document.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
	start(root);
}
