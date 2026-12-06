/*
 * The drop-downs of antilia-widgets that the server renders (#229): Bails' own browser side, written anew, with no code
 * of Advanced Widgets.
 *
 * The server writes each drop-down whole, in a wrapper with data-antilia-dropdown: its <select>, which the form sends;
 * the button that shows the choice; the list, hidden, with its filter when it is long; and in a <template> the parts
 * this module copies as the choice changes: the value, the placeholder, a chip and the chip of the others. This module
 * opens the list by the button, its keys and the pointer, places it under the button or above it, filters it, and
 * moves its active option; a choice goes into the <select>, which sends its input and change events as the browser's
 * own would, so a form and the server's on_update take it as from any <select>. The <select> is kept out of sight and
 * out of the keyboard's way, and a <label> that names it gives the button its name and the focus.
 *
 * It writes no markup: it sets attributes and classes, text with textContent, the list's place through the CSSOM,
 * and copies the template's parts. A MutationObserver on each drop-down restores, idempotently, what an update takes
 * away: the list open, its active option, its filter and its place. A change the server refuses leaves the drop-down
 * as the server last took it. Without the client, or without script, the drop-downs are as the server rendered them.
 */

/** The attribute of a drop-down's wrapper. */
const HOST = 'data-antilia-dropdown';

/** The attribute of the wrapper that holds the classes the look gives the active option. */
const ACTIVE_CLASS = 'data-active-class';

/** The attribute of the wrapper that holds the text of the chip of the others, `{0}` standing for their number. */
const MORE = 'data-more';

/** The attribute of the wrapper that holds the label of a chip's x, `{0}` standing for the chip's text. */
const REMOVE = 'data-remove';

/** The class of the wrapper while its list is open. */
const OPEN = 'antilia-dropdown-open';

/** The class of the <select> kept out of sight. */
const NATIVE = 'antilia-dropdown-native';

/** The class of the button. */
const TOGGLE = 'antilia-dropdown-toggle';

/** The class of what the button shows. */
const VALUE = 'antilia-dropdown-value';

/** The class of the placeholder the button shows. */
const PLACEHOLDER = 'antilia-dropdown-placeholder';

/** The class of the list's box. */
const MENU = 'antilia-dropdown-menu';

/** The class of the filter. */
const FILTER = 'antilia-dropdown-filter';

/** The class of the listbox. */
const LIST = 'antilia-dropdown-list';

/** The class of a group of options. */
const GROUP = 'antilia-dropdown-group';

/** The class of the text of an option. */
const TEXT = 'antilia-dropdown-text';

/** The class of the text shown when the filter matches nothing. */
const EMPTY = 'antilia-dropdown-empty';

/** The class of a chip. */
const CHIP = 'antilia-chip';

/** The class of the text of a chip. */
const CHIP_TEXT = 'antilia-chip-text';

/** The class of a chip's x. */
const CHIP_REMOVE = 'antilia-chip-remove';

/** The class of the chip of the chosen options the button shows no chip of. */
const CHIP_MORE = 'antilia-chip-more';

/** The options of the listbox, each with the index of its <option>. */
const OPTIONS = '[role="option"][data-index]';

/** The number of chosen options the button shows a chip of, as the server does. */
const CHIPS = 3;

/** The parts of the template, in its order. */
const PART_VALUE = 0;
const PART_PLACEHOLDER = 1;
const PART_CHIP = 2;
const PART_MORE = 3;

/** The pixels kept between the list and the window's edges. */
const MARGIN = 8;

/** The pixels between the button and its list. */
const GAP = 4;

/** The options PageUp and PageDown move by. */
const PAGE = 10;

/** The milliseconds within which keys typed one after the other go into the same search. */
const TYPEAHEAD = 600;

/** The attributes an update may change that this module sets or reads. */
const WATCHED = [
	'hidden',
	'class',
	'style',
	'title',
	'tabindex',
	'disabled',
	'selected',
	'aria-hidden',
	'aria-label',
	'aria-labelledby',
	'aria-expanded',
	'aria-selected',
	'aria-activedescendant',
	'data-index',
	'id',
	HOST
];

/** The parts of a drop-down. */
interface Parts {
	select: HTMLSelectElement;
	toggle: HTMLButtonElement;
	menu: HTMLElement;
	filter: HTMLInputElement | null;
	list: HTMLElement;
	empty: HTMLElement | null;
	template: HTMLTemplateElement | null;
}

/** What this module keeps of a drop-down. */
interface Memory {
	/** Whether its list is open. */
	open: boolean;
	/** The index of the active option's <option>, or -1. */
	active: number;
	/** What the filter holds. */
	query: string;
	/** What was typed to search the options, and when last. */
	typed: string;
	typedAt: number;
	/** The values the server last took. */
	accepted: string[];
	/** The calls of its changes on their way. */
	pending: number;
	/** Whether one of them was refused. */
	refused: boolean;
}

/** What the client says of an Ajax call. */
interface Call {
	e: string;
	element: Element;
}

/** What this module keeps of the drop-downs, by the id of their elements, or by the elements without one. */
const memories = new Map<string | HTMLElement, Memory>();

/** The watchers of the drop-downs' elements. */
const observers = new WeakMap<HTMLElement, MutationObserver>();

/** The values each change of a drop-down sent, by its call. */
const sent = new WeakMap<object, string[]>();

/** The calls of changes the server took. */
const taken = new WeakSet<object>();

/** The drop-down whose list is open, if any: one at a time. */
let current: HTMLElement | null = null;

function keyOf(host: HTMLElement): string | HTMLElement {
	return host.id || host;
}

/** The drop-down `element` is in, if any. */
function hostOf(element: Element | null): HTMLElement | null {
	return element?.closest<HTMLElement>(`[${HOST}]`) ?? null;
}

function partsOf(host: HTMLElement): Parts | null {
	const select = host.querySelector<HTMLSelectElement>(`:scope > select.${NATIVE}`);
	const toggle = host.querySelector<HTMLButtonElement>(`:scope > button.${TOGGLE}`);
	const menu = host.querySelector<HTMLElement>(`:scope > .${MENU}`);
	const list = menu?.querySelector<HTMLElement>(`.${LIST}`) ?? null;
	if (!select || !toggle || !menu || !list) {
		return null;
	}
	return {
		select,
		toggle,
		menu,
		list,
		filter: menu.querySelector<HTMLInputElement>(`:scope > input.${FILTER}`),
		empty: menu.querySelector<HTMLElement>(`:scope > .${EMPTY}`),
		template: host.querySelector<HTMLTemplateElement>(':scope > template')
	};
}

function memoryOf(host: HTMLElement): Memory {
	const key = keyOf(host);
	let memory = memories.get(key);
	if (!memory) {
		const parts = partsOf(host);
		memory = {
			open: false,
			active: -1,
			query: '',
			typed: '',
			typedAt: 0,
			accepted: parts ? values(parts.select) : [],
			pending: 0,
			refused: false
		};
		memories.set(key, memory);
	}
	return memory;
}

/** Sets `name` to `value`, or removes it for null, unless it is so already. */
function set(element: Element, name: string, value: string | null): void {
	if (value === null) {
		if (element.hasAttribute(name)) {
			element.removeAttribute(name);
		}
	} else if (element.getAttribute(name) !== value) {
		element.setAttribute(name, value);
	}
}

/** Sets or removes the CSSOM property `name` of `element`, unless it is so already. */
function style(element: HTMLElement, name: string, value: string | null): void {
	if (value === null) {
		if (element.style.getPropertyValue(name) !== '') {
			element.style.removeProperty(name);
		}
	} else if (element.style.getPropertyValue(name) !== value) {
		element.style.setProperty(name, value);
	}
	if (element.style.length === 0 && element.hasAttribute('style')) {
		element.removeAttribute('style');
	}
}

function toggleClasses(element: Element, classes: string[], on: boolean): void {
	for (const name of classes) {
		if (element.classList.contains(name) !== on) {
			element.classList.toggle(name, on);
		}
	}
}

/** The values of the chosen options of `select`. */
function values(select: HTMLSelectElement): string[] {
	return Array.from(select.selectedOptions, (option) => option.value);
}

/** The indexes of the chosen options of `select`. */
function chosen(select: HTMLSelectElement): number[] {
	const indexes: number[] = [];
	Array.from(select.options).forEach((option, index) => {
		if (option.selected) {
			indexes.push(index);
		}
	});
	return indexes;
}

/** The listbox's options. */
function items(parts: Parts): HTMLElement[] {
	return Array.from(parts.list.querySelectorAll<HTMLElement>(OPTIONS));
}

function indexOf(item: Element): number {
	return Number(item.getAttribute('data-index'));
}

function itemAt(parts: Parts, index: number): HTMLElement | null {
	return items(parts).find((item) => indexOf(item) === index) ?? null;
}

/** The text of the listbox's option, as the server wrote it. */
function textOf(item: Element | null): string {
	return item?.querySelector(`.${TEXT}`)?.textContent ?? '';
}

/** Whether the option can be the active one and chosen: shown by the filter, and not disabled. */
function usable(parts: Parts, item: HTMLElement): boolean {
	const option = parts.select.options[indexOf(item)];
	return !item.hidden && item.getAttribute('aria-disabled') !== 'true' && option !== undefined && !option.disabled;
}

/** Text folded for a search: no case, no accents. */
function fold(text: string): string {
	return text.normalize('NFD').replace(/\p{M}/gu, '').toLocaleLowerCase();
}

/** `text` with `{0}` in it standing for `value`. */
function fill(text: string, value: string): string {
	return text.replace('{0}', () => value);
}

/** A copy of the template's part at `at`. */
function partOf(parts: Parts, at: number): HTMLElement | null {
	const part = parts.template?.content.children[at];
	return part instanceof HTMLElement ? (document.importNode(part, true) as HTMLElement) : null;
}

/**
 * Whether what the button shows, `value`, is the choice `labels`: the placeholder for none, the label of one, or the
 * chips of several.
 */
function shows(host: HTMLElement, value: HTMLElement, labels: [number, string][], multiple: boolean): boolean {
	const placeholder = value.classList.contains(PLACEHOLDER);
	if (labels.length === 0) {
		return placeholder;
	}
	if (placeholder) {
		return false;
	}
	if (!multiple) {
		return value.childElementCount === 0 && value.textContent === labels[0][1];
	}
	const chips = Array.from(value.children);
	const wanted = labels.slice(0, CHIPS);
	const more = labels.length - wanted.length;
	if (chips.length !== wanted.length + (more > 0 ? 1 : 0)) {
		return false;
	}
	const same = wanted.every(([index, label], at) => {
		const chip = chips[at];
		return (
			!chip.classList.contains(CHIP_MORE) &&
			chip.getAttribute('data-index') === String(index) &&
			chip.querySelector(`.${CHIP_TEXT}`)?.textContent === label
		);
	});
	if (!same || more === 0) {
		return same;
	}
	const last = chips[chips.length - 1];
	return (
		last.classList.contains(CHIP_MORE) &&
		last.querySelector(`.${CHIP_TEXT}`)?.textContent === fill(host.getAttribute(MORE) ?? '', String(more))
	);
}

/** What the button shows of the choice `labels`, copied from the template's parts. */
function drawn(host: HTMLElement, parts: Parts, labels: [number, string][], multiple: boolean): HTMLElement | null {
	if (labels.length === 0) {
		return partOf(parts, PART_PLACEHOLDER);
	}
	const value = partOf(parts, PART_VALUE);
	if (!value) {
		return null;
	}
	if (!multiple) {
		value.textContent = labels[0][1];
		return value;
	}
	const remove = host.getAttribute(REMOVE) ?? '';
	for (const [index, label] of labels.slice(0, CHIPS)) {
		const chip = partOf(parts, PART_CHIP);
		if (!chip) {
			return null;
		}
		chip.setAttribute('data-index', String(index));
		const text = chip.querySelector(`.${CHIP_TEXT}`);
		if (text) {
			text.textContent = label;
		}
		const x = chip.querySelector(`.${CHIP_REMOVE}`);
		if (x) {
			x.setAttribute('aria-label', fill(remove, label));
			x.setAttribute('title', fill(remove, label));
		}
		value.append(chip);
	}
	if (labels.length > CHIPS) {
		const more = partOf(parts, PART_MORE);
		const text = more?.querySelector(`.${CHIP_TEXT}`);
		if (more && text) {
			text.textContent = fill(host.getAttribute(MORE) ?? '', String(labels.length - CHIPS));
			value.append(more);
		}
	}
	return value;
}

/** Shows the choice of the <select> in the button and in the listbox. */
function draw(host: HTMLElement, parts: Parts): void {
	const { select, toggle } = parts;
	const indexes = chosen(select);
	const byIndex = new Map<number, HTMLElement>();
	for (const item of items(parts)) {
		byIndex.set(indexOf(item), item);
		set(item, 'aria-selected', indexes.includes(indexOf(item)) ? 'true' : 'false');
	}
	const labels: [number, string][] = [];
	for (const index of indexes) {
		const label = textOf(byIndex.get(index) ?? null);
		if (label !== '') {
			labels.push([index, label]);
		}
	}
	set(toggle, 'title', labels.length > 0 ? labels.map(([, label]) => label).join(', ') : null);
	const value = toggle.querySelector<HTMLElement>(`:scope > .${VALUE}`);
	if (value && shows(host, value, labels, select.multiple)) {
		return;
	}
	const next = drawn(host, parts, labels, select.multiple);
	if (!next) {
		return;
	}
	if (value) {
		value.replaceWith(next);
	} else {
		toggle.prepend(next);
	}
}

/**
 * Gives the button and the listbox the name of the <select>'s labels: by their ids when they all have one and none
 * holds the drop-down, else by their own text, without the drop-down's.
 */
function name(host: HTMLElement, parts: Parts): void {
	const labels = Array.from(parts.select.labels ?? []);
	if (labels.length === 0) {
		return;
	}
	if (labels.every((label) => label.id !== '' && !label.contains(host))) {
		const ids = labels.map((label) => label.id).join(' ');
		for (const element of [parts.toggle, parts.list]) {
			set(element, 'aria-labelledby', ids);
			set(element, 'aria-label', null);
		}
		return;
	}
	const text = labels
		.map((label) => ownText(label, host))
		.filter((text) => text !== '')
		.join(' ');
	for (const element of [parts.toggle, parts.list]) {
		if (!element.hasAttribute('aria-labelledby') && text !== '') {
			set(element, 'aria-label', text);
		}
	}
}

/** The text of `label` outside `host`, its spaces folded. */
function ownText(label: HTMLLabelElement, host: HTMLElement): string {
	const walker = document.createTreeWalker(label, NodeFilter.SHOW_TEXT);
	const texts: string[] = [];
	for (let node = walker.nextNode(); node; node = walker.nextNode()) {
		if (!host.contains(node)) {
			texts.push(node.textContent ?? '');
		}
	}
	return texts.join('').replace(/\s+/g, ' ').trim();
}

/** Shows the options whose text holds `query`, the groups that keep one, and the text when none does. */
function filter(parts: Parts, query: string): void {
	const needle = fold(query.trim());
	let any = false;
	for (const item of items(parts)) {
		const match = needle === '' || fold(textOf(item)).includes(needle);
		if (item.hidden === match) {
			item.hidden = !match;
		}
		any ||= match;
	}
	for (const group of parts.list.querySelectorAll<HTMLElement>(`.${GROUP}`)) {
		const shown = Array.from(group.querySelectorAll<HTMLElement>(OPTIONS)).some((item) => !item.hidden);
		if (group.hidden === shown) {
			group.hidden = !shown;
		}
	}
	if (parts.empty && parts.empty.hidden === !any) {
		parts.empty.hidden = any;
	}
}

/** Places the open list under the button, or above it where there is more room, inside the window. */
function place(parts: Parts): void {
	const { toggle, menu, list } = parts;
	const button = toggle.getBoundingClientRect();
	style(menu, 'min-width', `${button.width}px`);
	style(list, 'max-height', null);
	let box = menu.getBoundingClientRect();
	const below = window.innerHeight - button.bottom - GAP - MARGIN;
	const above = button.top - GAP - MARGIN;
	const up = box.height > below && above > below;
	const room = up ? above : below;
	if (box.height > room && list.clientHeight > 0) {
		style(list, 'max-height', `${Math.max(list.clientHeight - (box.height - room), 0)}px`);
		box = menu.getBoundingClientRect();
	}
	const top = up ? button.top - GAP - box.height : button.bottom + GAP;
	const left = Math.max(MARGIN, Math.min(button.left, window.innerWidth - MARGIN - box.width));
	style(menu, 'left', `${left}px`);
	style(menu, 'top', `${top}px`);
}

/** Shows the drop-down as this module keeps it: its list open or closed, filtered and placed, its active option. */
function restore(host: HTMLElement): void {
	const parts = partsOf(host);
	if (!parts) {
		return;
	}
	const memory = memoryOf(host);
	const { select, toggle, menu, filter: field, list } = parts;
	set(select, 'tabindex', '-1');
	set(select, 'aria-hidden', 'true');
	name(host, parts);
	draw(host, parts);
	const open = memory.open && !toggle.disabled && host.isConnected;
	if (!open && memory.open) {
		memory.open = false;
		if (current === host) {
			current = null;
		}
	}
	if (host.classList.contains(OPEN) !== open) {
		host.classList.toggle(OPEN, open);
	}
	set(toggle, 'aria-expanded', open ? 'true' : 'false');
	if (field && field.value !== (open ? memory.query : '')) {
		field.value = open ? memory.query : '';
	}
	filter(parts, open ? memory.query : '');
	if (open) {
		if (menu.hidden) {
			menu.hidden = false;
		}
		if (menu.hasAttribute('popover') && !menu.matches(':popover-open')) {
			menu.showPopover();
		}
		place(parts);
	} else {
		if (menu.hasAttribute('popover') && menu.matches(':popover-open')) {
			menu.hidePopover();
		}
		if (!menu.hidden) {
			menu.hidden = true;
		}
		for (const name of ['min-width', 'left', 'top']) {
			style(menu, name, null);
		}
		style(list, 'max-height', null);
	}
	const item = open && memory.active >= 0 ? itemAt(parts, memory.active) : null;
	const active = item && usable(parts, item) ? item : null;
	const classes = (host.getAttribute(ACTIVE_CLASS) ?? '').split(/\s+/).filter((name) => name !== '');
	for (const each of items(parts)) {
		toggleClasses(each, classes, each === active);
	}
	const holder = field ?? list;
	set(holder, 'aria-activedescendant', active?.id || null);
	if (field) {
		set(list, 'aria-activedescendant', null);
	}
	observers.get(host)?.takeRecords();
}

/** Makes the option at `index` the active one, and shows it. */
function activate(host: HTMLElement, parts: Parts, index: number): void {
	memoryOf(host).active = index;
	restore(host);
	itemAt(parts, index)?.scrollIntoView({ block: 'nearest' });
}

/** The index of the option the list opens at: the chosen one, else the first or the last it can choose. */
function openingAt(parts: Parts, last: boolean): number {
	const options = items(parts).filter((item) => usable(parts, item));
	const chosenItem = options.find((item) => parts.select.options[indexOf(item)]?.selected);
	const item = chosenItem ?? (last ? options[options.length - 1] : options[0]);
	return item ? indexOf(item) : -1;
}

/** Opens the list of the drop-down, its option at `index` active, and gives the focus to its filter or its list. */
function open(host: HTMLElement, parts: Parts, index: number): void {
	if (parts.toggle.disabled) {
		return;
	}
	if (current && current !== host) {
		close(current, false);
	}
	const memory = memoryOf(host);
	memory.open = true;
	memory.query = '';
	current = host;
	activate(host, parts, index);
	(parts.filter ?? parts.list).focus({ preventScroll: true });
}

/** Closes the list of the drop-down, and gives the focus back to its button if `focus`. */
function close(host: HTMLElement, focus: boolean): void {
	const memory = memoryOf(host);
	memory.open = false;
	memory.query = '';
	memory.active = -1;
	if (current === host) {
		current = null;
	}
	restore(host);
	if (focus) {
		partsOf(host)?.toggle.focus({ preventScroll: true });
	}
}

/** Sends the <select>'s input and change events, as the browser does when the user changes it. */
function changed(select: HTMLSelectElement): void {
	select.dispatchEvent(new Event('input', { bubbles: true }));
	select.dispatchEvent(new Event('change', { bubbles: true }));
}

/** Chooses the option at `index`: the one choice, which closes the list; or one more of several, or one less. */
function pick(host: HTMLElement, parts: Parts, index: number): void {
	const { select } = parts;
	const option = select.options[index];
	const item = itemAt(parts, index);
	if (!option || !item || !usable(parts, item)) {
		return;
	}
	const before = values(select).join('\0');
	if (select.multiple) {
		option.selected = !option.selected;
	} else {
		option.selected = true;
	}
	const after = values(select).join('\0');
	draw(host, parts);
	if (before !== after) {
		changed(select);
	}
	if (select.multiple) {
		activate(host, parts, index);
	} else {
		close(host, true);
	}
}

/** Leaves out the chosen option at `index` of a drop-down of several, as its chip's x. */
function leaveOut(host: HTMLElement, parts: Parts, index: number): void {
	const option = parts.select.options[index];
	if (!option?.selected || parts.toggle.disabled) {
		return;
	}
	option.selected = false;
	draw(host, parts);
	changed(parts.select);
	restore(host);
}

/** Moves the active option by `by` among those it can choose, or to the first or the last. */
function move(host: HTMLElement, parts: Parts, by: number | 'first' | 'last'): void {
	const options = items(parts).filter((item) => usable(parts, item));
	if (options.length === 0) {
		return;
	}
	const memory = memoryOf(host);
	const at = options.findIndex((item) => indexOf(item) === memory.active);
	let next: number;
	if (by === 'first') {
		next = 0;
	} else if (by === 'last') {
		next = options.length - 1;
	} else if (at < 0) {
		next = by > 0 ? 0 : options.length - 1;
	} else {
		next = Math.max(0, Math.min(options.length - 1, at + by));
	}
	activate(host, parts, indexOf(options[next]));
}

/** Makes the next option whose text starts with what was typed the active one, opening the list. */
function typeahead(host: HTMLElement, parts: Parts, key: string): void {
	const memory = memoryOf(host);
	const now = Date.now();
	memory.typed = now - memory.typedAt > TYPEAHEAD ? key : memory.typed + key;
	memory.typedAt = now;
	const typed = fold(memory.typed);
	const repeated = typed.length > 1 && [...typed].every((char) => char === typed[0]);
	const needle = repeated ? typed[0] : typed;
	const options = items(parts).filter((item) => usable(parts, item));
	const at = options.findIndex((item) => indexOf(item) === memory.active);
	const from = repeated || typed.length === 1 ? at + 1 : Math.max(at, 0);
	const ordered = [...options.slice(from), ...options.slice(0, from)];
	const found = ordered.find((item) => fold(textOf(item)).startsWith(needle));
	if (!memory.open) {
		open(host, parts, found ? indexOf(found) : openingAt(parts, false));
	} else if (found) {
		activate(host, parts, indexOf(found));
	}
}

/** Whether the key types a character, with no key that makes it a shortcut. */
function printable(event: KeyboardEvent): boolean {
	return event.key.length === 1 && event.key !== ' ' && !event.ctrlKey && !event.metaKey && !event.altKey;
}

/** The keys of the button, while the list is closed. */
function buttonKey(event: KeyboardEvent, host: HTMLElement, parts: Parts): void {
	const { select } = parts;
	switch (event.key) {
		case 'ArrowDown':
			open(host, parts, openingAt(parts, false));
			break;
		case 'ArrowUp':
			open(host, parts, openingAt(parts, true));
			break;
		case 'Backspace':
		case 'Delete': {
			const indexes = chosen(select);
			if (!select.multiple || indexes.length === 0) {
				return;
			}
			leaveOut(host, parts, indexes[indexes.length - 1]);
			break;
		}
		default:
			if (!printable(event)) {
				return;
			}
			if (parts.filter) {
				open(host, parts, openingAt(parts, false));
				typed(host, parts, event.key);
			} else {
				typeahead(host, parts, event.key);
			}
	}
	event.preventDefault();
}

/** Puts `text` into the filter of an open list, as if typed. */
function typed(host: HTMLElement, parts: Parts, text: string): void {
	if (!parts.filter) {
		return;
	}
	parts.filter.value = text;
	searched(host, parts);
}

/** The filter changed: the list shows what matches it, and its first option is the active one. */
function searched(host: HTMLElement, parts: Parts): void {
	const memory = memoryOf(host);
	memory.query = parts.filter?.value ?? '';
	filter(parts, memory.query);
	const first = items(parts).find((item) => usable(parts, item));
	activate(host, parts, first ? indexOf(first) : -1);
}

/** The keys of the open list, in its filter or on its listbox. */
function listKey(event: KeyboardEvent, host: HTMLElement, parts: Parts, inFilter: boolean): void {
	const memory = memoryOf(host);
	switch (event.key) {
		case 'ArrowDown':
			move(host, parts, 1);
			break;
		case 'ArrowUp':
			if (event.altKey) {
				close(host, true);
			} else {
				move(host, parts, -1);
			}
			break;
		case 'PageDown':
			move(host, parts, PAGE);
			break;
		case 'PageUp':
			move(host, parts, -PAGE);
			break;
		case 'Home':
		case 'End':
			// In the filter, they move its caret.
			if (inFilter) {
				return;
			}
			move(host, parts, event.key === 'Home' ? 'first' : 'last');
			break;
		case 'Enter':
			if (memory.active >= 0) {
				pick(host, parts, memory.active);
			}
			break;
		case ' ':
			// In the filter, a space is typed.
			if (inFilter) {
				return;
			}
			if (memory.active >= 0) {
				pick(host, parts, memory.active);
			}
			break;
		case 'Escape':
			close(host, true);
			break;
		case 'Tab':
			// The focus goes on from the button, as the list closes: to the field after it, or before it.
			parts.toggle.focus({ preventScroll: true });
			close(host, false);
			return;
		default:
			if (inFilter || !printable(event)) {
				return;
			}
			typeahead(host, parts, event.key);
	}
	event.preventDefault();
}

document.addEventListener('keydown', (event) => {
	if (event.defaultPrevented || event.isComposing) {
		return;
	}
	const target = event.target;
	const host = target instanceof Element ? hostOf(target) : null;
	const parts = host && partsOf(host);
	if (!host || !parts || parts.toggle.disabled) {
		return;
	}
	const memory = memoryOf(host);
	if (memory.open && (target === parts.filter || target === parts.list)) {
		listKey(event, host, parts, target === parts.filter);
	} else if (target === parts.toggle && !memory.open) {
		buttonKey(event, host, parts);
	}
});

// The filter is this module's own: its input and change events are not the drop-down's, so they go no further than the
// document, where the client would send them as the drop-down's events, with no value.
for (const type of ['input', 'change']) {
	document.addEventListener(
		type,
		(event) => {
			const target = event.target;
			const host = target instanceof HTMLInputElement && target.classList.contains(FILTER) ? hostOf(target) : null;
			const parts = host && partsOf(host);
			if (!host || !parts || target !== parts.filter) {
				return;
			}
			event.stopPropagation();
			if (type === 'input' && memoryOf(host).open) {
				searched(host, parts);
			}
		},
		true
	);
}

document.addEventListener('click', (event) => {
	const target = event.target instanceof Element ? event.target : null;
	const host = hostOf(target);
	const parts = host && partsOf(host);
	if (!host || !parts || !target) {
		return;
	}
	if (parts.toggle.contains(target)) {
		event.preventDefault();
		const x = target.closest(`.${CHIP_REMOVE}`);
		const chip = x?.closest(`.${CHIP}`);
		if (x && chip && parts.select.multiple) {
			leaveOut(host, parts, Number(chip.getAttribute('data-index')));
			return;
		}
		if (memoryOf(host).open) {
			close(host, true);
		} else {
			open(host, parts, openingAt(parts, false));
		}
		return;
	}
	const item = target.closest<HTMLElement>(OPTIONS);
	if (item && parts.list.contains(item) && memoryOf(host).open) {
		event.preventDefault();
		pick(host, parts, indexOf(item));
	}
});

// The focus stays in the filter or the list while an option is pressed.
document.addEventListener('mousedown', (event) => {
	const target = event.target instanceof Element ? event.target : null;
	const host = hostOf(target);
	const parts = host && partsOf(host);
	if (parts && target && parts.menu.contains(target) && target !== parts.filter) {
		event.preventDefault();
	}
});

// The pointer makes the option it rests on the active one.
document.addEventListener('pointermove', (event) => {
	const target = event.target instanceof Element ? event.target : null;
	const item = target?.closest<HTMLElement>(OPTIONS);
	const host = item ? hostOf(item) : null;
	const parts = host && partsOf(host);
	if (!host || !parts || !item || !memoryOf(host).open || !usable(parts, item)) {
		return;
	}
	if (memoryOf(host).active !== indexOf(item)) {
		memoryOf(host).active = indexOf(item);
		restore(host);
	}
});

// A press outside the open list's drop-down closes it.
document.addEventListener(
	'pointerdown',
	(event) => {
		if (current && !(event.target instanceof Node && current.contains(event.target))) {
			close(current, false);
		}
	},
	true
);

// A <label> pressed passes a click on to its <select>, on which browsers open their own list of it, over the drop-down
// and taking the keys: the <select> opens nothing, and the focus the <label> gave it goes to the drop-down's button.
document.addEventListener(
	'click',
	(event) => {
		const target = event.target;
		if (target instanceof HTMLSelectElement && target.classList.contains(NATIVE) && hostOf(target)) {
			event.preventDefault();
		}
	},
	true
);

// The focus that leaves a drop-down closes its list; the focus a <label> gives its <select> goes to its button.
document.addEventListener('focusin', (event) => {
	const target = event.target;
	if (target instanceof HTMLSelectElement && target.classList.contains(NATIVE)) {
		const parts = hostOf(target) && partsOf(hostOf(target) as HTMLElement);
		if (parts && !parts.toggle.disabled) {
			parts.toggle.focus({ preventScroll: true });
		}
		return;
	}
	if (current && !(target instanceof Node && current.contains(target))) {
		close(current, false);
	}
});

// A form reset gives its <select>s back their chosen options without an event: their drop-downs show them.
document.addEventListener('reset', (event) => {
	const form = event.target;
	if (!(form instanceof HTMLFormElement)) {
		return;
	}
	setTimeout(() => {
		for (const host of form.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
			restore(host);
		}
	});
});

for (const type of ['scroll', 'resize']) {
	window.addEventListener(
		type,
		() => {
			const parts = current && partsOf(current);
			if (parts && memoryOf(current as HTMLElement).open) {
				place(parts);
			}
		},
		{ capture: true, passive: true }
	);
}

/** Watches the drop-down's element, and shows it as this module keeps it. */
function start(host: HTMLElement): void {
	if (!observers.has(host)) {
		const observer = new MutationObserver((records) => {
			const memory = memoryOf(host);
			const parts = partsOf(host);
			// The server wrote other choices, or other chosen ones: they are those it took.
			if (parts && memory.pending === 0 && records.some((record) => parts.select.contains(record.target))) {
				memory.accepted = Array.from(parts.select.options)
					.filter((option) => option.defaultSelected)
					.map((option) => option.value);
			}
			restore(host);
		});
		observer.observe(host, {
			subtree: true,
			childList: true,
			characterData: true,
			attributes: true,
			attributeFilter: WATCHED
		});
		observers.set(host, observer);
	}
	memoryOf(host);
	restore(host);
}

/** Starts the drop-downs an update put into the page. */
function added(element: Element): void {
	const around = hostOf(element);
	if (around) {
		start(around);
	}
	for (const host of element.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
		start(host);
	}
}

/** Stops the drop-downs an update takes out of the page; one written again with its id keeps what this module kept. */
function removing(element: Element): void {
	const hosts = element.hasAttribute(HOST)
		? [element as HTMLElement]
		: Array.from(element.querySelectorAll<HTMLElement>(`[${HOST}]`));
	for (const host of hosts) {
		observers.get(host)?.disconnect();
		observers.delete(host);
		if (current === host) {
			current = null;
		}
		queueMicrotask(() => {
			const key = keyOf(host);
			const again = typeof key === 'string' ? document.getElementById(key) : null;
			if (again?.hasAttribute(HOST)) {
				if (memories.get(key)?.open) {
					current = again;
				}
			} else {
				memories.delete(key);
			}
		});
	}
}

/** The drop-down whose change the call sends, if any. */
function changing(call: Call): HTMLElement | null {
	if (call?.e !== 'change' || !(call.element instanceof Element)) {
		return null;
	}
	const host = call.element.hasAttribute(HOST) ? (call.element as HTMLElement) : hostOf(call.element);
	return host;
}

/** A change is sent: what it sends is kept, to be what the server took. */
function init(_event: unknown, call: Call): void {
	const host = changing(call);
	const parts = host && partsOf(host);
	if (host && parts) {
		sent.set(call, values(parts.select));
		memoryOf(host).pending += 1;
	}
}

function success(_event: unknown, call: Call): void {
	if (sent.has(call)) {
		taken.add(call);
	}
}

/** A change is over: when none other is on its way and one was refused, the drop-down shows what the server took. */
function done(_event: unknown, call: Call): void {
	const host = changing(call);
	const kept = sent.get(call);
	if (!host || !kept) {
		return;
	}
	const memory = memoryOf(host);
	memory.pending = Math.max(0, memory.pending - 1);
	if (taken.has(call)) {
		memory.accepted = kept;
	} else {
		memory.refused = true;
	}
	if (memory.pending > 0 || !memory.refused) {
		return;
	}
	memory.refused = false;
	const parts = partsOf(host);
	if (!parts) {
		return;
	}
	for (const option of parts.select.options) {
		option.selected = memory.accepted.includes(option.value);
	}
	restore(host);
}

// The client is loaded before the widgets' modules; without it, the drop-downs still open and choose, and a form
// sends their <select>s.
const client = window.Bails;
if (client) {
	const { Topic } = client.Event;
	client.Event.subscribe(Topic.AJAX_CALL_INIT, init);
	client.Event.subscribe(Topic.AJAX_CALL_SUCCESS, success);
	client.Event.subscribe(Topic.AJAX_CALL_DONE, done);
	client.onNodeAdded(added);
	client.onNodeRemoving(removing);
}
for (const host of document.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
	start(host);
}
