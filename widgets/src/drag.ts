/*
 * What antilia-widgets drags (#1859), Bails' own module: an element with data-antilia-drag, dragged with the browser's
 * own drag and drop onto one with data-antilia-drop, which sends the event antilia-drop with the id of what was dropped,
 * and with the side it was left on when it takes what goes beside it, data-antilia-drop="beside". While it is dragged,
 * classes show where it would go. The nodes of a tree, data-antilia-drag-area, go only onto nodes of their own tree.
 * The server renders the page as its handler leaves it: nothing moves here.
 */

const DRAG = 'data-antilia-drag';
const DROP = 'data-antilia-drop';
const ONTO = 'data-antilia-onto';
const AREA = '[data-antilia-drag-area]';
const EVENT = 'antilia-drop';

/** The type of the drag's data, which nothing reads: Firefox drags nothing without data. */
const TYPE = 'application/x-antilia-drag';

const DRAGGED = 'antilia-dragged';
const PLACES = ['antilia-drop-on', 'antilia-drop-before', 'antilia-drop-after', 'antilia-drop-left', 'antilia-drop-right'];

type Side = 'before' | 'after';

/** The element dragged now, one of this page. */
let dragged: Element | null = null;

/** The element that shows where it would go. */
let shown: Element | null = null;

/** The place around `target` that takes what is dragged: none on itself or inside it. */
function placeOf(target: EventTarget | null): Element | null {
	const place = target instanceof Element ? target.closest(`[${DROP}]`) : null;
	if (!dragged || !place || dragged.contains(place) || place.closest(AREA) !== dragged.closest(AREA)) {
		return null;
	}
	return place;
}

/** Whether `place`, or the row of a list that holds it alone, stands in a line with the next. */
function isInRow(place: Element): boolean {
	const next = (element: Element | null): Element | null => element?.nextElementSibling ?? element?.previousElementSibling ?? null;
	const other = (next(place) ?? next(place.parentElement))?.getBoundingClientRect();
	const box = place.getBoundingClientRect();
	return other !== undefined && other.top < box.bottom && box.top < other.bottom;
}

/** The side of `place` the pointer is on, and the class that shows it. */
function sideOf(place: Element, event: DragEvent): [Side, string] {
	const box = place.getBoundingClientRect();
	if (!isInRow(place)) {
		return event.clientY < box.top + box.height / 2 ? ['before', PLACES[1]!] : ['after', PLACES[2]!];
	}
	const left = event.clientX < box.left + box.width / 2;
	const first = left === (getComputedStyle(place).direction !== 'rtl');
	return [first ? 'before' : 'after', left ? PLACES[3]! : PLACES[4]!];
}

function show(place: Element | null, name = PLACES[0]!): void {
	if (shown !== place || !place?.classList.contains(name)) {
		shown?.classList.remove(...PLACES);
		place?.classList.add(name);
		shown = place;
	}
}

function end(): void {
	show(null);
	dragged?.classList.remove(DRAGGED);
	dragged = null;
}

document.addEventListener('dragstart', (event) => {
	const target = event.target;
	const source = target instanceof Element ? target.closest(`[${DRAG}]`) : null;
	// A link or an image in it, which the browser drags by itself, drags it too; a text selected does not.
	if (!source || !event.dataTransfer || (target !== source && (target as Element).closest('[draggable="true"]') !== source)) {
		return;
	}
	end();
	dragged = source;
	event.dataTransfer.clearData();
	event.dataTransfer.setData(TYPE, '');
	event.dataTransfer.effectAllowed = 'move';
	if (target !== source) {
		const box = source.getBoundingClientRect();
		event.dataTransfer.setDragImage(source, event.clientX - box.left, event.clientY - box.top);
	}
	// Once the browser took its picture.
	setTimeout(() => dragged?.classList.add(DRAGGED));
});

document.addEventListener('dragover', (event) => {
	if (!dragged) {
		return;
	}
	const place = placeOf(event.target);
	if (!place) {
		show(null);
		return;
	}
	event.preventDefault();
	if (event.dataTransfer) {
		event.dataTransfer.dropEffect = 'move';
	}
	show(place, place.getAttribute(DROP) === 'beside' ? sideOf(place, event)[1] : undefined);
});

document.addEventListener('drop', (event) => {
	const place = placeOf(event.target);
	const id = dragged?.getAttribute(DRAG);
	if (!place || id === null || id === undefined) {
		end();
		return;
	}
	event.preventDefault();
	const fields: Record<string, string> = { id };
	if (place.getAttribute(DROP) === 'beside') {
		fields['side'] = sideOf(place, event)[0];
	}
	const branch = place.getAttribute(ONTO);
	if (branch !== null) {
		fields['onto'] = branch;
	}
	end();
	window.Bails?.fire(place, EVENT, fields);
});

document.addEventListener('dragend', end);
