/*
 * The split panels of antilia-widgets (#115), Bails' own module: it sizes each panel's panes as the server says,
 * through custom properties set by the CSSOM, moves the divider as it is dragged by a mouse, a pen or a finger, or by
 * its keys, takes it back on a double click, collapses a pane and restores it by the divider's buttons or Enter,
 * stacks the panes of a narrow panel, and sends where the divider is and which pane is collapsed as the panel's split
 * event once the user changed them; again after each Ajax call, which may write a panel anew.
 */

/** A split panel, the component's element. */
const PANEL = '[data-antilia-split]';

/** A size as the server writes it. */
const SIZE_PATTERN = /^(\d{1,6}(?:\.\d{1,2})?)(%|px)$/;

/** A width in pixels as the server writes it. */
const PIXELS_PATTERN = /^\d{1,6}$/;

/** How far an arrow key moves the divider where the panel says nothing, in percent. */
const STEP = 5;

type Unit = '%' | 'px';

interface Length {
	value: number;
	unit: Unit;
}

type Pane = 'first' | 'second';

interface Drag {
	panel: HTMLElement;
	pointer: number;
	/** Where the pointer took the divider, from the divider's start. */
	grip: number;
	/** Where the pointer was pressed, until it moves from there. */
	from: number | null;
}

let drag: Drag | null = null;

/** The panels watched for their width, those that stack. */
const watched = new WeakSet<HTMLElement>();

const observer =
	typeof ResizeObserver === 'undefined'
		? null
		: new ResizeObserver((entries) => {
				for (const entry of entries) {
					if (entry.target instanceof HTMLElement) {
						stack(entry.target);
					}
				}
			});

function length(text: string | null): Length | null {
	const match = SIZE_PATTERN.exec(text ?? '');
	if (!match) {
		return null;
	}
	const value = Number(match[1]);
	const unit = match[2] as Unit;
	return unit === '%' && value > 100 ? null : { value, unit };
}

function written(size: Length): string {
	return `${Math.round(size.value * 100) / 100}${size.unit}`;
}

function horizontal(panel: HTMLElement): boolean {
	return panel.getAttribute('data-antilia-split') !== 'vertical';
}

function part(panel: HTMLElement, name: string): HTMLElement | null {
	for (const child of Array.from(panel.children)) {
		if (child instanceof HTMLElement && child.classList.contains(`antilia-split-${name}`)) {
			return child;
		}
	}
	return null;
}

function dividerOf(panel: HTMLElement): HTMLElement | null {
	return part(panel, 'divider');
}

function panelOf(target: EventTarget | null): HTMLElement | null {
	const divider = target instanceof Element ? target.closest('.antilia-split-divider') : null;
	const panel = divider?.parentElement;
	return panel instanceof HTMLElement && panel.matches(PANEL) && dividerOf(panel) === divider ? panel : null;
}

function resizable(panel: HTMLElement): boolean {
	return !panel.classList.contains('antilia-split-fixed') && !panel.classList.contains('antilia-split-stacked');
}

function collapsible(panel: HTMLElement): boolean {
	return panel.hasAttribute('data-antilia-collapsed');
}

/** The pixels the panes share: the panel's inner size less the divider's. */
function room(panel: HTMLElement): number {
	const divider = dividerOf(panel);
	const inner = horizontal(panel) ? panel.clientWidth : panel.clientHeight;
	const taken = divider ? (horizontal(panel) ? divider.offsetWidth : divider.offsetHeight) : 0;
	return Math.max(0, inner - taken);
}

function pixelsOf(size: Length, total: number): number {
	return size.unit === 'px' ? size.value : (size.value / 100) * total;
}

function position(panel: HTMLElement): Length {
	return length(panel.getAttribute('data-antilia-shown')) ?? length(panel.getAttribute('data-antilia-position')) ?? { value: 50, unit: '%' };
}

function collapsed(panel: HTMLElement): Pane | null {
	const value = panel.getAttribute('data-antilia-collapsed-shown') ?? panel.getAttribute('data-antilia-collapsed');
	return value === 'first' || value === 'second' ? value : null;
}

/** Where the divider shows, at an end while a pane is collapsed. */
function shownAt(panel: HTMLElement): Length {
	const size = position(panel);
	const pane = collapsed(panel);
	if (pane === null) {
		return size;
	}
	return { value: pane === 'first' ? 0 : size.unit === 'px' ? room(panel) : 100, unit: size.unit };
}

/** The position within the panel's limits, in the unit of `size`. */
function clamp(panel: HTMLElement, size: Length): Length {
	const total = room(panel);
	if (total <= 0) {
		return size;
	}
	const min = length(panel.getAttribute('data-antilia-min'));
	const max = length(panel.getAttribute('data-antilia-max'));
	const minSecond = length(panel.getAttribute('data-antilia-min-second'));
	let pixels = pixelsOf(size, total);
	const highest = Math.min(max ? pixelsOf(max, total) : total, total - (minSecond ? pixelsOf(minSecond, total) : 0));
	pixels = Math.min(pixels, highest);
	pixels = Math.max(pixels, min ? pixelsOf(min, total) : 0, 0);
	return size.unit === 'px'
		? { value: Math.round(pixels), unit: 'px' }
		: { value: Math.round((pixels / total) * 10000) / 100, unit: '%' };
}

function apply(panel: HTMLElement, size: Length, pane: Pane | null): void {
	const style = panel.style;
	const pixels = size.unit === 'px';
	panel.classList.toggle('antilia-split-pixels', pixels);
	if (pixels) {
		style.setProperty('--antilia-split-first-size', written(size));
		style.removeProperty('--antilia-split-first');
		style.removeProperty('--antilia-split-second');
	} else {
		style.removeProperty('--antilia-split-first-size');
		style.setProperty('--antilia-split-first', String(size.value));
		style.setProperty('--antilia-split-second', String(Math.round((100 - size.value) * 100) / 100));
	}
	// Set on each panel, never left out: a panel inside another would inherit the outer one's. The style sheet keeps
	// those in pixels, and with a position in pixels those in percent too; within the shares, clamp() keeps the others.
	for (const [name, attribute, none] of [
		['--antilia-split-first-min', 'data-antilia-min', '0'],
		['--antilia-split-first-max', 'data-antilia-max', 'none'],
		['--antilia-split-second-min', 'data-antilia-min-second', '0']
	]) {
		const limit = length(panel.getAttribute(attribute));
		style.setProperty(name, limit && limit.value > 0 && (limit.unit === 'px' || pixels) ? written(limit) : none);
	}
	panel.setAttribute('data-antilia-shown', written(size));
	if (collapsible(panel)) {
		panel.setAttribute('data-antilia-collapsed-shown', pane ?? '');
		panel.classList.toggle('antilia-split-collapsed-first', pane === 'first');
		panel.classList.toggle('antilia-split-collapsed-second', pane === 'second');
	}
	describe(panel);
}

function describe(panel: HTMLElement): void {
	const divider = dividerOf(panel);
	if (!divider) {
		return;
	}
	const pane = collapsed(panel);
	if (resizable(panel) && divider.hasAttribute('tabindex')) {
		const total = room(panel);
		const shown = pane === 'first' ? 0 : pane === 'second' ? 100 : total > 0 ? (pixelsOf(position(panel), total) / total) * 100 : 50;
		divider.setAttribute('aria-valuenow', String(Math.round(shown)));
	}
	const stacked = panel.classList.contains('antilia-split-stacked');
	for (const own of ['first', 'second'] as const) {
		const button = divider.querySelector<HTMLElement>(`:scope > .antilia-split-collapse-${own}`);
		if (!button) {
			continue;
		}
		const restores = pane !== null && pane !== own;
		button.hidden = pane === own;
		const label = restores
			? panel.getAttribute('data-antilia-restore')
			: panel.getAttribute(stacked ? `data-antilia-stacked-${own}` : `data-antilia-collapse-${own}`);
		if (label) {
			button.title = label;
		}
	}
}

function stack(panel: HTMLElement): void {
	const below = panel.getAttribute('data-antilia-stack-below') ?? '';
	if (!PIXELS_PATTERN.test(below) || !horizontal(panel)) {
		return;
	}
	const width = panel.getBoundingClientRect().width;
	const stacked = width > 0 ? width < Number(below) : panel.classList.contains('antilia-split-stacked');
	if (panel.classList.contains('antilia-split-stacked') !== stacked) {
		// Stacked panes lie one above the other, the divider between them.
		panel.classList.toggle('antilia-split-stacked', stacked);
		panel.classList.toggle('antilia-split-vertical', stacked);
		panel.classList.toggle('antilia-split-horizontal', !stacked);
		dividerOf(panel)?.setAttribute('aria-orientation', stacked ? 'horizontal' : 'vertical');
		describe(panel);
	}
}

/** Sends what the user chose, unless the server has it already. */
function send(panel: HTMLElement): void {
	const initial = length(panel.getAttribute('data-antilia-initial'));
	const shown = position(panel);
	const sent = initial && written(initial) === written(shown) ? '' : written(shown);
	const pane = collapsed(panel) ?? '';
	const kept = panel.getAttribute('data-antilia-position') ?? '';
	const keptPosition = initial && kept === written(initial) ? '' : kept;
	if (sent === keptPosition && pane === (panel.getAttribute('data-antilia-collapsed') ?? '')) {
		return;
	}
	panel.setAttribute('data-antilia-position', sent === '' && initial ? written(initial) : sent);
	if (collapsible(panel)) {
		panel.setAttribute('data-antilia-collapsed', pane);
	}
	window.Bails?.fire(panel, 'split', { position: sent, collapsed: pane });
}

function toggle(panel: HTMLElement, pane: Pane): void {
	const now = collapsed(panel);
	apply(panel, position(panel), now !== null && now !== pane ? null : pane);
	send(panel);
}

/** Collapses a pane of the panel of `id`, or restores both, as the server's call `antilia.split.collapse` says. */
function collapseCall(sent: { id?: unknown; pane?: unknown } | undefined): void {
	const panel = typeof sent?.id === 'string' ? document.getElementById(sent.id) : null;
	const pane = sent?.pane;
	if (!panel?.matches(PANEL) || !collapsible(panel) || (pane !== 'first' && pane !== 'second' && pane !== null)) {
		return;
	}
	panel.setAttribute('data-antilia-collapsed', pane ?? '');
	apply(panel, position(panel), pane);
}

function pointerdown(event: PointerEvent): void {
	const panel = panelOf(event.target);
	if (!panel || event.button !== 0 || !(event.target instanceof Element) || event.target.closest('.antilia-split-collapse')) {
		return;
	}
	const divider = dividerOf(panel);
	if (!divider || !resizable(panel)) {
		return;
	}
	event.preventDefault();
	const rect = divider.getBoundingClientRect();
	const from = horizontal(panel) ? event.clientX : event.clientY;
	drag = { panel, pointer: event.pointerId, grip: from - (horizontal(panel) ? rect.left : rect.top), from };
	divider.focus({ preventScroll: true });
	panel.classList.add('antilia-split-dragging');
}

function pointermove(event: PointerEvent): void {
	if (!drag || event.pointerId !== drag.pointer) {
		return;
	}
	const panel = drag.panel;
	const at = horizontal(panel) ? event.clientX : event.clientY;
	const total = room(panel);
	if (at === drag.from || total <= 0) {
		return;
	}
	drag.from = null;
	const rect = panel.getBoundingClientRect();
	const start = horizontal(panel) ? rect.left + panel.clientLeft : rect.top + panel.clientTop;
	const offset = at - start - drag.grip;
	const unit = position(panel).unit;
	apply(panel, clamp(panel, { value: unit === 'px' ? offset : (offset / total) * 100, unit }), null);
}

function pointerup(event: PointerEvent): void {
	if (!drag || event.pointerId !== drag.pointer) {
		return;
	}
	const panel = drag.panel;
	drag = null;
	panel.classList.remove('antilia-split-dragging');
	send(panel);
}

function keydown(event: KeyboardEvent): void {
	const panel = panelOf(event.target);
	if (!panel || event.target !== dividerOf(panel) || event.altKey || event.ctrlKey || event.metaKey) {
		return;
	}
	if (event.key === 'Enter' && collapsible(panel)) {
		event.preventDefault();
		apply(panel, position(panel), collapsed(panel) ? null : 'first');
		send(panel);
		return;
	}
	if (!resizable(panel)) {
		return;
	}
	const backward = horizontal(panel) ? 'ArrowLeft' : 'ArrowUp';
	const forward = horizontal(panel) ? 'ArrowRight' : 'ArrowDown';
	const now = shownAt(panel);
	const total = room(panel);
	const step = length(panel.getAttribute('data-antilia-step')) ?? { value: STEP, unit: '%' };
	const by = now.unit === step.unit ? step.value : now.unit === 'px' ? pixelsOf(step, total) : total > 0 ? (step.value / total) * 100 : STEP;
	let next: Length;
	switch (event.key) {
		case backward:
			next = { value: now.value - by, unit: now.unit };
			break;
		case forward:
			next = { value: now.value + by, unit: now.unit };
			break;
		case 'Home':
			next = { value: 0, unit: now.unit };
			break;
		case 'End':
			next = { value: now.unit === 'px' ? total : 100, unit: now.unit };
			break;
		default:
			return;
	}
	event.preventDefault();
	apply(panel, clamp(panel, next), null);
	send(panel);
}

function click(event: MouseEvent): void {
	const button = event.target instanceof Element ? event.target.closest('.antilia-split-collapse') : null;
	const panel = panelOf(button);
	if (!button || !panel || !collapsible(panel)) {
		return;
	}
	event.preventDefault();
	toggle(panel, button.classList.contains('antilia-split-collapse-second') ? 'second' : 'first');
}

function dblclick(event: MouseEvent): void {
	const panel = panelOf(event.target);
	if (!panel || !resizable(panel) || (event.target instanceof Element && event.target.closest('.antilia-split-collapse'))) {
		return;
	}
	const initial = length(panel.getAttribute('data-antilia-initial'));
	if (initial) {
		event.preventDefault();
		apply(panel, clamp(panel, initial), null);
		send(panel);
	}
}

function scan(root: ParentNode): void {
	const panels = Array.from(root.querySelectorAll<HTMLElement>(PANEL));
	if (root instanceof HTMLElement && root.matches(PANEL)) {
		panels.unshift(root);
	}
	for (const panel of panels) {
		if (drag?.panel === panel) {
			continue;
		}
		panel.removeAttribute('data-antilia-shown');
		panel.removeAttribute('data-antilia-collapsed-shown');
		stack(panel);
		apply(panel, position(panel), collapsed(panel));
		if (observer && !watched.has(panel) && panel.hasAttribute('data-antilia-stack-below')) {
			watched.add(panel);
			observer.observe(panel);
		}
	}
}

function start(): void {
	document.addEventListener('pointerdown', pointerdown);
	document.addEventListener('pointermove', pointermove);
	document.addEventListener('pointerup', pointerup);
	document.addEventListener('pointercancel', pointerup);
	document.addEventListener('keydown', keydown);
	document.addEventListener('click', click);
	document.addEventListener('dblclick', dblclick);
	const bails = window.Bails;
	bails?.register('antilia.split.collapse', collapseCall as (...args: never[]) => unknown);
	bails?.onNodeAdded((element) => scan(element));
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE ?? '/ajax/call/done', () => scan(document));
	scan(document);
}

if (document.readyState === 'loading') {
	document.addEventListener('DOMContentLoaded', start, { once: true });
} else {
	start();
}
