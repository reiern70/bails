/*
 * The resizable elements of antilia-widgets (#417), Bails' own module: it gives each element its handle as its last
 * child, sets the size the server keeps by the element's style, resizes it as the handle is dragged or its keys
 * pressed, and sends the size it ends with as the element's resize event; again after each Ajax call, as an update
 * that morphs an element takes its handle and its styles away.
 */

/** A resizable element, the component's element. */
const RESIZABLE = '[data-antilia-resizable]';

/** The handle the module gives each element. */
const HANDLE = 'antilia-resizable-handle';

/** The class an element takes while the user drags its handle. */
const RESIZING = 'antilia-resizable-resizing';

/** The class of an element the user cannot resize, whose handle is hidden. */
const DISABLED = 'antilia-resizable-disabled';

/** A size in whole pixels, as the server writes them. */
const PIXELS_PATTERN = /^\d{1,5}$/;

/** The smallest size where the server sets none. */
const SMALLEST = 32;

/** The pixels an arrow key resizes by where the server sets none, and how many times as many with Shift. */
const STEP = 10;
const BIG_STEP = 5;

type Dimension = 'width' | 'height';

type Size = Record<Dimension, number | null>;

interface Drag {
	element: HTMLElement;
	pointer: number;
	x: number;
	y: number;
	from: Record<Dimension, number>;
	before: Size;
}

/** The size each element started with, which a double click goes back to. */
const first = new WeakMap<HTMLElement, Size>();

let drag: Drag | null = null;
/** The element a key held resizes: its size is not sent yet, so no scan puts the kept one back. */
let held: HTMLElement | null = null;

function dimensions(element: HTMLElement): Dimension[] {
	switch (element.getAttribute('data-antilia-resizable')) {
		case 'horizontal':
			return ['width'];
		case 'both':
			return ['width', 'height'];
		default:
			return ['height'];
	}
}

function pixels(element: HTMLElement, name: string): number | null {
	const value = element.getAttribute(name) ?? '';
	return PIXELS_PATTERN.test(value) ? Number(value) : null;
}

function bounds(element: HTMLElement, dimension: Dimension): { min: number; max: number | null } {
	return {
		min: pixels(element, `data-antilia-min-${dimension}`) ?? SMALLEST,
		max: pixels(element, `data-antilia-max-${dimension}`),
	};
}

function clamp(element: HTMLElement, dimension: Dimension, value: number): number {
	const { min, max } = bounds(element, dimension);
	return Math.round(Math.max(min, max === null ? value : Math.min(max, value)));
}

/** The size the user gave, `null` where the page's style sheets size the element. */
function given(element: HTMLElement): Size {
	const size: Size = { width: null, height: null };
	for (const dimension of dimensions(element)) {
		const value = element.style.getPropertyValue(`--antilia-resizable-${dimension}`);
		size[dimension] = element.classList.contains(`antilia-resizable-sized-${dimension}`) && /^\d+px$/.test(value)
			? Number.parseInt(value, 10)
			: null;
	}
	return size;
}

/** The border box the element has. */
function measured(element: HTMLElement): Record<Dimension, number> {
	return { width: element.offsetWidth, height: element.offsetHeight };
}

function handleOf(element: HTMLElement): HTMLElement | null {
	const last = element.lastElementChild;
	return last instanceof HTMLElement && last.classList.contains(HANDLE) ? last : null;
}

function apply(element: HTMLElement, size: Size): void {
	for (const dimension of dimensions(element)) {
		const value = size[dimension];
		const sized = value !== null && Number.isFinite(value);
		element.classList.toggle(`antilia-resizable-sized-${dimension}`, sized);
		if (sized) {
			element.style.setProperty(`--antilia-resizable-${dimension}`, `${clamp(element, dimension, value)}px`);
		} else {
			element.style.removeProperty(`--antilia-resizable-${dimension}`);
		}
	}
	describe(element);
}

function describe(element: HTMLElement): void {
	const handle = handleOf(element);
	if (!handle) {
		return;
	}
	const shown = measured(element);
	const own = dimensions(element);
	if (own.length === 2) {
		['aria-valuenow', 'aria-valuemin', 'aria-valuemax'].forEach((name) => handle.removeAttribute(name));
		handle.setAttribute('aria-valuetext', `${shown.width} × ${shown.height}`);
		return;
	}
	const dimension = own[0];
	const { min, max } = bounds(element, dimension);
	handle.setAttribute('aria-valuenow', String(shown[dimension]));
	handle.setAttribute('aria-valuemin', String(min));
	if (max === null) {
		handle.removeAttribute('aria-valuemax');
	} else {
		handle.setAttribute('aria-valuemax', String(max));
	}
	handle.setAttribute('aria-valuetext', `${shown[dimension]} px`);
}

/** The size the server keeps, or is sent. */
function kept(element: HTMLElement): Size {
	return { width: pixels(element, 'data-antilia-width'), height: pixels(element, 'data-antilia-height') };
}

/** Sends the size the user gave, unless the server has it. */
function send(element: HTMLElement): void {
	const size = given(element);
	if (same(kept(element), size)) {
		return;
	}
	element.setAttribute('data-antilia-width', String(size.width ?? ''));
	element.setAttribute('data-antilia-height', String(size.height ?? ''));
	element.dispatchEvent(new CustomEvent('antilia-resizable:resize', { bubbles: true, detail: { size } }));
	window.Bails?.fire(element, 'resize', { width: size.width ?? '', height: size.height ?? '' });
}

function same(one: Size, other: Size): boolean {
	return one.width === other.width && one.height === other.height;
}

function setUp(element: HTMLElement): void {
	let handle = handleOf(element);
	if (!handle) {
		handle = document.createElement('span');
		handle.className = HANDLE;
		element.append(handle);
	}
	if (!first.has(element)) {
		first.set(element, kept(element));
	}
	const disabled = element.classList.contains(DISABLED);
	handle.hidden = disabled;
	handle.setAttribute('role', 'separator');
	if (element.id) {
		handle.setAttribute('aria-controls', element.id);
	}
	handle.setAttribute('aria-label', element.getAttribute('data-antilia-handle-label') ?? 'Resize');
	const own = dimensions(element);
	if (own.length === 2) {
		handle.removeAttribute('aria-orientation');
	} else {
		handle.setAttribute('aria-orientation', own[0] === 'height' ? 'horizontal' : 'vertical');
	}
	if (disabled) {
		handle.removeAttribute('tabindex');
		handle.setAttribute('aria-disabled', 'true');
		if (drag?.element === element) {
			end(true);
		}
		if (held === element) {
			held = null;
		}
	} else {
		handle.setAttribute('tabindex', '0');
		handle.removeAttribute('aria-disabled');
	}
	if (drag?.element !== element && held !== element) {
		apply(element, kept(element));
	}
}

function scan(root: ParentNode | Element): void {
	if (root instanceof HTMLElement && root.matches(RESIZABLE)) {
		setUp(root);
	}
	root.querySelectorAll<HTMLElement>(RESIZABLE).forEach(setUp);
}

/** The resizable element of a handle the user acts on, unless it is disabled. */
function ownerOf(target: EventTarget | null): HTMLElement | null {
	if (!(target instanceof HTMLElement) || !target.classList.contains(HANDLE)) {
		return null;
	}
	const element = target.parentElement;
	return element?.matches(RESIZABLE) && !element.classList.contains(DISABLED) ? element : null;
}

function pointerdown(event: PointerEvent): void {
	const element = ownerOf(event.target);
	if (!element || event.button !== 0 || drag) {
		return;
	}
	event.preventDefault();
	try {
		(event.target as HTMLElement).setPointerCapture(event.pointerId);
	} catch {
		// a pointer the browser does not track, as a synthetic one: the document's listeners follow it all the same
	}
	drag = { element, pointer: event.pointerId, x: event.clientX, y: event.clientY, from: measured(element), before: given(element) };
	element.classList.add(RESIZING);
}

function pointermove(event: PointerEvent): void {
	if (!drag || event.pointerId !== drag.pointer) {
		return;
	}
	const { element, from } = drag;
	const size = given(element);
	for (const dimension of dimensions(element)) {
		const moved = dimension === 'width' ? event.clientX - drag.x : event.clientY - drag.y;
		size[dimension] = clamp(element, dimension, from[dimension] + moved);
	}
	apply(element, size);
}

function end(revert: boolean): void {
	if (!drag) {
		return;
	}
	const { element, before } = drag;
	drag = null;
	element.classList.remove(RESIZING);
	if (revert) {
		apply(element, before);
	} else {
		send(element);
	}
}

function pointerup(event: PointerEvent): void {
	if (drag && event.pointerId === drag.pointer) {
		end(event.type === 'pointercancel');
	}
}

/** The size a key gives the element, or `null` for a key that does not resize it. */
function keyed(element: HTMLElement, event: KeyboardEvent): Size | null {
	const own = dimensions(element);
	const size = given(element);
	const shown = measured(element);
	const step = Math.max(pixels(element, 'data-antilia-step') ?? STEP, 1) * (event.shiftKey ? BIG_STEP : 1);
	const by = (dimension: Dimension, delta: number): void => {
		if (own.includes(dimension)) {
			size[dimension] = clamp(element, dimension, (size[dimension] ?? shown[dimension]) + delta);
		}
	};
	switch (event.key) {
		case 'ArrowDown':
			by('height', step);
			break;
		case 'ArrowUp':
			by('height', -step);
			break;
		case 'ArrowRight':
			by('width', step);
			break;
		case 'ArrowLeft':
			by('width', -step);
			break;
		case 'Home':
		case 'End':
			for (const dimension of own) {
				const { min, max } = bounds(element, dimension);
				const limit = event.key === 'Home' ? min : max;
				if (limit !== null) {
					size[dimension] = limit;
				}
			}
			break;
		default:
			return null;
	}
	return size;
}

function keydown(event: KeyboardEvent): void {
	if (drag && event.key === 'Escape') {
		event.preventDefault();
		end(true);
		return;
	}
	const element = ownerOf(event.target);
	const size = element && !event.altKey && !event.ctrlKey && !event.metaKey ? keyed(element, event) : null;
	if (element && size) {
		event.preventDefault();
		held = element;
		apply(element, size);
	}
}

/** Sends the size the keys gave once the key is let go, rather than at each repeat. */
function keyup(event: KeyboardEvent): void {
	const element = ownerOf(event.target);
	if (element && ['ArrowDown', 'ArrowUp', 'ArrowRight', 'ArrowLeft', 'Home', 'End'].includes(event.key)) {
		held = null;
		send(element);
	}
}

/** A key held when the focus leaves is let go elsewhere, so its size goes now. */
function focusout(event: FocusEvent): void {
	if (held && ownerOf(event.target) === held) {
		const element = held;
		held = null;
		if (element.isConnected) {
			send(element);
		}
	}
}

function dblclick(event: MouseEvent): void {
	const element = ownerOf(event.target);
	if (element) {
		event.preventDefault();
		apply(element, first.get(element) ?? kept(element));
		send(element);
	}
}

function start(): void {
	document.addEventListener('pointerdown', pointerdown);
	document.addEventListener('pointermove', pointermove);
	document.addEventListener('pointerup', pointerup);
	document.addEventListener('pointercancel', pointerup);
	document.addEventListener('keydown', keydown);
	document.addEventListener('keyup', keyup);
	document.addEventListener('focusout', focusout);
	document.addEventListener('dblclick', dblclick);
	const bails = window.Bails;
	bails?.onNodeAdded((element) => scan(element));
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE ?? '/ajax/call/done', () => scan(document));
	scan(document);
}

if (document.readyState === 'loading') {
	document.addEventListener('DOMContentLoaded', start, { once: true });
} else {
	start();
}
