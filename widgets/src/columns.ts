/*
 * The columns of the data tables of antilia-widgets that the user arranges (#410), Bails' own module: a column moved by
 * the handle of its header, button.antilia-col-mover, dragged by a pointer, a pen or a finger with a marker where it
 * drops, or by the arrow keys, among the columns that move; a column resized by the edge of its header,
 * .antilia-col-resizer, dragged with a guide and the width shown, or by the arrow keys, keeping the table's width or
 * stretching it, as its data-dt-resize says, never narrower than its data-dt-min-width. A move is sent as the table's
 * action _antilia-move-column, `<from>,<to>`, and the server renders the table again; the widths of the columns as
 * _antilia-resize-columns, `<id>:<pixels>,…`, by the ids of their header cells, data-dt-column-id. It writes no markup:
 * it makes the elements of the drag, the ghost, the marker and the guide, sets their text, classes and the styles of
 * their places, and the widths of the columns.
 */

/** The data tables, and the tables of the tree grids (#416). */
const TABLE = 'table[data-antilia-table], table[data-antilia-columns]';

/** A table's row of header cells. */
const HEADERS = 'tr.ant-data-table-headers';

/** The handle that moves a column. */
const MOVER = 'button.antilia-col-mover';

/** The edge that resizes a column. */
const RESIZER = '.antilia-col-resizer';

/** The class of the empty cell that ends each row. */
const FILLER = 'ant-data-table-filler';

/** The narrowest the empty cell that ends each row gets, in pixels, as the server's 48px. */
const FILLER_LEAST = 48;

/** The attribute of a header cell naming its column. */
const COLUMN_ID = 'data-dt-column-id';

/** A column's id, as the server writes them. */
const ID_PATTERN = /^[A-Za-z0-9_-]{1,100}$/;

/** The attribute of a table whose columns are resized: `fit` or `stretch`. */
const RESIZE = 'data-dt-resize';

/** The attribute of a table naming the narrowest a column is resized to, in pixels. */
const MIN_WIDTH = 'data-dt-min-width';

/** The attribute of a header cell naming the narrowest its column gets, in pixels. */
const COLUMN_MIN_WIDTH = 'data-min-width';

/** A width in whole pixels. */
const PIXELS_PATTERN = /^\d{1,4}$/;

/** The columns of a table the server sizes. */
const COLGROUP = 'colgroup.ant-data-table-colgroup';

/** The attribute of a column naming its width. */
const WIDTH = 'data-dt-width';

/** A width in pixels, as the server writes them. */
const WIDTH_PATTERN = /^(\d{1,4})px$/;

/** The attribute of a table as wide as its parent. */
const FILL = 'data-dt-fill';

/** The class of a table wider than its parent. */
const WIDER = 'antilia-resizable-columns-wider';

/** The property of a table wider than its parent that holds the parent's width. */
const PARENT_WIDTH = '--antilia-resizable-columns-parent-width';

/** The table's event. */
const EVENT = 'action';

/** The action that moves a column. */
const MOVE_ACTION = '_antilia-move-column';

/** The action that tells the widths of the columns. */
const RESIZE_ACTION = '_antilia-resize-columns';

/** The narrowest a column is resized to without a data-dt-min-width. */
const LEAST = 80;

/** The widest a column is. */
const MOST = 9999;

/** How many pixels an arrow key resizes a column by, one with Shift. */
const STEP = 10;

/** How far a pointer goes before it drags a column. */
const SLACK = 4;

/** How long the widths wait after an arrow key before they are sent, in milliseconds. */
const SEND_DELAY = 400;

/** The longest value sent. */
const VALUE_MOST = 4096;

/** A column dragged to another place. */
interface Move {
	table: HTMLTableElement;
	pointer: number;
	mover: HTMLElement;
	from: number;
	x: number;
	y: number;
	dragging: boolean;
	to: number | null;
	ghost: HTMLElement | null;
	marker: HTMLElement | null;
}

/** A column resized by its edge. */
interface Resize {
	table: HTMLTableElement;
	pointer: number;
	resizer: HTMLElement;
	index: number;
	x: number;
	widths: number[];
	next: number[];
	guide: HTMLElement;
	label: HTMLElement;
	band: HTMLElement;
}

/** What the module keeps of a document. */
interface Page {
	document: Document;
	move: Move | null;
	resize: Resize | null;
	/** The table and the column whose handle gets the focus back once the server rendered the table again. */
	refocus: { table: string; column: string; from: number } | null;
	/** The widths waiting to be sent, by table. */
	waiting: Map<HTMLTableElement, number>;
	/** The widths sent and not answered yet, by the table's id. */
	sent: Map<string, Sent>;
	/** The widths being sent, whose call the next call begun is. */
	firing: Sent | null;
}

/**
 * Widths sent to the server, which a table drawn again before the server answered gets back (#764): an answer to a call
 * sent before, such as a push's, draws it with the widths the server had.
 */
interface Sent {
	/** The columns' ids, null for a column without one. */
	columns: Array<string | null>;
	/** The columns' widths. */
	widths: number[];
	/** The call that sends them, once begun. */
	call: unknown;
}

const started = new WeakSet<Document>();

function tableOf(element: Element): HTMLTableElement | null {
	return element.closest<HTMLTableElement>(TABLE);
}

/** The table's header cells, not those of a table in it. */
function headerCells(table: HTMLTableElement): HTMLTableCellElement[] {
	const row = Array.from(table.querySelectorAll<HTMLTableRowElement>(HEADERS)).find((each) => tableOf(each) === table);
	return row ? Array.from(row.cells) : [];
}

/** Where a marker, guide or band stands: from the header row down to the table's end, as far as it shows, in page pixels. */
function spanOf(table: HTMLTableElement, view: Window): { top: number; height: number } {
	const box = table.getBoundingClientRect();
	let top = headerCells(table)[0]?.getBoundingClientRect().top ?? box.top;
	let bottom = box.bottom;
	const { body, documentElement } = table.ownerDocument;
	for (let around = table.parentElement; around && around !== body && around !== documentElement;
		around = around.parentElement) {
		if (view.getComputedStyle(around).overflowY !== 'visible') {
			const start = around.getBoundingClientRect().top + around.clientTop;
			top = Math.max(top, start);
			bottom = Math.min(bottom, start + around.clientHeight);
		}
	}
	return { top: top + view.scrollY, height: Math.max(0, bottom - top) };
}

/** The header cells of the table's own columns, which move: not the selection's, nor a component's. */
function columnCells(table: HTMLTableElement): HTMLTableCellElement[] {
	return headerCells(table).filter((cell) => {
		const id = cell.getAttribute(COLUMN_ID);
		return id !== null && ID_PATTERN.test(id) && !id.startsWith('_');
	});
}

/** Whether moving the column at `from` in front of the one at `to`, or to the end, leaves the others in their places. */
function isValidMove(movable: boolean[], from: number, to: number): boolean {
	if (from < 0 || from >= movable.length || to < 0 || to > movable.length || to === from || to === from + 1
		|| !movable[from]) {
		return false;
	}
	const order = movable.map((_, index) => index).filter((index) => index !== from);
	order.splice(to > from ? to - 1 : to, 0, from);
	return order.every((index, place) => movable[index] || index === place);
}

function send(table: HTMLTableElement, action: string, value: string): void {
	if (value.length <= VALUE_MOST) {
		window.Bails?.fire(table, EVENT, { action, value });
	}
}

/** Gives `element` the classes of the theme around `table`, as its drag's elements are put into the body. */
function themed(element: HTMLElement, table: HTMLTableElement): HTMLElement {
	for (let around: Element | null = table; around; around = around.parentElement) {
		const themes = Array.from(around.classList).filter((name) => name.startsWith('antilia-theme-'));
		if (themes.length > 0) {
			element.classList.add(...themes);
			break;
		}
	}
	return element;
}

function made(page: Page, table: HTMLTableElement, name: string): HTMLElement {
	const element = themed(page.document.createElement('div'), table);
	element.className = `${element.className} ${name}`.trim();
	page.document.body.appendChild(element);
	return element;
}

function px(value: number): string {
	return `${Math.round(value * 10) / 10}px`;
}

/** The cells of the column at `index` of the table's header cells, the rows' among them. */
function cellsAt(table: HTMLTableElement, index: number): HTMLTableCellElement[] {
	const rows = Array.from(table.querySelectorAll<HTMLTableRowElement>('tr')).filter((row) => tableOf(row) === table);
	return rows
		.filter((row) => row.matches(HEADERS) || row.hasAttribute('data-key'))
		.map((row) => row.cells[index])
		.filter((cell): cell is HTMLTableCellElement => cell !== undefined);
}

function startMove(page: Page, event: PointerEvent, mover: HTMLElement): void {
	const table = tableOf(mover);
	const cell = mover.closest('th');
	const from = table && cell ? columnCells(table).indexOf(cell) : -1;
	if (!table || from < 0) {
		return;
	}
	event.preventDefault();
	mover.focus();
	mover.setPointerCapture?.(event.pointerId);
	page.move = { table, pointer: event.pointerId, mover, from, x: event.clientX, y: event.clientY, dragging: false,
		to: null, ghost: null, marker: null };
}

function dragMove(page: Page, event: PointerEvent): void {
	const move = page.move!;
	const { table } = move;
	if (!move.dragging) {
		if (Math.abs(event.clientX - move.x) < SLACK && Math.abs(event.clientY - move.y) < SLACK) {
			return;
		}
		move.dragging = true;
		table.classList.add('antilia-col-dragging');
		const cell = columnCells(table)[move.from];
		cellsAt(table, cell.cellIndex).forEach((each) => each.classList.add('antilia-col-moving'));
		move.ghost = made(page, table, 'antilia-col-move-ghost');
		move.ghost.textContent = cell.querySelector('.ant-data-table-sort-title')?.textContent ?? '';
		move.marker = made(page, table, 'antilia-col-drop-marker');
	}
	const view = page.document.defaultView!;
	move.ghost!.style.left = px(event.clientX + view.scrollX + 12);
	move.ghost!.style.top = px(event.clientY + view.scrollY + 12);
	const cells = columnCells(table);
	const rects = cells.map((cell) => cell.getBoundingClientRect());
	let to = rects.findIndex((rect) => event.clientX < rect.left + rect.width / 2);
	to = to < 0 ? cells.length : to;
	const movable = cells.map((cell) => cell.querySelector(MOVER) !== null);
	const valid = isValidMove(movable, move.from, to);
	const still = to === move.from || to === move.from + 1;
	move.to = valid ? to : null;
	table.classList.toggle('antilia-col-no-drop', !valid && !still);
	const marker = move.marker!;
	if (valid) {
		const span = spanOf(table, view);
		const x = to < rects.length ? rects[to].left : rects[rects.length - 1].right;
		marker.hidden = false;
		marker.style.left = px(x + view.scrollX);
		marker.style.top = px(span.top);
		marker.style.height = px(span.height);
	} else {
		marker.hidden = true;
	}
}

function endMove(page: Page, drop: boolean): void {
	const move = page.move;
	if (!move) {
		return;
	}
	page.move = null;
	const { table } = move;
	if (move.mover.hasPointerCapture?.(move.pointer)) {
		move.mover.releasePointerCapture(move.pointer);
	}
	move.ghost?.remove();
	move.marker?.remove();
	table.classList.remove('antilia-col-dragging', 'antilia-col-no-drop');
	table.querySelectorAll('.antilia-col-moving').forEach((cell) => cell.classList.remove('antilia-col-moving'));
	if (drop && move.dragging && move.to !== null) {
		moved(page, table, move.from, move.to);
	}
}

/** Sends the move of the column at `from` in front of the one at `to`, and keeps its handle's focus. */
function moved(page: Page, table: HTMLTableElement, from: number, to: number): void {
	const column = columnCells(table)[from]?.getAttribute(COLUMN_ID);
	if (column && table.id) {
		page.refocus = { table: table.id, column, from };
	}
	send(table, MOVE_ACTION, `${from},${to}`);
}

/** An arrow key on a handle: the column moves to the nearest place it may go on that side. */
function keyMove(page: Page, event: KeyboardEvent, mover: HTMLElement): void {
	const table = tableOf(mover);
	const cell = mover.closest('th');
	if (!table || !cell || (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight')) {
		return;
	}
	const cells = columnCells(table);
	const from = cells.indexOf(cell);
	const movable = cells.map((each) => each.querySelector(MOVER) !== null);
	event.preventDefault();
	if (event.key === 'ArrowLeft') {
		for (let to = from - 1; to >= 0; to--) {
			if (isValidMove(movable, from, to)) {
				moved(page, table, from, to);
				return;
			}
		}
	} else {
		for (let to = from + 2; to <= cells.length; to++) {
			if (isValidMove(movable, from, to)) {
				moved(page, table, from, to);
				return;
			}
		}
	}
}

function leastOf(table: HTMLTableElement): number {
	const least = table.getAttribute(MIN_WIDTH);
	return least !== null && PIXELS_PATTERN.test(least) ? Number(least) : LEAST;
}

/** The narrowest the column of `cell` gets by its own data-min-width; 0 for none. */
function ownLeast(cell: Element | undefined): number {
	const least = cell?.getAttribute(COLUMN_MIN_WIDTH) ?? '';
	return PIXELS_PATTERN.test(least) ? Number(least) : 0;
}

/** The narrowest the column of the header cell at `index` is resized to. */
function leastAt(table: HTMLTableElement, index: number): number {
	return Math.max(leastOf(table), ownLeast(headerCells(table)[index]));
}

/**
 * Keeps each column with a data-min-width that wide: the content of its header gets the width the cell's padding and
 * borders leave, which the layout of a table by its content never squeezes, so that the table gets wider instead.
 */
function held(table: HTMLTableElement): void {
	const view = table.ownerDocument.defaultView!;
	for (const cell of headerCells(table)) {
		const least = ownLeast(cell);
		const content = cell.firstElementChild;
		if (least > 0 && content instanceof HTMLElement) {
			const style = view.getComputedStyle(cell);
			const around = [style.paddingLeft, style.paddingRight, style.borderLeftWidth, style.borderRightWidth]
				.reduce((sum, value) => sum + (parseFloat(value) || 0), 0);
			content.style.minWidth = px(Math.max(0, least - around));
		}
	}
}

function fits(table: HTMLTableElement): boolean {
	return table.getAttribute(RESIZE) === 'fit';
}

/** The widths `widths` of the table's header cells with the one at `index` changed by `delta`, as the table resizes. */
function resized(table: HTMLTableElement, widths: number[], index: number, delta: number): number[] {
	const least = leastAt(table, index);
	const next = widths.slice();
	if (fits(table)) {
		const neighbour = index + 1;
		if (neighbour >= widths.length) {
			return next;
		}
		const lowest = Math.min(0, least - widths[index]);
		const highest = Math.max(0, widths[neighbour] - leastAt(table, neighbour));
		const change = Math.min(highest, Math.max(lowest, delta));
		next[index] = widths[index] + change;
		next[neighbour] = widths[neighbour] - change;
	} else {
		next[index] = Math.min(MOST, Math.max(Math.min(least, widths[index]), widths[index] + delta));
	}
	return next;
}

/** The table's own colgroup, made with a column for each of `count` header cells when it has none. */
function colgroupOf(table: HTMLTableElement, count: number): Element {
	const found = Array.from(table.children).find((each) => each.matches(COLGROUP));
	if (found) {
		return found;
	}
	const document = table.ownerDocument;
	const colgroup = document.createElement('colgroup');
	colgroup.className = COLGROUP.slice(COLGROUP.indexOf('.') + 1);
	for (let index = 0; index < count; index++) {
		colgroup.appendChild(document.createElement('col'));
	}
	table.insertBefore(colgroup, table.tHead ?? table.tBodies[0] ?? null);
	return colgroup;
}

/** The room the borders between and around `count` columns take across the table, in pixels. */
function spacingOf(table: HTMLTableElement, count: number): number {
	const style = table.ownerDocument.defaultView?.getComputedStyle(table);
	if (!style || style.borderCollapse === 'collapse') {
		return 0;
	}
	return (parseFloat(style.borderSpacing) || 0) * (count + 1);
}

/** Whether the table's last header cell is the empty one that ends each row. */
function endsWithFiller(table: HTMLTableElement): boolean {
	return headerCells(table).at(-1)?.classList.contains(FILLER) ?? false;
}

/**
 * Gives the table's columns `widths`, the table as wide as them but when it keeps its width. A table as wide as its
 * parent whose columns stretch it stays at least that wide: its empty last column takes what the others leave.
 */
function apply(table: HTMLTableElement, widths: number[]): void {
	const cols = Array.from(colgroupOf(table, widths.length).children) as HTMLElement[];
	if (cols.length !== widths.length) {
		return;
	}
	const filling = table.hasAttribute(FILL) && !fits(table) && endsWithFiller(table);
	cols.forEach((col, index) => {
		if (filling && index === cols.length - 1) {
			col.removeAttribute(WIDTH);
			col.style.removeProperty('width');
			return;
		}
		const width = `${Math.round(widths[index])}px`;
		col.setAttribute(WIDTH, width);
		col.style.width = width;
	});
	table.style.tableLayout = 'fixed';
	if (!fits(table) && !filling) {
		table.removeAttribute(FILL);
	}
	if (filling) {
		const others = widths.slice(0, -1).reduce((sum, width) => sum + width, 0);
		table.style.width = `max(100%, ${Math.round(others + FILLER_LEAST + spacingOf(table, widths.length))}px)`;
	} else if (!table.hasAttribute(FILL)) {
		table.style.width = `${Math.round(widths.reduce((sum, width) => sum + width, 0))}px`;
	}
	labelled(table);
}

/** Sends the widths of the table's header cells, and keeps them until the server answered. */
function sendWidths(page: Page, table: HTMLTableElement): void {
	const cells = headerCells(table);
	const sent: Sent = {
		columns: cells.map((cell) => cell.getAttribute(COLUMN_ID)),
		widths: cells.map((cell) => cell.getBoundingClientRect().width),
		call: null,
	};
	const value = cells
		.map((cell) => [cell.getAttribute(COLUMN_ID), Math.round(cell.getBoundingClientRect().width)] as const)
		.filter(([id, width]) => id !== null && ID_PATTERN.test(id) && width > 0)
		.map(([id, width]) => `${id}:${Math.min(MOST, width)}`)
		.join(',');
	page.firing = sent;
	send(table, RESIZE_ACTION, value);
	page.firing = null;
	if (table.id && sent.call !== null) {
		page.sent.set(table.id, sent);
	}
}

function startResize(page: Page, event: PointerEvent, resizer: HTMLElement): void {
	const table = tableOf(resizer);
	const cell = resizer.closest('th');
	if (!table || !cell) {
		return;
	}
	event.preventDefault();
	resizer.focus();
	resizer.setPointerCapture?.(event.pointerId);
	const widths = headerCells(table).map((each) => each.getBoundingClientRect().width);
	table.classList.add('antilia-resizing');
	const guide = made(page, table, 'antilia-col-resize-guide');
	const label = page.document.createElement('span');
	label.className = 'antilia-col-resize-label';
	guide.appendChild(label);
	const band = made(page, table, 'antilia-col-resize-band');
	page.resize = { table, pointer: event.pointerId, resizer, index: cell.cellIndex, x: event.clientX, widths,
		next: widths, guide, label, band };
	dragResize(page, event);
}

function dragResize(page: Page, event: PointerEvent): void {
	const resize = page.resize!;
	const { table, index } = resize;
	const view = page.document.defaultView!;
	resize.next = resized(table, resize.widths, index, event.clientX - resize.x);
	const span = spanOf(table, view);
	const left = headerCells(table)[index].getBoundingClientRect().left;
	const width = resize.next[index];
	resize.guide.style.left = px(left + width + view.scrollX);
	resize.guide.style.top = px(span.top);
	resize.guide.style.height = px(span.height);
	resize.label.textContent = `${Math.round(width)} px`;
	resize.band.style.left = px(left + view.scrollX);
	resize.band.style.top = px(span.top);
	resize.band.style.width = px(width);
	resize.band.style.height = px(span.height);
}

function endResize(page: Page, drop: boolean): void {
	const resize = page.resize;
	if (!resize) {
		return;
	}
	page.resize = null;
	if (resize.resizer.hasPointerCapture?.(resize.pointer)) {
		resize.resizer.releasePointerCapture(resize.pointer);
	}
	resize.guide.remove();
	resize.band.remove();
	resize.table.classList.remove('antilia-resizing');
	if (drop && resize.next.some((width, index) => width !== resize.widths[index])) {
		apply(resize.table, resize.next);
		sendWidths(page, resize.table);
	}
}

/** An arrow key on an edge: the column one step narrower or wider, its widths sent once the keys rest. */
function keyResize(page: Page, event: KeyboardEvent, resizer: HTMLElement): void {
	const table = tableOf(resizer);
	const cell = resizer.closest('th');
	if (!table || !cell || (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight')) {
		return;
	}
	event.preventDefault();
	const step = (event.shiftKey ? 1 : STEP) * (event.key === 'ArrowLeft' ? -1 : 1);
	const widths = headerCells(table).map((each) => each.getBoundingClientRect().width);
	apply(table, resized(table, widths, cell.cellIndex, step));
	const view = page.document.defaultView!;
	view.clearTimeout(page.waiting.get(table));
	page.waiting.set(table, view.setTimeout(() => flush(page, table), SEND_DELAY));
}

/** Sends the widths the keys gave `table`, if they wait to be sent. */
function flush(page: Page, table: HTMLTableElement): void {
	if (!page.waiting.has(table)) {
		return;
	}
	page.document.defaultView?.clearTimeout(page.waiting.get(table));
	page.waiting.delete(table);
	if (table.isConnected) {
		sendWidths(page, table);
	}
}

const watched = new WeakSet<HTMLTableElement>();

/** Measures the table again once it or what holds it changes its size. */
function watch(table: HTMLTableElement, parent: Element): void {
	const view = table.ownerDocument.defaultView;
	if (watched.has(table) || !view?.ResizeObserver) {
		return;
	}
	watched.add(table);
	// In the next frame, as what it writes may resize what is observed.
	const observer = new view.ResizeObserver(() => view.requestAnimationFrame(() => widened(table)));
	observer.observe(table);
	observer.observe(parent);
}

/** Marks a table wider than its parent, whose navigation then stays in view as the page scrolls it sideways. */
function widened(table: HTMLTableElement): void {
	const parent = table.parentElement;
	if (!parent) {
		return;
	}
	watch(table, parent);
	const wider = table.offsetWidth > parent.clientWidth + 1;
	table.classList.toggle(WIDER, wider);
	if (wider) {
		table.style.setProperty(PARENT_WIDTH, `${parent.clientWidth}px`);
	} else {
		table.style.removeProperty(PARENT_WIDTH);
	}
}

/** Tells assistive technologies the width of each column its edge resizes. */
function labelled(table: HTMLTableElement): void {
	widened(table);
	for (const cell of headerCells(table)) {
		const resizer = Array.from(cell.children).find((each) => each.matches(RESIZER));
		if (resizer) {
			resizer.setAttribute('aria-valuenow', String(Math.round(cell.getBoundingClientRect().width)));
			resizer.setAttribute('aria-valuemin', String(Math.max(leastOf(table), ownLeast(cell))));
			resizer.setAttribute('aria-valuemax', String(MOST));
		}
	}
}

/**
 * Holds the columns of the tables in `root` at their minimum widths, and makes those whose columns are resized to the
 * pixels of their columns as wide as them.
 */
function scan(page: Page, root: ParentNode): void {
	const tables = [
		...(root instanceof Element && root.matches(TABLE) ? [root as HTMLTableElement] : []),
		...Array.from(root.querySelectorAll<HTMLTableElement>(TABLE)),
	];
	for (const table of tables) {
		held(table);
		if (!table.hasAttribute(RESIZE)) {
			if (headerCells(table).some((cell) => ownLeast(cell) > 0)) {
				widened(table);
			}
			continue;
		}
		const colgroup = Array.from(table.children).find((each) => each.matches(COLGROUP));
		const widths = colgroup ? Array.from(colgroup.children).map((col) => col.getAttribute(WIDTH)?.match(WIDTH_PATTERN)) : [];
		if (colgroup && !table.hasAttribute(FILL) && widths.length > 0 && widths.every((width) => width)) {
			Array.from(colgroup.children).forEach((col, index) => {
				(col as HTMLElement).style.width = `${widths[index]![1]}px`;
			});
			table.style.tableLayout = 'fixed';
			table.style.width = `${widths.reduce((sum, width) => sum + Number(width![1]), 0)}px`;
		}
		const sent = page.sent.get(table.id);
		if (sent && page.resize?.table !== table) {
			const columns = headerCells(table).map((cell) => cell.getAttribute(COLUMN_ID));
			if (columns.length === sent.columns.length && columns.every((id, index) => id === sent.columns[index])) {
				apply(table, sent.widths);
				continue;
			}
		}
		labelled(table);
	}
}

/**
 * Gives the focus back to the handle of the column moved, once the server rendered its table with the column moved:
 * another call, such as a push, may end before.
 */
function refocus(page: Page): void {
	const kept = page.refocus;
	const table = kept ? page.document.getElementById(kept.table) : null;
	if (!kept || !(table instanceof HTMLTableElement)) {
		return;
	}
	const cells = columnCells(table);
	const cell = cells.find((each) => each.getAttribute(COLUMN_ID) === kept.column);
	if (cell && cells.indexOf(cell) === kept.from) {
		return;
	}
	page.refocus = null;
	const mover = cell?.querySelector<HTMLElement>(MOVER);
	if (mover) {
		page.document.defaultView!.setTimeout(() => mover.focus(), 0);
	}
}

function start(document: Document): void {
	if (started.has(document)) {
		return;
	}
	started.add(document);
	const page: Page = { document, move: null, resize: null, refocus: null, waiting: new Map(),
		sent: new Map(), firing: null };
	document.addEventListener('pointerdown', (event) => {
		const target = event.target instanceof Element ? event.target : null;
		if (event.button !== 0 || !target || page.move || page.resize) {
			return;
		}
		const mover = target.closest<HTMLElement>(MOVER);
		const resizer = target.closest<HTMLElement>(RESIZER);
		if (mover && tableOf(mover)) {
			startMove(page, event, mover);
		} else if (resizer && tableOf(resizer)) {
			startResize(page, event, resizer);
		}
	});
	document.addEventListener('pointermove', (event) => {
		if (page.move?.pointer === event.pointerId) {
			dragMove(page, event);
		} else if (page.resize?.pointer === event.pointerId) {
			dragResize(page, event);
		}
	});
	const end = (drop: boolean) => (event: PointerEvent) => {
		if (page.move?.pointer === event.pointerId) {
			endMove(page, drop);
		} else if (page.resize?.pointer === event.pointerId) {
			endResize(page, drop);
		}
	};
	document.addEventListener('pointerup', end(true));
	document.addEventListener('pointercancel', end(false));
	document.addEventListener('keydown', (event) => {
		if (event.key === 'Escape' && (page.move || page.resize)) {
			event.preventDefault();
			endMove(page, false);
			endResize(page, false);
			return;
		}
		const target = event.target instanceof Element ? event.target : null;
		if (target?.matches(MOVER) && tableOf(target)) {
			keyMove(page, event, target as HTMLElement);
		} else if (target?.matches(RESIZER) && tableOf(target)) {
			keyResize(page, event, target as HTMLElement);
		}
	});
	const bails = window.Bails;
	bails?.onNodeAdded((element) => scan(page, element));
	// Widths still waiting go before another call, whose answer would draw the table with those the server kept (#719).
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_INIT ?? '/ajax/call/init', (_, call: unknown) => {
		if (page.firing && page.firing.call === null) {
			page.firing.call = call;
		}
		for (const table of [...page.waiting.keys()]) {
			flush(page, table);
		}
	});
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE ?? '/ajax/call/done', (_, call: unknown) => {
		for (const [id, sent] of page.sent) {
			if (sent.call === call) {
				page.sent.delete(id);
			}
		}
		scan(page, document);
		refocus(page);
	});
	scan(page, document);
}

start(document);
