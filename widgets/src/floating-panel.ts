/*
 * The floating panels of antilia-widgets (#414), Bails' own module: a panel whose element is marked
 * data-antilia-floating-draggable moves with its window while its header is dragged by a pointer, a pen or a finger,
 * its header kept inside the browser's window; Escape follows the close link of the panel last opened, unless it has
 * changes not saved (#1187); and a panel opened takes the focus to its first field, else to its close link. It writes
 * no markup: it moves a window by the translate of its style.
 */

import { modifiedIn } from './shared/unsaved.ts';

/** A floating panel's frame, the component's element, while open. */
const FRAME = '.antilia-floating-overlay';

/** The window of a frame, which a drag moves. */
const WINDOW = '.antilia-floating-overlay-window';

/** The header that drags a panel. */
const HEADER = '[data-antilia-floating-draggable] .antilia-floating-panel-header';

/** The close link of a panel. */
const CLOSE = 'a.antilia-floating-panel-close';

/** The class of a panel while dragged. */
const DRAGGING = 'antilia-floating-panel-dragging';

/** What takes the focus in a panel opened. */
const FIELD = 'input:not([type="hidden"]):not([disabled]), select:not([disabled]), textarea:not([disabled])';

/** What takes it in a panel without fields, as one that asks: «Cancel» may be a link. */
const ACTION = `button:not([disabled]), a[href]:not(${CLOSE})`;

function offsetOf(moved: HTMLElement): { x: number; y: number } {
	const [x, y] = moved.style.translate.split(' ').map((part) => parseFloat(part) || 0);
	return { x: x ?? 0, y: y ?? 0 };
}

function within(value: number, least: number, most: number): number {
	return Math.min(Math.max(value, least), Math.max(least, most));
}

/** Moves a window by a distance, its header kept inside the browser's window. */
function moveBy(moved: HTMLElement, header: HTMLElement, dx: number, dy: number): void {
	const box = moved.getBoundingClientRect();
	const headerHeight = header.getBoundingClientRect().bottom - box.top;
	const root = document.documentElement;
	const x = within(box.left + dx, 0, root.clientWidth - box.width) - box.left;
	const y = within(box.top + dy, 0, root.clientHeight - headerHeight) - box.top;
	const offset = offsetOf(moved);
	const left = Math.round(offset.x + x);
	const top = Math.round(offset.y + y);
	if (Number.isFinite(left) && Number.isFinite(top)) {
		moved.style.translate = `${left}px ${top}px`;
	}
}

function drag(event: PointerEvent): void {
	const target = event.target instanceof Element ? event.target : null;
	const header = target?.closest<HTMLElement>(HEADER);
	const moved = header?.closest<HTMLElement>(WINDOW);
	if (!header || !moved || event.button !== 0 || target?.closest(CLOSE)) {
		return;
	}
	const panel = header.parentElement;
	let lastX = event.clientX;
	let lastY = event.clientY;
	event.preventDefault();
	header.setPointerCapture?.(event.pointerId);
	panel?.classList.add(DRAGGING);
	const move = (step: PointerEvent) => {
		moveBy(moved, header, step.clientX - lastX, step.clientY - lastY);
		lastX = step.clientX;
		lastY = step.clientY;
	};
	const end = () => {
		panel?.classList.remove(DRAGGING);
		header.removeEventListener('pointermove', move);
		for (const name of ['pointerup', 'pointercancel', 'lostpointercapture']) {
			header.removeEventListener(name, end);
		}
	};
	header.addEventListener('pointermove', move);
	for (const name of ['pointerup', 'pointercancel', 'lostpointercapture']) {
		header.addEventListener(name, end);
	}
}

function focusIn(frame: Element): void {
	const shown = frame.querySelector(WINDOW);
	if (shown?.contains(document.activeElement)) {
		return;
	}
	const first = shown?.querySelector<HTMLElement>(FIELD) ?? shown?.querySelector<HTMLElement>(ACTION)
		?? shown?.querySelector<HTMLElement>(CLOSE);
	first?.focus();
}

function start(): void {
	document.addEventListener('pointerdown', drag);
	document.addEventListener('keydown', (event) => {
		if (event.key !== 'Escape' || event.defaultPrevented) {
			return;
		}
		const frames = document.querySelectorAll(FRAME);
		const frame = frames[frames.length - 1];
		const close = frame?.querySelector<HTMLElement>(CLOSE);
		if (frame && close) {
			event.preventDefault();
			if (!modifiedIn(frame)) {
				close.click();
			}
		}
	});
	window.Bails?.onNodeAdded((element) => {
		const frame = element.matches(WINDOW) ? element.closest(FRAME) : element.querySelector(FRAME);
		const opened = element.matches(FRAME) ? element : frame;
		// After the update, once the client gave the focus back to what had it.
		if (opened) {
			queueMicrotask(() => focusIn(opened));
		}
	});
	document.querySelectorAll(FRAME).forEach(focusIn);
}

start();
