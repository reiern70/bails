/*
 * The desktops of antilia-widgets (#418), Bails' own module. The server writes the windows, the taskbar and the
 * dialogs, and keeps the state of each window in its element's attributes; this module places the windows by the
 * CSSOM, moves, resizes, stacks, minimizes, maximizes, folds and closes them, opens the menus of the taskbar, shows,
 * adds, renames and removes the panes, tiles the windows, lets the desktop fill the page and moves its taskbar, and
 * sends the server what the user changed as the desktop's event `change`. Windows the launcher opens come by the
 * event `launch`, and leave by the event `dispose`. It writes no markup but the menus and the panes the user adds,
 * by createElement and textContent. A window that asks before it closes asks while it has changes, and so does the
 * page before it is left (#685).
 */

import { guardPage, modifiedIn } from './shared/unsaved.ts';

/** A desktop, the component's element. */
const DESKTOP = '[data-antilia-desktop]';

/** The sides of a taskbar. */
const SIDES = ['bottom', 'top', 'left', 'right'] as const;

type Side = typeof SIDES[number];

/** A number of pixels, as the server writes them. */
const PIXELS_PATTERN = /^\d{1,5}$/;

/** The id of a pane. */
const PANE_PATTERN = /^\d{1,4}$/;

/** The most pixels a place or a size has. */
const MOST_PIXELS = 10000;

/** The most panes, and the most characters of a pane's name. */
const MOST_PANES = 12;
const MOST_PANE_NAME = 40;

/** The default pane. */
const DEFAULT_PANE = '0';

/** The keys that show another pane, with Ctrl and Shift, and which way they go. */
const PANE_KEYS = new Map<string, 1 | -1>([['ArrowLeft', -1], ['ArrowUp', -1], ['ArrowRight', 1], ['ArrowDown', 1]]);

/** The size a window has where the server and the style sheet say none, and the steps of a cascade. */
const WIDTH = 420;
const HEIGHT = 280;
const CASCADE = 28;

/** How much of a window stays in the area however far it is dragged, and how far the pointer goes before a drag. */
const VISIBLE = 80;
const THRESHOLD = 4;

/** What in a title bar neither moves nor folds its window. */
const CONTROLS = 'button, a[href], input, select, textarea, [contenteditable]';

/** The buttons that open a menu. */
const MENU_BUTTONS = '[data-action="menu"], [data-action="launcher"], [data-action="pane"]';

/** What the user writes in, or chooses from, with the keyboard. */
const WRITABLE = 'input, textarea, select, [contenteditable]:not([contenteditable="false"])';

/** The types of an <input> without text. */
const TEXTLESS = ['button', 'checkbox', 'color', 'file', 'image', 'radio', 'range', 'reset', 'submit'];

/** The fields whose changes make a window ask before it closes. */
const FIELDS = 'input, textarea, select';

/** What the module puts the window's title into, in the question asked before it closes. */
const PLACEHOLDER = '{window}';

/** What the module puts the pane's name into, in the title of the dialog renaming it. */
const PANE_PLACEHOLDER = '{pane}';
const NUMBER_PLACEHOLDER = '{number}';

/** The class of a desktop while a window moves or resizes. */
const MOVING = 'antilia-desktop-moving';

/** The class of the page while a desktop fills it. */
const EXPANDED = 'antilia-desktop-expanded';

/** The event a window gets once its fields are put back, as it closes without its changes. */
const DISCARD_EVENT = 'antilia-desktop:discard';

type Box = { x: number; y: number; width: number; height: number };

interface Drag {
	desktop: HTMLElement;
	window: HTMLElement;
	pointer: number;
	startX: number;
	startY: number;
	from: Box;
	handle: string | null;
	moved: boolean;
}

interface TaskbarDrag {
	desktop: HTMLElement;
	pointer: number;
	startX: number;
	startY: number;
	moved: boolean;
}

interface OpenMenu {
	desktop: HTMLElement;
	menu: HTMLElement;
	anchor: HTMLElement;
	built: boolean;
}

let drag: Drag | null = null;
let taskbarDrag: TaskbarDrag | null = null;
let openMenu: OpenMenu | null = null;
const pending = new Set<HTMLElement>();

/** What had the focus last in each window, which gets it back. */
const lastFocused = new WeakMap<HTMLElement, HTMLElement>();
let flushing = 0;

/** Sends `event` of the desktop to the server, with `fields`. */
function fire(desktop: HTMLElement, event: string, fields: Record<string, string>): void {
	globalThis.window.Bails?.fire(desktop, event, fields);
}

function text(desktop: HTMLElement, name: string, fallback: string): string {
	return desktop.getAttribute(`data-text-${name}`) ?? fallback;
}

function pixels(element: Element, name: string): number | null {
	const value = element.getAttribute(name) ?? '';
	return PIXELS_PATTERN.test(value) ? Number(value) : null;
}

function px(value: number): string {
	return `${Math.round(Math.min(MOST_PIXELS, Math.max(-MOST_PIXELS, value)))}px`;
}

function areaOf(desktop: HTMLElement): HTMLElement | null {
	return desktop.querySelector<HTMLElement>(':scope > .antilia-desktop-area');
}

function taskbarOf(desktop: HTMLElement): HTMLElement | null {
	return desktop.querySelector<HTMLElement>(':scope > .antilia-desktop-taskbar');
}

/** The windows of a desktop, in the order of the markup. */
function windowsOf(desktop: HTMLElement): HTMLElement[] {
	return Array.from(desktop.querySelectorAll<HTMLElement>(':scope > .antilia-desktop-area > section[data-window]'));
}

/** The windows from the one at the back to the one in front. */
function stacked(desktop: HTMLElement): HTMLElement[] {
	return windowsOf(desktop).sort((one, other) => (pixels(one, 'data-z') ?? 0) - (pixels(other, 'data-z') ?? 0));
}

function keyOf(window: HTMLElement): string {
	return window.getAttribute('data-window') ?? '';
}

function taskOf(desktop: HTMLElement, key: string): HTMLElement | null {
	return taskbarOf(desktop)?.querySelector<HTMLElement>(`.antilia-desktop-task[data-window="${CSS.escape(key)}"]`) ?? null;
}

function desktopOf(element: Element | null): HTMLElement | null {
	return element?.closest<HTMLElement>(DESKTOP) ?? null;
}

function windowOf(element: Element | null): HTMLElement | null {
	const window = element?.closest<HTMLElement>('section[data-window]') ?? null;
	return window && window.parentElement?.classList.contains('antilia-desktop-area') ? window : null;
}

function shownPane(desktop: HTMLElement): string {
	const pane = desktop.getAttribute('data-pane') ?? '';
	return PANE_PATTERN.test(pane) ? pane : DEFAULT_PANE;
}

function sideOf(desktop: HTMLElement): Side {
	const side = desktop.getAttribute('data-antilia-desktop') as Side;
	return SIDES.includes(side) ? side : 'bottom';
}

function can(window: HTMLElement, what: 'closable' | 'minimizable' | 'maximizable' | 'foldable' | 'resizable'): boolean {
	return window.hasAttribute(`data-${what}`);
}

function isShown(window: HTMLElement, pane: string): boolean {
	return !window.hasAttribute('data-minimized') && !window.hasAttribute('data-closed') &&
		(window.getAttribute('data-pane') || DEFAULT_PANE) === pane;
}

/** The window's place and size as kept, or as the browser shows it. */
function boxOf(window: HTMLElement): Box {
	return {
		x: pixels(window, 'data-x') ?? window.offsetLeft,
		y: pixels(window, 'data-y') ?? window.offsetTop,
		width: pixels(window, 'data-width') ?? (window.offsetWidth || WIDTH),
		height: pixels(window, 'data-height') ?? (window.offsetHeight || HEIGHT),
	};
}

function minOf(window: HTMLElement): { width: number; height: number } {
	return { width: pixels(window, 'data-min-width') ?? 180, height: pixels(window, 'data-min-height') ?? 100 };
}

/** Sets the custom properties of the window's place, size and stacking from its attributes. */
function place(window: HTMLElement): void {
	for (const [attribute, property] of [['data-x', 'x'], ['data-y', 'y'], ['data-width', 'width'], ['data-height', 'height']]) {
		const value = pixels(window, attribute);
		if (value === null) {
			window.style.removeProperty(`--antilia-window-${property}`);
		} else {
			window.style.setProperty(`--antilia-window-${property}`, px(value));
		}
	}
	window.style.setProperty('--antilia-window-z', String(pixels(window, 'data-z') ?? 1));
}

function setBox(window: HTMLElement, box: Box): void {
	const min = minOf(window);
	window.setAttribute('data-x', String(Math.round(Math.min(MOST_PIXELS, Math.max(0, box.x)))));
	window.setAttribute('data-y', String(Math.round(Math.min(MOST_PIXELS, Math.max(0, box.y)))));
	window.setAttribute('data-width', String(Math.round(Math.min(MOST_PIXELS, Math.max(min.width, box.width)))));
	window.setAttribute('data-height', String(Math.round(Math.min(MOST_PIXELS, Math.max(min.height, box.height)))));
	place(window);
}

function toggle(element: Element, name: string, on: boolean): void {
	if (on) {
		element.setAttribute(name, '');
	} else {
		element.removeAttribute(name);
	}
}

/** Shows one of the icons of a button, `data-icon`, and hides the others. */
function showIcon(button: Element, icon: string): void {
	button.querySelectorAll('svg[data-icon]').forEach((svg) => {
		if (svg.getAttribute('data-icon') === icon) {
			svg.removeAttribute('display');
		} else {
			svg.setAttribute('display', 'none');
		}
	});
}

function label(button: Element, value: string): void {
	button.setAttribute('title', value);
	button.setAttribute('aria-label', value);
}

/** The window in front: the one marked so while shown, else the frontmost one shown. */
function frontOf(desktop: HTMLElement): HTMLElement | null {
	const pane = shownPane(desktop);
	const shown = stacked(desktop).filter((window) => isShown(window, pane));
	return shown.find((window) => window.hasAttribute('data-active')) ?? shown[shown.length - 1] ?? null;
}

/** Writes what the windows' attributes say into the windows, their tasks, the panes and the buttons. */
function refresh(desktop: HTMLElement): void {
	const pane = shownPane(desktop);
	const front = frontOf(desktop);
	for (const window of windowsOf(desktop)) {
		const shown = isShown(window, pane);
		window.hidden = !shown;
		toggle(window, 'data-active', window === front);
		const maximize = window.querySelector(':scope > header [data-action="maximize"]');
		if (maximize) {
			const maximized = window.hasAttribute('data-maximized');
			showIcon(maximize, maximized ? 'restore' : 'maximize');
			label(maximize, text(desktop, maximized ? 'restore' : 'maximize', maximized ? 'Restore' : 'Maximize'));
		}
		const task = taskOf(desktop, keyOf(window));
		if (task) {
			task.hidden = window.hasAttribute('data-closed') || (window.getAttribute('data-pane') || DEFAULT_PANE) !== pane;
			toggle(task, 'data-minimized', window.hasAttribute('data-minimized'));
			task.setAttribute('aria-pressed', String(window === front));
		}
	}
	const taskbar = taskbarOf(desktop);
	taskbar?.querySelectorAll<HTMLElement>('.antilia-desktop-pane[data-pane]').forEach((button) => {
		button.setAttribute('aria-pressed', String(button.getAttribute('data-pane') === pane));
	});
	const remove = taskbar?.querySelector<HTMLElement>('[data-action="remove-pane"]');
	if (remove) {
		remove.style.display = pane === DEFAULT_PANE ? 'none' : '';
	}
	const expand = taskbar?.querySelector('[data-action="expand"]');
	if (expand) {
		const expanded = desktop.hasAttribute('data-expanded');
		showIcon(expand, expanded ? 'collapse' : 'expand');
		label(expand, text(desktop, expanded ? 'collapse' : 'expand', expanded ? 'Back into the page' : 'Fill the page'));
		expand.setAttribute('aria-pressed', String(expanded));
	}
	document.documentElement.classList.toggle(EXPANDED, document.querySelector(`${DESKTOP}[data-expanded]`) !== null);
}

function panesOf(desktop: HTMLElement): Array<{ id: string; name: string | null }> {
	const fallback = text(desktop, 'default-pane', 'Main');
	return Array.from(taskbarOf(desktop)?.querySelectorAll<HTMLElement>('.antilia-desktop-pane[data-pane]') ?? [])
		.map((button) => {
			const id = button.getAttribute('data-pane') ?? '';
			const name = (button.textContent ?? '').trim();
			return { id, name: id === DEFAULT_PANE && name === fallback ? null : name || null };
		})
		.filter((pane) => PANE_PATTERN.test(pane.id));
}

/** Sends what the user changed, once the current action is done. */
function send(desktop: HTMLElement): void {
	if (!desktop.hasAttribute('data-bails-on-change')) {
		return;
	}
	pending.add(desktop);
	if (!flushing) {
		flushing = window.setTimeout(flush, 0);
	}
}

function flush(): void {
	flushing = 0;
	const desktops = Array.from(pending);
	pending.clear();
	for (const desktop of desktops) {
		if (!desktop.isConnected) {
			continue;
		}
		const front = frontOf(desktop);
		const windows = stacked(desktop).map((window) => ({
			key: keyOf(window),
			x: pixels(window, 'data-x'),
			y: pixels(window, 'data-y'),
			width: pixels(window, 'data-width'),
			height: pixels(window, 'data-height'),
			minimized: window.hasAttribute('data-minimized'),
			maximized: window.hasAttribute('data-maximized'),
			folded: window.hasAttribute('data-folded'),
			closed: window.hasAttribute('data-closed'),
			pane: window.getAttribute('data-pane') || DEFAULT_PANE,
		}));
		fire(desktop, 'change', {
			windows: JSON.stringify(windows),
			panes: JSON.stringify(panesOf(desktop)),
			pane: shownPane(desktop),
			front: front ? keyOf(front) : '',
			taskbar: sideOf(desktop),
			expanded: String(desktop.hasAttribute('data-expanded')),
		});
	}
}

/** Puts the window in front of the others. */
function raise(desktop: HTMLElement, window: HTMLElement): void {
	const order = stacked(desktop).filter((each) => each !== window);
	order.push(window);
	order.forEach((each, index) => {
		each.setAttribute('data-z', String(index + 1));
		place(each);
	});
	windowsOf(desktop).forEach((each) => toggle(each, 'data-active', each === window));
}

function hasFocus(element: HTMLElement | null): boolean {
	return element?.contains(document.activeElement) === true;
}

/** Gives the focus back to what had it last in the window, or to the window itself. */
function focusWindow(window: HTMLElement): void {
	if (hasFocus(window)) {
		return;
	}
	const last = lastFocused.get(window);
	if (last && window.contains(last)) {
		last.focus({ preventScroll: true });
	}
	if (!hasFocus(window)) {
		window.focus({ preventScroll: true });
	}
}

/** Gives the focus to the window in front, or to `otherwise` when no window is shown. */
function focusFront(desktop: HTMLElement, otherwise: HTMLElement | null | undefined): void {
	const front = frontOf(desktop);
	if (front) {
		focusWindow(front);
	} else {
		otherwise?.focus({ preventScroll: true });
	}
}

/** Brings the window to the front: opened again, restored, its pane shown; maximized if the front one was. */
function activate(desktop: HTMLElement, window: HTMLElement, focus: boolean): void {
	const before = frontOf(desktop);
	window.removeAttribute('data-closed');
	window.removeAttribute('data-minimized');
	const pane = window.getAttribute('data-pane') || DEFAULT_PANE;
	if (pane !== shownPane(desktop)) {
		desktop.setAttribute('data-pane', pane);
	}
	if (before && before !== window && before.hasAttribute('data-maximized') && can(window, 'maximizable')) {
		window.setAttribute('data-maximized', '');
	}
	raise(desktop, window);
	refresh(desktop);
	if (focus) {
		focusWindow(window);
	}
	send(desktop);
}

function minimize(desktop: HTMLElement, window: HTMLElement): void {
	if (!can(window, 'minimizable')) {
		return;
	}
	const focused = hasFocus(window);
	window.setAttribute('data-minimized', '');
	window.removeAttribute('data-active');
	refresh(desktop);
	if (focused) {
		focusFront(desktop, taskOf(desktop, keyOf(window)));
	}
	send(desktop);
}

function maximize(desktop: HTMLElement, window: HTMLElement): void {
	if (!can(window, 'maximizable')) {
		return;
	}
	toggle(window, 'data-maximized', !window.hasAttribute('data-maximized'));
	window.removeAttribute('data-folded');
	raise(desktop, window);
	refresh(desktop);
	send(desktop);
}

function fold(desktop: HTMLElement, window: HTMLElement): void {
	if (!can(window, 'foldable') || window.hasAttribute('data-maximized')) {
		return;
	}
	toggle(window, 'data-folded', !window.hasAttribute('data-folded'));
	refresh(desktop);
	send(desktop);
}

/** Closes the window, asking first when its fields have changes; one the launcher opened is gone. */
async function close(desktop: HTMLElement, window: HTMLElement): Promise<void> {
	if (!can(window, 'closable')) {
		return;
	}
	if (window.hasAttribute('data-asks') && modifiedIn(window)) {
		const title = window.querySelector(':scope > header .antilia-window-title')?.textContent ?? '';
		if ((await ask(desktop, 'confirm', null, title)) === null) {
			return;
		}
		// The server may have closed it meanwhile.
		if (!window.isConnected || window.hasAttribute('data-closed')) {
			return;
		}
		discard(window);
	}
	shut(desktop, window);
	if (window.hasAttribute('data-launched')) {
		flush();
		fire(desktop, 'dispose', { window: keyOf(window) });
	} else {
		send(desktop);
	}
}

/** Takes a window the launcher opened out of the page, hides any other, and brings the one behind it to the front. */
function shut(desktop: HTMLElement, window: HTMLElement): void {
	const focused = hasFocus(window);
	if (openMenu && window.contains(openMenu.anchor)) {
		closeMenu(false);
	}
	window.removeAttribute('data-active');
	if (window.hasAttribute('data-launched')) {
		const events = globalThis.window.Bails?.Event;
		taskOf(desktop, keyOf(window))?.remove();
		events?.publish(events.Topic.DOM_NODE_REMOVING, window);
		window.remove();
	} else {
		window.setAttribute('data-closed', '');
	}
	refresh(desktop);
	if (focused) {
		focusFront(desktop, taskbarOf(desktop)?.querySelector<HTMLElement>('[data-action="menu"]'));
	}
}

/** Puts the window's fields back as they were, and tells the window. */
function discard(window: HTMLElement): void {
	window.querySelectorAll<HTMLElement>(FIELDS).forEach((field) => {
		if (field instanceof HTMLInputElement) {
			if (field.type === 'checkbox' || field.type === 'radio') {
				field.checked = field.defaultChecked;
			} else if (field.type !== 'file') {
				field.value = field.defaultValue;
			}
		} else if (field instanceof HTMLTextAreaElement) {
			field.value = field.defaultValue;
		} else if (field instanceof HTMLSelectElement) {
			Array.from(field.options).forEach((option) => {
				option.selected = option.defaultSelected;
			});
		}
	});
	window.dispatchEvent(new CustomEvent(DISCARD_EVENT, { bubbles: true }));
}

/** A task clicked: the window in front is minimized, any other brought to the front. */
function task(desktop: HTMLElement, key: string): void {
	const window = windowsOf(desktop).find((each) => keyOf(each) === key);
	if (!window) {
		return;
	}
	if (window === frontOf(desktop) && isShown(window, shownPane(desktop)) && can(window, 'minimizable')) {
		minimize(desktop, window);
	} else {
		activate(desktop, window, true);
	}
}

/** The windows of the pane shown that are not minimized, from the back to the front. */
function shownWindows(desktop: HTMLElement): HTMLElement[] {
	const pane = shownPane(desktop);
	return stacked(desktop).filter((window) => isShown(window, pane));
}

function tile(desktop: HTMLElement, layout: string): void {
	const area = areaOf(desktop);
	const windows = shownWindows(desktop);
	if (!area || !windows.length) {
		return;
	}
	const width = area.clientWidth;
	const height = area.clientHeight;
	const count = windows.length;
	const columns = layout === 'grid' ? Math.ceil(Math.sqrt(count)) : layout === 'columns' ? count : 1;
	const rows = layout === 'grid' ? Math.ceil(count / columns) : layout === 'rows' ? count : 1;
	windows.forEach((window, index) => {
		window.removeAttribute('data-maximized');
		window.removeAttribute('data-folded');
		const box = boxOf(window);
		if (layout === 'cascade') {
			const step = index * CASCADE;
			const size = can(window, 'resizable')
				? { width: Math.max(Math.round(width * 0.6), 1), height: Math.max(Math.round(height * 0.6), 1) }
				: box;
			setBox(window, { x: step, y: step, width: size.width, height: size.height });
			return;
		}
		const cellWidth = Math.floor(width / columns);
		const cellHeight = Math.floor(height / rows);
		const x = (index % columns) * cellWidth;
		const y = Math.floor(index / columns) * cellHeight;
		setBox(window, can(window, 'resizable')
			? { x, y, width: cellWidth, height: cellHeight }
			: { x, y, width: box.width, height: box.height });
	});
	refresh(desktop);
	send(desktop);
}

/** Moves and shrinks the windows to stay in the area. */
function keepInside(desktop: HTMLElement): void {
	const area = areaOf(desktop);
	if (!area) {
		return;
	}
	for (const window of windowsOf(desktop)) {
		if (pixels(window, 'data-x') === null && pixels(window, 'data-y') === null) {
			continue;
		}
		const box = boxOf(window);
		const width = Math.min(box.width, Math.max(minOf(window).width, area.clientWidth));
		const height = Math.min(box.height, Math.max(minOf(window).height, area.clientHeight));
		setBox(window, {
			x: Math.min(box.x, Math.max(0, area.clientWidth - width)),
			y: Math.min(box.y, Math.max(0, area.clientHeight - height)),
			width,
			height,
		});
	}
}

function setSide(desktop: HTMLElement, side: Side): void {
	if (side === sideOf(desktop)) {
		return;
	}
	for (const each of SIDES) {
		desktop.classList.toggle(`antilia-desktop-taskbar-${each}`, each === side);
	}
	desktop.setAttribute('data-antilia-desktop', side);
	taskbarOf(desktop)?.setAttribute('aria-orientation', side === 'left' || side === 'right' ? 'vertical' : 'horizontal');
	keepInside(desktop);
	send(desktop);
}

function expand(desktop: HTMLElement, expanded: boolean): void {
	toggle(desktop, 'data-expanded', expanded);
	refresh(desktop);
	window.requestAnimationFrame(() => keepInside(desktop));
	send(desktop);
}

function showPane(desktop: HTMLElement, pane: string): void {
	if (!PANE_PATTERN.test(pane) || pane === shownPane(desktop)) {
		return;
	}
	const focused = hasFocus(areaOf(desktop));
	desktop.setAttribute('data-pane', pane);
	closeMenu(false);
	refresh(desktop);
	if (focused) {
		focusFront(desktop, paneButtonOf(desktop, pane));
	}
	send(desktop);
}

function paneButtons(desktop: HTMLElement): HTMLElement[] {
	return Array.from(taskbarOf(desktop)?.querySelectorAll<HTMLElement>('.antilia-desktop-pane[data-pane]') ?? []);
}

function paneButtonOf(desktop: HTMLElement, pane: string): HTMLElement | undefined {
	return paneButtons(desktop).find((button) => button.getAttribute('data-pane') === pane);
}

function cleanName(name: string): string {
	return Array.from(name.replace(/\p{Cc}/gu, '').trim()).slice(0, MOST_PANE_NAME).join('');
}

/** The name the dialog of a new pane suggests, without the marks Fluent puts around what it inserts. */
function suggestedName(desktop: HTMLElement): string {
	return text(desktop, 'new-pane-name', `Pane ${NUMBER_PLACEHOLDER}`).replace(/[\u2068\u2069]/g, '')
		.split(NUMBER_PLACEHOLDER).join(String(paneButtons(desktop).length + 1));
}

/** Adds a pane named `name`, or as suggested when blank, and gives its id; `null` when the desktop has as many as it may. */
function addPane(desktop: HTMLElement, name: string): string | null {
	const buttons = paneButtons(desktop);
	if (buttons.length >= MOST_PANES || !buttons.length) {
		return null;
	}
	const id = String(Math.max(...buttons.map((button) => Number(button.getAttribute('data-pane')) || 0)) + 1);
	const last = buttons[buttons.length - 1];
	const button = document.createElement('button');
	button.type = 'button';
	button.className = desktop.getAttribute('data-pane-class') || 'antilia-desktop-pane';
	button.setAttribute('data-pane', id);
	button.setAttribute('aria-pressed', 'false');
	if (desktop.hasAttribute('data-editable-panes')) {
		button.setAttribute('aria-keyshortcuts', 'F2 Delete');
	}
	const named = cleanName(name) || suggestedName(desktop);
	button.textContent = named;
	button.title = named;
	last.after(button);
	return id;
}

function renamePane(desktop: HTMLElement, pane: string, name: string): void {
	const button = paneButtons(desktop).find((each) => each.getAttribute('data-pane') === pane);
	const named = cleanName(name);
	if (!button || !named) {
		return;
	}
	button.textContent = named;
	button.title = named;
	send(desktop);
}

function removePane(desktop: HTMLElement, pane: string): void {
	if (pane === DEFAULT_PANE) {
		return;
	}
	const button = paneButtons(desktop).find((each) => each.getAttribute('data-pane') === pane);
	if (!button) {
		return;
	}
	const index = paneButtons(desktop).indexOf(button);
	const previous = paneButtons(desktop)[index - 1];
	button.remove();
	windowsOf(desktop)
		.filter((window) => window.getAttribute('data-pane') === pane)
		.forEach((window) => window.setAttribute('data-pane', DEFAULT_PANE));
	if (shownPane(desktop) === pane) {
		desktop.setAttribute('data-pane', DEFAULT_PANE);
	}
	refresh(desktop);
	previous?.focus();
	send(desktop);
}

function nextPane(desktop: HTMLElement, by: number): void {
	const panes = paneButtons(desktop).map((button) => button.getAttribute('data-pane') ?? DEFAULT_PANE);
	const index = panes.indexOf(shownPane(desktop));
	if (panes.length > 1) {
		showPane(desktop, panes[(index + by + panes.length) % panes.length]);
	}
}

function moveToPane(desktop: HTMLElement, window: HTMLElement, pane: string): void {
	const focused = hasFocus(window);
	window.setAttribute('data-pane', pane);
	window.removeAttribute('data-active');
	refresh(desktop);
	if (focused) {
		focusFront(desktop, paneButtonOf(desktop, pane));
	}
	send(desktop);
}

/** Asks with the desktop's dialog: the name of a pane, or whether to close a window with changes. */
function ask(desktop: HTMLElement, kind: 'confirm' | 'prompt', title: string | null, value: string): Promise<string | null> {
	const dialog = desktop.querySelector<HTMLElement>(`:scope > [data-desktop-dialog="${kind}"]`);
	if (!dialog) {
		return Promise.resolve(kind === 'confirm' ? '' : null);
	}
	const input = dialog.querySelector<HTMLInputElement>('input');
	const heading = dialog.querySelector<HTMLElement>('h1');
	if (title !== null && heading) {
		heading.textContent = title;
	}
	dialog.querySelectorAll<HTMLElement>('[data-text]').forEach((words) => {
		words.textContent = (words.getAttribute('data-text') ?? '').split(PLACEHOLDER).join(value);
	});
	const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
	dialog.hidden = false;
	return new Promise((resolve) => {
		const focusable = (): HTMLElement[] => Array.from(dialog.querySelectorAll<HTMLElement>('input, button'));
		const finish = (answer: string | null): void => {
			dialog.hidden = true;
			dialog.removeEventListener('click', clicked);
			dialog.removeEventListener('keydown', keyed);
			before?.focus({ preventScroll: true });
			resolve(answer);
		};
		const clicked = (event: MouseEvent): void => {
			const button = (event.target as Element).closest('[data-confirm]');
			const name = button?.getAttribute('data-confirm');
			if (name === 'ok' || name === 'discard') {
				finish(input ? input.value : '');
			} else if (name === 'cancel' || name === 'keep') {
				finish(null);
			}
		};
		const keyed = (event: KeyboardEvent): void => {
			if (event.key === 'Escape') {
				event.preventDefault();
				event.stopPropagation();
				finish(null);
			} else if (event.key === 'Enter' && input && event.target === input && !event.isComposing) {
				event.preventDefault();
				finish(input.value);
			} else if (event.key === 'Tab') {
				const all = focusable();
				const at = all.indexOf(document.activeElement as HTMLElement);
				const next = at < 0 ? 0 : (at + (event.shiftKey ? all.length - 1 : 1)) % all.length;
				event.preventDefault();
				all[next]?.focus();
			}
		};
		dialog.addEventListener('click', clicked);
		dialog.addEventListener('keydown', keyed);
		if (input) {
			input.value = value;
			input.focus();
			input.select();
		} else {
			dialog.querySelector<HTMLElement>('[data-confirm="keep"]')?.focus();
		}
	});
}

async function promptPane(desktop: HTMLElement, rename: string | null): Promise<string | null> {
	const current = rename === null
		? ''
		: (paneButtons(desktop).find((button) => button.getAttribute('data-pane') === rename)?.textContent ?? '').trim();
	const title = rename === null
		? text(desktop, 'new-pane', 'New pane')
		: text(desktop, 'rename-pane-title', `Rename ${PANE_PLACEHOLDER}`).split(PANE_PLACEHOLDER).join(current);
	return ask(desktop, 'prompt', title, rename === null ? suggestedName(desktop) : current);
}

async function newPane(desktop: HTMLElement): Promise<string | null> {
	const name = await promptPane(desktop, null);
	return name === null ? null : addPane(desktop, name);
}

async function rename(desktop: HTMLElement, pane: string): Promise<void> {
	const name = await promptPane(desktop, pane);
	if (name !== null) {
		renamePane(desktop, pane, name);
	}
}

/** Places a menu next to its button, inside the desktop. */
function placeMenu(desktop: HTMLElement, menu: HTMLElement, anchor: HTMLElement): void {
	const box = desktop.getBoundingClientRect();
	const at = anchor.getBoundingClientRect();
	const style = menu.style;
	for (const side of ['left', 'top', 'right', 'bottom']) {
		style.removeProperty(`--antilia-desktop-menu-${side}`);
	}
	const inWindow = windowOf(anchor) !== null;
	const side = sideOf(desktop);
	if (inWindow || side === 'top') {
		style.setProperty('--antilia-desktop-menu-top', px(at.bottom - box.top));
		if (inWindow) {
			style.setProperty('--antilia-desktop-menu-right', px(Math.max(0, box.right - at.right)));
		} else {
			style.setProperty('--antilia-desktop-menu-left', px(Math.max(0, at.left - box.left)));
		}
		style.setProperty('--antilia-desktop-menu-max-height', px(Math.max(80, box.bottom - at.bottom - 8)));
	} else if (side === 'bottom') {
		style.setProperty('--antilia-desktop-menu-bottom', px(box.bottom - at.top));
		style.setProperty('--antilia-desktop-menu-left', px(Math.max(0, at.left - box.left)));
		style.setProperty('--antilia-desktop-menu-max-height', px(Math.max(80, at.top - box.top - 8)));
	} else {
		style.setProperty('--antilia-desktop-menu-top', px(Math.max(0, at.top - box.top)));
		style.setProperty(side === 'left' ? '--antilia-desktop-menu-left' : '--antilia-desktop-menu-right',
			px(side === 'left' ? at.right - box.left : box.right - at.left));
		style.setProperty('--antilia-desktop-menu-max-height', px(Math.max(80, box.bottom - at.top - 8)));
	}
}

function menuItems(menu: HTMLElement): HTMLElement[] {
	return Array.from(menu.querySelectorAll<HTMLElement>('[role="menuitem"]'));
}

function showMenu(desktop: HTMLElement, anchor: HTMLElement, menu: HTMLElement, built: boolean): void {
	closeMenu(false);
	if (built) {
		desktop.append(menu);
	} else if (menu.parentElement !== desktop) {
		desktop.append(menu);
	}
	menu.hidden = false;
	if (!menu.id) {
		menu.id = `${desktop.id || 'antilia-desktop'}-menu`;
	}
	placeMenu(desktop, menu, anchor);
	anchor.setAttribute('aria-expanded', 'true');
	anchor.setAttribute('aria-controls', menu.id);
	openMenu = { desktop, menu, anchor, built };
	menuItems(menu)[0]?.focus();
}

function closeMenu(focus: boolean): void {
	const open = openMenu;
	if (!open) {
		return;
	}
	openMenu = null;
	open.anchor.setAttribute('aria-expanded', 'false');
	if (open.built) {
		open.menu.remove();
	} else {
		open.menu.hidden = true;
		taskbarOf(open.desktop)?.querySelector('[data-action="launcher"]')?.after(open.menu);
	}
	if (focus) {
		open.anchor.focus();
	}
}

function element(tag: string, className: string | null): HTMLElement {
	const made = document.createElement(tag);
	if (className) {
		made.className = className;
	}
	return made;
}

function menuOf(desktop: HTMLElement, label: string): HTMLElement {
	const menu = element('div', desktop.getAttribute('data-menu-class') || 'antilia-desktop-menu');
	menu.setAttribute('role', 'menu');
	menu.setAttribute('aria-label', label);
	menu.id = `${desktop.id || 'antilia-desktop'}-menu`;
	return menu;
}

function groupOf(desktop: HTMLElement, menu: HTMLElement, name: string, heading: string): HTMLElement {
	const group = element('div', desktop.getAttribute('data-menu-group-class') || 'antilia-desktop-menu-group');
	group.setAttribute('role', 'group');
	group.setAttribute('data-group', name);
	const title = element('div', desktop.getAttribute('data-menu-heading-class') || 'antilia-desktop-menu-group-heading');
	title.id = `${menu.id}-${name}`;
	title.textContent = heading;
	group.setAttribute('aria-labelledby', title.id);
	group.append(title);
	menu.append(group);
	return group;
}

function itemOf(desktop: HTMLElement, group: HTMLElement, title: string, icon: Element | null): HTMLElement {
	const item = element('button', desktop.getAttribute('data-menu-item-class') || 'antilia-desktop-menu-item');
	item.setAttribute('type', 'button');
	item.setAttribute('role', 'menuitem');
	item.tabIndex = -1;
	const iconBox = element('span', desktop.getAttribute('data-task-icon-class') || 'antilia-desktop-task-icon');
	iconBox.setAttribute('aria-hidden', 'true');
	if (icon) {
		Array.from(icon.childNodes).forEach((node) => iconBox.append(node.cloneNode(true)));
	}
	const words = element('span', desktop.getAttribute('data-task-title-class') || 'antilia-desktop-task-title');
	words.textContent = title;
	item.append(iconBox, words);
	group.append(item);
	return item;
}

function titleOf(window: HTMLElement): string {
	return window.querySelector(':scope > header .antilia-window-title')?.textContent ?? keyOf(window);
}

/** The menu of the windows: those open, by pane, then those closed. */
function windowsMenu(desktop: HTMLElement, anchor: HTMLElement): void {
	const menu = menuOf(desktop, text(desktop, 'menu', 'All windows'));
	const windows = windowsOf(desktop);
	const panes = panesOf(desktop);
	const front = frontOf(desktop);
	const open = windows.filter((window) => !window.hasAttribute('data-closed'));
	const groups: Array<[string, string, HTMLElement[]]> = panes.length > 1
		? panes.map((pane) => [`pane-${pane.id}`, pane.name ?? text(desktop, 'default-pane', 'Main'),
			open.filter((window) => (window.getAttribute('data-pane') || DEFAULT_PANE) === pane.id)])
		: [['open', text(desktop, 'open-windows', 'Open'), open]];
	groups.push(['closed', text(desktop, 'closed-windows', 'Closed'), windows.filter((window) => window.hasAttribute('data-closed'))]);
	for (const [name, heading, members] of groups) {
		if (!members.length) {
			continue;
		}
		const group = groupOf(desktop, menu, name, heading);
		for (const window of members) {
			const item = itemOf(desktop, group, titleOf(window), window.querySelector(':scope > header .antilia-window-icon'));
			item.setAttribute('data-window', keyOf(window));
			toggle(item, 'data-active', window === front);
			toggle(item, 'data-minimized', window.hasAttribute('data-minimized'));
		}
	}
	showMenu(desktop, anchor, menu, true);
}

/** The menu of the panes a window moves to, and a new one. */
function paneMenu(desktop: HTMLElement, window: HTMLElement, anchor: HTMLElement): void {
	const menu = menuOf(desktop, text(desktop, 'move-to-pane', 'Move to another pane'));
	const group = groupOf(desktop, menu, 'panes', text(desktop, 'move-to-pane', 'Move to another pane'));
	const own = window.getAttribute('data-pane') || DEFAULT_PANE;
	for (const pane of panesOf(desktop)) {
		if (pane.id !== own) {
			itemOf(desktop, group, pane.name ?? text(desktop, 'default-pane', 'Main'), null).setAttribute('data-move-to', pane.id);
		}
	}
	if (desktop.hasAttribute('data-editable-panes') && paneButtons(desktop).length < MOST_PANES) {
		itemOf(desktop, group, text(desktop, 'move-to-new-pane', 'New pane…'), null).setAttribute('data-move-to', '');
	}
	menu.setAttribute('data-for', keyOf(window));
	showMenu(desktop, anchor, menu, true);
}

function launcherMenu(desktop: HTMLElement, anchor: HTMLElement): void {
	const menu = taskbarOf(desktop)?.querySelector<HTMLElement>('[data-launcher]');
	if (menu) {
		showMenu(desktop, anchor, menu, false);
	}
}

function launch(desktop: HTMLElement, kind: string): void {
	flush();
	fire(desktop, 'launch', { kind, pane: shownPane(desktop) });
}

async function menuChosen(open: OpenMenu, item: HTMLElement): Promise<void> {
	const { desktop, menu } = open;
	const key = item.getAttribute('data-window');
	const kind = item.getAttribute('data-kind');
	const pane = item.getAttribute('data-move-to');
	closeMenu(pane !== null);
	if (key !== null) {
		const window = windowsOf(desktop).find((each) => keyOf(each) === key);
		if (window) {
			activate(desktop, window, true);
		}
	} else if (kind !== null) {
		launch(desktop, kind);
	} else if (pane !== null) {
		const window = windowsOf(desktop).find((each) => keyOf(each) === menu.getAttribute('data-for'));
		if (!window) {
			return;
		}
		const target = pane === '' ? await newPane(desktop) : pane;
		if (target !== null && PANE_PATTERN.test(target)) {
			moveToPane(desktop, window, target);
		}
	}
}

async function action(desktop: HTMLElement, button: HTMLElement, name: string): Promise<void> {
	const window = windowOf(button);
	switch (name) {
		case 'minimize':
			if (window) {
				minimize(desktop, window);
			}
			break;
		case 'maximize':
			if (window) {
				maximize(desktop, window);
			}
			break;
		case 'close':
			if (window) {
				await close(desktop, window);
			}
			break;
		case 'pane':
			if (window) {
				if (openMenu?.anchor === button) {
					closeMenu(true);
				} else {
					paneMenu(desktop, window, button);
				}
			}
			break;
		case 'menu':
			if (openMenu?.anchor === button) {
				closeMenu(true);
			} else {
				windowsMenu(desktop, button);
			}
			break;
		case 'launcher':
			if (openMenu?.anchor === button) {
				closeMenu(true);
			} else {
				launcherMenu(desktop, button);
			}
			break;
		case 'add-pane': {
			const pane = await newPane(desktop);
			if (pane !== null) {
				desktop.setAttribute('data-pane', pane);
				refresh(desktop);
				send(desktop);
			}
			break;
		}
		case 'rename-pane':
			await rename(desktop, shownPane(desktop));
			break;
		case 'remove-pane':
			removePane(desktop, shownPane(desktop));
			break;
		case 'tile':
			tile(desktop, button.getAttribute('data-layout') ?? 'grid');
			break;
		case 'expand':
			expand(desktop, !desktop.hasAttribute('data-expanded'));
			break;
		default:
			break;
	}
}

function click(event: MouseEvent): void {
	const target = event.target instanceof Element ? event.target : null;
	const desktop = desktopOf(target);
	if (!desktop || event.button !== 0) {
		return;
	}
	if (openMenu && openMenu.menu.contains(target)) {
		const item = target?.closest<HTMLElement>('[role="menuitem"]');
		if (item) {
			event.preventDefault();
			void menuChosen(openMenu, item);
		}
		return;
	}
	if (target?.closest('[data-desktop-dialog]')) {
		return;
	}
	const button = target?.closest<HTMLElement>('[data-action]');
	if (button && desktopOf(button) === desktop && (windowOf(button) === null || button.closest('header'))) {
		event.preventDefault();
		void action(desktop, button, button.getAttribute('data-action') ?? '');
		return;
	}
	const taskButton = target?.closest<HTMLElement>('.antilia-desktop-task[data-window]');
	if (taskButton) {
		event.preventDefault();
		task(desktop, taskButton.getAttribute('data-window') ?? '');
		return;
	}
	const paneButton = target?.closest<HTMLElement>('.antilia-desktop-pane[data-pane]');
	if (paneButton && taskbarOf(desktop)?.contains(paneButton)) {
		event.preventDefault();
		showPane(desktop, paneButton.getAttribute('data-pane') ?? DEFAULT_PANE);
	}
}

function dblclick(event: MouseEvent): void {
	const target = event.target instanceof Element ? event.target : null;
	const desktop = desktopOf(target);
	if (!desktop) {
		return;
	}
	const paneButton = target?.closest<HTMLElement>('.antilia-desktop-pane[data-pane]');
	if (paneButton && desktop.hasAttribute('data-editable-panes')) {
		event.preventDefault();
		void rename(desktop, paneButton.getAttribute('data-pane') ?? DEFAULT_PANE);
		return;
	}
	const header = target?.closest('header') ?? null;
	const window = windowOf(header);
	if (window && header?.parentElement === window && !target?.closest(CONTROLS)) {
		event.preventDefault();
		fold(desktop, window);
	}
}

function pointerdown(event: PointerEvent): void {
	const target = event.target instanceof Element ? event.target : null;
	if (openMenu && !openMenu.menu.contains(target) && !openMenu.anchor.contains(target)) {
		closeMenu(false);
	}
	const desktop = desktopOf(target);
	if (!desktop || event.button !== 0 || drag || taskbarDrag || target?.closest('[data-desktop-dialog]')) {
		return;
	}
	const window = windowOf(target);
	if (window) {
		if (window !== frontOf(desktop) || !window.hasAttribute('data-active')) {
			activate(desktop, window, false);
		}
		const handle = target?.closest<HTMLElement>('[data-handle]');
		const header = target?.closest('header');
		const onHandle = handle?.parentElement === window && can(window, 'resizable');
		const onHeader = header?.parentElement === window && !target?.closest(CONTROLS);
		if ((!onHandle && !onHeader) || window.hasAttribute('data-maximized')) {
			return;
		}
		event.preventDefault();
		focusWindow(window);
		drag = {
			desktop,
			window,
			pointer: event.pointerId,
			startX: event.clientX,
			startY: event.clientY,
			from: boxOf(window),
			handle: onHandle ? handle?.getAttribute('data-handle') ?? null : null,
			moved: false,
		};
		try {
			(target as HTMLElement).setPointerCapture(event.pointerId);
		} catch {
			// a pointer the browser does not track: the document's listeners follow it all the same
		}
		return;
	}
	const taskbar = taskbarOf(desktop);
	if (!taskbar || !desktop.hasAttribute('data-movable-taskbar')) {
		return;
	}
	const onGrip = target?.closest('[data-action="grip"]') !== null;
	const onBar = target === taskbar || target?.classList.contains('antilia-desktop-tasks') === true;
	if ((onGrip || onBar) && taskbar.contains(target)) {
		event.preventDefault();
		taskbarDrag = { desktop, pointer: event.pointerId, startX: event.clientX, startY: event.clientY, moved: false };
	}
}

/** The side of the desktop nearest to the pointer. */
function sideAt(desktop: HTMLElement, x: number, y: number): Side {
	const box = desktop.getBoundingClientRect();
	const distances: Array<[Side, number]> = [
		['top', y - box.top],
		['bottom', box.bottom - y],
		['left', (x - box.left) * (box.height / Math.max(box.width, 1))],
		['right', (box.right - x) * (box.height / Math.max(box.width, 1))],
	];
	return distances.sort((one, other) => one[1] - other[1])[0][0];
}

function pointermove(event: PointerEvent): void {
	if (taskbarDrag && event.pointerId === taskbarDrag.pointer) {
		const moved = Math.abs(event.clientX - taskbarDrag.startX) + Math.abs(event.clientY - taskbarDrag.startY);
		if (taskbarDrag.moved || moved > THRESHOLD) {
			taskbarDrag.moved = true;
			taskbarDrag.desktop.setAttribute('data-taskbar-target', sideAt(taskbarDrag.desktop, event.clientX, event.clientY));
		}
		return;
	}
	if (!drag || event.pointerId !== drag.pointer) {
		return;
	}
	const dx = event.clientX - drag.startX;
	const dy = event.clientY - drag.startY;
	if (!drag.moved && Math.abs(dx) + Math.abs(dy) <= THRESHOLD) {
		return;
	}
	if (!drag.moved) {
		drag.moved = true;
		drag.desktop.classList.add(MOVING);
	}
	const { window, from } = drag;
	const area = areaOf(drag.desktop);
	const areaWidth = area?.clientWidth ?? MOST_PIXELS;
	const areaHeight = area?.clientHeight ?? MOST_PIXELS;
	const min = minOf(window);
	if (drag.handle === null) {
		setBox(window, {
			x: Math.min(Math.max(from.x + dx, VISIBLE - from.width), Math.max(0, areaWidth - VISIBLE)),
			y: Math.min(Math.max(from.y + dy, 0), Math.max(0, areaHeight - 32)),
			width: from.width,
			height: from.height,
		});
		return;
	}
	const box = { ...from };
	const handle = drag.handle;
	if (handle.includes('e')) {
		box.width = Math.max(min.width, from.width + dx);
	}
	if (handle.includes('s')) {
		box.height = Math.max(min.height, from.height + dy);
	}
	if (handle.includes('w')) {
		const width = Math.max(min.width, from.width - dx);
		box.x = Math.max(0, from.x + from.width - width);
		box.width = from.x + from.width - box.x;
	}
	if (handle.includes('n')) {
		const height = Math.max(min.height, from.height - dy);
		box.y = Math.max(0, from.y + from.height - height);
		box.height = from.y + from.height - box.y;
	}
	setBox(window, box);
}

function endDrag(revert: boolean): void {
	const ended = drag;
	drag = null;
	if (!ended) {
		return;
	}
	ended.desktop.classList.remove(MOVING);
	if (!ended.moved) {
		return;
	}
	if (revert) {
		setBox(ended.window, ended.from);
	} else {
		send(ended.desktop);
	}
}

function endTaskbarDrag(drop: boolean): void {
	const ended = taskbarDrag;
	taskbarDrag = null;
	if (!ended) {
		return;
	}
	const side = ended.desktop.getAttribute('data-taskbar-target') as Side | null;
	ended.desktop.removeAttribute('data-taskbar-target');
	if (drop && ended.moved && side && SIDES.includes(side)) {
		setSide(ended.desktop, side);
	}
}

function pointerup(event: PointerEvent): void {
	if (drag && event.pointerId === drag.pointer) {
		endDrag(event.type === 'pointercancel');
	}
	if (taskbarDrag && event.pointerId === taskbarDrag.pointer) {
		endTaskbarDrag(event.type !== 'pointercancel');
	}
}

/** Goes round the windows of the pane shown, in the order of the markup. */
function cycle(desktop: HTMLElement, by: number): void {
	const pane = shownPane(desktop);
	const windows = windowsOf(desktop).filter((window) => !window.hasAttribute('data-closed') &&
		(window.getAttribute('data-pane') || DEFAULT_PANE) === pane);
	if (!windows.length) {
		return;
	}
	const front = frontOf(desktop);
	const index = front ? windows.indexOf(front) : -1;
	activate(desktop, windows[(index + by + windows.length) % windows.length], true);
}

function menuKeys(event: KeyboardEvent, open: OpenMenu): void {
	const items = menuItems(open.menu);
	const at = items.indexOf(document.activeElement as HTMLElement);
	let next = -1;
	switch (event.key) {
		case 'ArrowDown':
			next = (at + 1) % items.length;
			break;
		case 'ArrowUp':
			next = (at - 1 + items.length) % items.length;
			break;
		case 'Home':
			next = 0;
			break;
		case 'End':
			next = items.length - 1;
			break;
		case 'Escape':
			event.preventDefault();
			closeMenu(true);
			return;
		case 'Tab':
			closeMenu(false);
			return;
		default:
			return;
	}
	event.preventDefault();
	items[next]?.focus();
}

/** Whether `target` is in a field that takes the arrow keys for its text. */
function writing(target: Element | null): boolean {
	const field = target?.closest(WRITABLE);
	return !!field && !(field instanceof HTMLInputElement && TEXTLESS.includes(field.type));
}

/** The focus come into a window, by Tab for example, brings it to the front. */
function focusin(event: FocusEvent): void {
	const target = event.target instanceof HTMLElement ? event.target : null;
	const window = windowOf(target);
	const desktop = desktopOf(window);
	if (!target || !window || !desktop) {
		return;
	}
	lastFocused.set(window, target);
	if (window !== frontOf(desktop)) {
		activate(desktop, window, false);
	}
}

function keydown(event: KeyboardEvent): void {
	if ((drag || taskbarDrag) && event.key === 'Escape') {
		event.preventDefault();
		endDrag(true);
		endTaskbarDrag(false);
		return;
	}
	if (openMenu && openMenu.menu.contains(event.target as Node)) {
		menuKeys(event, openMenu);
		return;
	}
	const target = event.target instanceof Element ? event.target : null;
	const desktop = desktopOf(target);
	if (!desktop || target?.closest('[data-desktop-dialog]')) {
		return;
	}
	const window = windowOf(target);
	if (event.key === 'F11' && window && !event.ctrlKey && !event.altKey && !event.metaKey) {
		event.preventDefault();
		maximize(desktop, window);
		return;
	}
	const opener = target?.closest<HTMLElement>(MENU_BUTTONS);
	if (opener && !openMenu && (event.key === 'ArrowDown' || event.key === 'ArrowUp') &&
		!event.ctrlKey && !event.altKey && !event.metaKey && (!window || opener.closest('header')?.parentElement === window)) {
		event.preventDefault();
		void action(desktop, opener, opener.getAttribute('data-action') ?? '');
		return;
	}
	if ((event.key === 'F6' || event.key === 'Tab') && event.ctrlKey && !event.altKey && !event.metaKey) {
		event.preventDefault();
		cycle(desktop, event.shiftKey ? -1 : 1);
		return;
	}
	const step = PANE_KEYS.get(event.key);
	if (step && event.ctrlKey && event.shiftKey && !event.altKey && !event.metaKey &&
		!writing(target) && paneButtons(desktop).length > 1) {
		event.preventDefault();
		nextPane(desktop, step);
		return;
	}
	const taskbar = taskbarOf(desktop);
	if (!taskbar?.contains(target)) {
		return;
	}
	const arrows: Record<string, Side> = { ArrowUp: 'top', ArrowDown: 'bottom', ArrowLeft: 'left', ArrowRight: 'right' };
	if (target?.closest('[data-action="grip"]') && arrows[event.key] && !event.ctrlKey && !event.altKey && !event.metaKey) {
		event.preventDefault();
		setSide(desktop, arrows[event.key]);
		taskbarOf(desktop)?.querySelector<HTMLElement>('[data-action="grip"]')?.focus();
		return;
	}
	const paneButton = target?.closest<HTMLElement>('.antilia-desktop-pane[data-pane]');
	if (paneButton && desktop.hasAttribute('data-editable-panes')) {
		const pane = paneButton.getAttribute('data-pane') ?? DEFAULT_PANE;
		if (event.key === 'F2') {
			event.preventDefault();
			void rename(desktop, pane);
			return;
		}
		if (event.key === 'Delete' && pane !== DEFAULT_PANE) {
			event.preventDefault();
			removePane(desktop, pane);
			return;
		}
	}
	if (event.key === 'Escape' && desktop.hasAttribute('data-expanded')) {
		event.preventDefault();
		expand(desktop, false);
	}
}

/** Whether a window that asks before it closes has changes. */
function unsaved(): boolean {
	return Array.from(document.querySelectorAll<HTMLElement>(DESKTOP))
		.flatMap(windowsOf)
		.some((window) => window.hasAttribute('data-asks') && !window.hasAttribute('data-closed') && modifiedIn(window));
}

function setUp(desktop: HTMLElement): void {
	windowsOf(desktop).forEach(place);
	const actives = stacked(desktop).filter((window) => window.hasAttribute('data-active'));
	if (actives.length > 1) {
		raise(desktop, actives[actives.length - 1]);
	}
	refresh(desktop);
}

/** Focuses a window the launcher opened, come in front while the focus is nowhere, as the menu it came from is gone. */
function focusLaunched(added: HTMLElement): void {
	const focused = document.activeElement;
	if (windowOf(added) === added && added.hasAttribute('data-launched') && added.hasAttribute('data-active')
		&& (focused === null || focused === document.body)) {
		added.focus({ preventScroll: true });
	}
}

function scan(root: ParentNode | Element): void {
	if (root instanceof HTMLElement) {
		const desktop = root.matches(DESKTOP) ? root : desktopOf(root);
		if (desktop) {
			setUp(desktop);
			focusLaunched(root);
		}
	}
	root.querySelectorAll<HTMLElement>(DESKTOP).forEach(setUp);
}

/** Calls `act` with window `key` of the desktop `id`, if the page has them. */
function onWindow(id: string, key: string, act: (desktop: HTMLElement, window: HTMLElement) => void): void {
	const desktop = document.getElementById(String(id));
	if (!desktop?.matches(DESKTOP)) {
		return;
	}
	const window = windowsOf(desktop).find((each) => keyOf(each) === String(key));
	if (window) {
		act(desktop, window);
	}
}

/** Brings window `key` of the desktop `id` to the front, for the server. */
function activateCall(id: string, key: string): void {
	onWindow(id, key, (desktop, window) => activate(desktop, window, true));
}

/** Closes window `key` of the desktop `id`, for the server, which knows: it asks and sends nothing. */
function closeCall(id: string, key: string): void {
	onWindow(id, key, shut);
}

function start(): void {
	document.addEventListener('click', click);
	document.addEventListener('dblclick', dblclick);
	document.addEventListener('pointerdown', pointerdown);
	document.addEventListener('pointermove', pointermove);
	document.addEventListener('pointerup', pointerup);
	document.addEventListener('pointercancel', pointerup);
	document.addEventListener('keydown', keydown);
	document.addEventListener('focusin', focusin);
	guardPage(unsaved);
	const bails = window.Bails;
	bails?.register('antilia-desktop-activate', activateCall as (...args: never[]) => unknown);
	bails?.register('antilia-desktop-close', closeCall as (...args: never[]) => unknown);
	bails?.onNodeAdded((added) => scan(added));
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE ?? '/ajax/call/done', () => scan(document));
	scan(document);
}

if (document.readyState === 'loading') {
	document.addEventListener('DOMContentLoaded', start, { once: true });
} else {
	start();
}
