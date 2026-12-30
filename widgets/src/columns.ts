/*
 * The columns of the data tables of antilia-widgets that the user arranges (#410), Bails' own module: a column moved by
 * the handle of its header, button.antilia-col-mover, dragged by a pointer, a pen or a finger with a marker where it
 * drops, or by the arrow keys, or by the header itself, dragged with the mouse (#1559), among the columns that move; a column resized by the edge of its header,
 * .antilia-col-resizer, dragged with a guide and the width shown, or by the arrow keys, keeping the table's width or
 * stretching it, as its data-dt-resize says, never narrower than its data-dt-min-width. A move is sent as the table's
 * action _antilia-move-column, `<from>,<to>`, and the server renders the table again; the widths of the columns as
 * _antilia-resize-columns, `<id>:<pixels>,…`, by the ids of their header cells, data-dt-column-id. It writes no markup:
 * it makes the elements of the drag, the ghost with a copy of the header cell, the marker and the guide, sets their
 * text, classes and styles, and the widths of the columns. A table of the application's own (#1189), data-antilia-columns="own",
 * gets its handles and edges here too, and the widths its data-antilia-widths says, or, until the user resizes one, the
 * shares its data-antilia-shares does (#1365).
 */

/** The data tables, and the tables of the tree grids (#416). */
const TABLE = 'table[data-antilia-table], table[data-antilia-columns]';

/** A table the application writes itself, and its attributes (#1189). */
const OWN = 'table[data-antilia-columns="own"]';
const OWN_WIDTHS = 'data-antilia-widths';
const OWN_SHARES = 'data-antilia-shares';
const KEEP_WIDTHS = 'data-antilia-keep-widths';
const RESIZE_LABEL = 'data-antilia-resize-label';
const MOVE_LABEL = 'data-antilia-move-label';
const FIXED = 'data-antilia-fixed';

/** The drawing of a handle, as the server draws it. */
const SVG = 'http://www.w3.org/2000/svg';
const DOTS = 'M2 2h2v2H2zM6 2h2v2H6zM2 7h2v2H2zM6 7h2v2H6zM2 12h2v2H2zM6 12h2v2H6z';

/** The most elements the copy of a header cell has. */
const COPY_MOST = 200;

/** What a header cell's copy leaves out: what runs, loads or floats, and the edge that resizes. */
const NOT_COPIED = 'script, style, link, template, iframe, object, embed, audio, video, dialog, [popover], .antilia-col-resizer';

/** The attributes an HTML element keeps in a header cell's copy: those it is drawn by. */
const COPIED = new Set(['class', 'type', 'value', 'checked', 'disabled', 'open', 'src', 'srcset', 'sizes', 'alt', 'width',
	'height', 'dir', 'lang']);

/** The attributes an SVG element loses in a header cell's copy. */
const SVG_NOT_COPIED = /^(?:id|name|style|tabindex|on.*|data-.*)$/i;

/** What in a header cell the mouse uses itself, so that it does not drag the column. */
const INTERACTIVE = 'button, input, select, textarea, label, summary, dialog, [popover], [contenteditable], [draggable="true"]';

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

/** The share of a column, in percent. */
const SHARE_PATTERN = /^(\d{1,3}(?:\.\d{1,6})?)%$/;

/** The attribute of a table as wide as its parent. */
const FILL = 'data-dt-fill';

/** The class of a table wider than its parent. */
const WIDER = 'antilia-resizable-columns-wider';

/** The property of a table wider than its parent that holds the parent's width. */
const PARENT_WIDTH = '--antilia-resizable-columns-parent-width';

/** The class of a table whose columns stretch it, and of one whose columns it laid out by their content (#797). */
const STRETCH = 'antilia-resizable-columns-stretch';
const LAID_OUT = 'antilia-resizable-columns-laid-out';

/** The class of a table laid out by the shares of its columns, whose cells wrap (#1074). */
const SHARED = 'antilia-resizable-columns-shared';

/** The body of a table of a height, which scrolls its rows, and the table of those rows. */
const BODY = '.ant-data-table-body';
const ROWS = 'table.ant-data-table-rows';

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
	/** Whether the handle was pressed, not the header around it. */
	handle: boolean;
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
	/** Whether the click that ends a drag is still to come, which is not one on the header. */
	dragged: boolean;
	resize: Resize | null;
	/** The table and the column whose handle gets the focus back once the server rendered the table again. */
	refocus: { table: string; column: string; from: number } | null;
	/** The widths waiting to be sent, by table. */
	waiting: Map<HTMLTableElement, number>;
	/** The widths sent and not answered yet, by the table's id. */
	sent: Map<string, Sent>;
	/** The widths being sent, whose call the next call begun is. */
	firing: Sent | null;
	/** The widths by their content of the columns of the tables laid out so, by the table's id (#797). */
	contents: Map<string, Content>;
}

/** The widths a table's columns take by their content, which it keeps as the server draws it again. */
interface Content {
	/** The columns' ids, null for a column without one. */
	columns: Array<string | null>;
	widths: number[];
	/** Whether the table is as wide as its parent. */
	fill: boolean;
	/** Whether it had no rows as it was measured, for one laid out by its content. */
	empty?: boolean;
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
	if (table.matches(OWN)) {
		const last = Array.from(table.tHead?.rows ?? []).reverse()
			.find((each) => Array.from(each.cells).some((cell) => cell.tagName === 'TH'));
		return last ? Array.from(last.cells) : [];
	}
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
		.filter((row) => row.matches(HEADERS) || row.hasAttribute('data-key')
			|| (table.matches(OWN) && row.cells.length === headerCells(table).length))
		.map((row) => row.cells[index])
		.filter((cell): cell is HTMLTableCellElement => cell !== undefined);
}

/** The handle of the column whose header the mouse pressed at `target`, but for what the header has of its own to press. */
function moverAround(target: Element): HTMLElement | null {
	const cell = target.closest('th');
	const table = cell && tableOf(cell);
	const own = target.closest(INTERACTIVE);
	if (!cell || !table || (own && cell.contains(own)) || !columnCells(table).includes(cell)) {
		return null;
	}
	return cell.querySelector<HTMLElement>(MOVER);
}

/** Whether `target` is in the header of a column of a table. */
function inHeader(target: Element): boolean {
	const cell = target.closest('th');
	const table = cell && tableOf(cell);
	return !!table && columnCells(table).includes(cell);
}

/**
 * A copy of `source` as it is drawn, by its computed styles, without what is not shown, ids, names, links and handlers;
 * null for what it leaves out. `room` counts the elements it may still have.
 */
function drawn(source: Element, view: Window, room: { left: number }): HTMLElement | SVGElement | null {
	const styles = view.getComputedStyle(source);
	if (room.left <= 0 || styles.display === 'none' || source.matches(NOT_COPIED)) {
		return null;
	}
	room.left--;
	const svg = source.namespaceURI === SVG;
	// A custom element's copy would run its code.
	const custom = !svg && (source.localName.includes('-') || source.hasAttribute('is'));
	const copy = (custom ? source.ownerDocument.createElement('span') : source.cloneNode(false)) as HTMLElement | SVGElement;
	if (custom) {
		copy.setAttribute('class', source.getAttribute('class') ?? '');
	}
	for (const { name } of Array.from(copy.attributes)) {
		if (svg ? SVG_NOT_COPIED.test(name) : !COPIED.has(name)) {
			copy.removeAttribute(name);
		}
	}
	for (const name of Array.from(styles)) {
		copy.style.setProperty(name, styles.getPropertyValue(name));
	}
	for (const [name, value] of [['pointer-events', 'none'], ['animation', 'none'], ['transition', 'none'],
		['view-transition-name', 'none']]) {
		copy.style.setProperty(name, value);
	}
	for (const child of Array.from(source.childNodes)) {
		if (child.nodeType === Node.TEXT_NODE) {
			copy.append(child.nodeValue ?? '');
		} else if (child.nodeType === Node.ELEMENT_NODE) {
			const inner = drawn(child as Element, view, room);
			if (inner) {
				copy.append(inner);
			}
		}
	}
	if (source instanceof HTMLSelectElement && copy instanceof HTMLSelectElement) {
		copy.selectedIndex = source.selectedIndex;
	}
	return copy;
}

/** The colors drawn behind `cell`, the nearest first, down to one that hides those below. */
function behind(cell: Element, view: Window): string[] {
	const colors: string[] = [];
	for (let around = cell.parentElement; around; around = around.parentElement) {
		const color = view.getComputedStyle(around).backgroundColor;
		if (color === 'transparent' || /^rgba\(.*, 0\)$|\/ 0\)$/.test(color)) {
			continue;
		}
		colors.push(color);
		if (!color.startsWith('rgba(') && !color.includes('/')) {
			return colors;
		}
	}
	return [...colors, 'Canvas'];
}

/** Fills `ghost` with a copy of the header cell `cell`, of its size and its colors, which takes no part in the page. */
function showCopy(ghost: HTMLElement, cell: HTMLTableCellElement, view: Window): void {
	ghost.inert = true;
	ghost.setAttribute('aria-hidden', 'true');
	const { width, height } = cell.getBoundingClientRect();
	const colors = behind(cell, view);
	ghost.style.width = px(width);
	ghost.style.backgroundColor = colors.pop()!;
	ghost.style.backgroundImage = colors.map((color) => `linear-gradient(${color}, ${color})`).join(', ');
	const copy = drawn(cell, view, { left: COPY_MOST });
	if (copy) {
		// The cell may stick to its table's top, or be of another size by its borders.
		Object.assign(copy.style, { display: 'table-cell', position: 'static', boxSizing: 'border-box', minWidth: '0',
			maxWidth: 'none', width: px(width), height: px(height) });
		ghost.append(copy);
	}
}

function startMove(page: Page, event: PointerEvent, mover: HTMLElement, handle: boolean): void {
	const table = tableOf(mover);
	const cell = mover.closest('th');
	const from = table && cell ? columnCells(table).indexOf(cell) : -1;
	if (!table || from < 0) {
		return;
	}
	if (handle) {
		event.preventDefault();
		mover.focus();
		mover.setPointerCapture?.(event.pointerId);
	}
	page.move = { table, pointer: event.pointerId, mover, handle, from, x: event.clientX, y: event.clientY,
		dragging: false, to: null, ghost: null, marker: null };
}

function dragMove(page: Page, event: PointerEvent): void {
	const move = page.move!;
	const { table } = move;
	if (!move.dragging) {
		if (Math.abs(event.clientX - move.x) < SLACK && Math.abs(event.clientY - move.y) < SLACK) {
			return;
		}
		const cell = columnCells(table)[move.from];
		// The button may have been let go outside the window, or the table drawn again.
		if (!cell || (!move.handle && (event.buttons === 0 || !move.mover.isConnected))) {
			endMove(page, false);
			return;
		}
		if (!move.handle) {
			move.mover.setPointerCapture?.(move.pointer);
		}
		move.dragging = true;
		move.ghost = made(page, table, 'antilia-col-move-ghost');
		showCopy(move.ghost, cell, page.document.defaultView!);
		table.classList.add('antilia-col-dragging');
		cellsAt(table, cell.cellIndex).forEach((each) => each.classList.add('antilia-col-moving'));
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
	page.dragged = move.dragging;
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
	if (table.matches(OWN)) {
		return;
	}
	const view = table.ownerDocument.defaultView!;
	for (const cell of headerCells(table)) {
		const least = ownLeast(cell);
		const content = cell.firstElementChild;
		if (least > 0 && content instanceof HTMLElement && !content.matches('input')) {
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

/** The index of the column that gives the one at `index` its width in a table that keeps its own; -1 for none. */
function neighbourOf(table: HTMLTableElement, index: number): number {
	return table.matches(OWN)
		? headerCells(table).findIndex((cell, each) => each > index && isOwnColumn(cell))
		: index + 1;
}

/** Whether a header cell names a column its table arranges. */
function isOwnColumn(cell: Element): boolean {
	const id = cell.getAttribute(COLUMN_ID) ?? '';
	return cell.tagName === 'TH' && ID_PATTERN.test(id) && !id.startsWith('_');
}

/** The widths `widths` of the table's header cells with the one at `index` changed by `delta`, as the table resizes. */
function resized(table: HTMLTableElement, widths: number[], index: number, delta: number): number[] {
	const least = leastAt(table, index);
	const next = widths.slice();
	if (fits(table)) {
		const neighbour = neighbourOf(table, index);
		if (neighbour < 0 || neighbour >= widths.length) {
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
	if (found && (!table.matches(OWN) || found.children.length === count)) {
		return found;
	}
	found?.remove();
	const document = table.ownerDocument;
	const colgroup = document.createElement('colgroup');
	colgroup.className = COLGROUP.slice(COLGROUP.indexOf('.') + 1);
	for (let index = 0; index < count; index++) {
		colgroup.appendChild(document.createElement('col'));
	}
	table.insertBefore(colgroup, Array.from(table.children).find((each) => each.matches('colgroup')) ?? table.tHead ?? table.tBodies[0] ?? null);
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
	const total = widths.reduce((sum, width) => sum + width, 0);
	const sharing = table.matches(OWN) && fits(table) && total > 0;
	const filling = table.hasAttribute(FILL) && !fits(table) && endsWithFiller(table);
	cols.forEach((col, index) => {
		if (filling && index === cols.length - 1) {
			col.removeAttribute(WIDTH);
			col.style.removeProperty('width');
			return;
		}
		const width = `${Math.round(widths[index])}px`;
		col.setAttribute(WIDTH, width);
		col.style.width = sharing ? `${widths[index] / total * 100}%` : width;
	});
	table.style.tableLayout = 'fixed';
	if (sharing) {
		table.style.width = '100%';
		labelled(table);
		return;
	}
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
/** Forgets the widths by content of the table's columns, which the user resizes. */
function forget(page: Page, table: HTMLTableElement): void {
	page.contents.delete(table.id);
	refits.delete(table);
	shares.delete(table);
}

function sendWidths(page: Page, table: HTMLTableElement): void {
	forget(page, table);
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
	if (table.matches(OWN)) {
		table.setAttribute(OWN_WIDTHS, value);
	}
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
	forget(page, table);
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
	forget(page, table);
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

/** What lays a table out by its content again once it or what holds it changes its size. */
const refits = new WeakMap<HTMLTableElement, () => void>();

/** The shares the server gave the columns of a table some of which have a least width, in percent (#1058). */
const shares = new WeakMap<HTMLTableElement, number[]>();

/** The width of the content box of the table's parent, in pixels. */
function roomOf(table: HTMLTableElement): number {
	const parent = table.parentElement;
	const style = parent ? table.ownerDocument.defaultView?.getComputedStyle(parent) : null;
	if (!parent || !style) {
		return 0;
	}
	return parent.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0);
}

/** The whole pixels `cells` take by their content in `table`, laid out as wide as that content; [] when hidden. */
function natural(table: HTMLTableElement, cells: HTMLTableCellElement[]): number[] {
	const cols = Array.from(table.children).filter((each) => each.matches('colgroup'))
		.flatMap((colgroup) => Array.from(colgroup.children) as HTMLElement[]);
	const saved = cols.map((col) => col.style.width);
	const { width, tableLayout } = table.style;
	cols.forEach((col) => col.style.removeProperty('width'));
	table.style.width = 'max-content';
	table.style.tableLayout = 'auto';
	const widths = cells.map((cell) => Math.ceil(cell.getBoundingClientRect().width));
	table.style.width = width;
	table.style.tableLayout = tableLayout;
	cols.forEach((col, index) => {
		col.style.width = saved[index];
	});
	return widths.every((each) => each > 0) ? widths : [];
}

/**
 * The widths the columns of the table take by their content, as its rows take them too: those of a table of a height
 * are in a table of their own, inside its body, whose rows may come later: `rows` tells whether they were measured.
 */
function measured(table: HTMLTableElement): { widths: number[]; rows: boolean } {
	const headers = natural(table, headerCells(table));
	const body = Array.from(table.querySelectorAll(BODY)).find((each) => tableOf(each) === table);
	const rows = body?.querySelector<HTMLTableElement>(ROWS);
	const first = rows ? Array.from(rows.tBodies).flatMap((each) => Array.from(each.rows))
		.find((row) => row.cells.length === headers.length) : undefined;
	if (!rows || !first || headers.length === 0) {
		return { widths: headers, rows: !rows };
	}
	const own = withHeaders(rows, headerCells(table), () => natural(rows, Array.from(first.cells)));
	return own.length === headers.length ? { widths: own, rows: true } : { widths: headers, rows: false };
}

/**
 * What `measure` returns while the rows' table `rows` holds, above its rows, plain copies of the header cells `headers`,
 * as Advanced Widgets measures its grids: a column takes its rows' width or its header's text, not the room the head's
 * own styles give it.
 */
function withHeaders<R>(rows: HTMLTableElement, headers: HTMLTableCellElement[], measure: () => R): R {
	const own = rows.tHead;
	const head = own ?? rows.createTHead();
	const copies = head.insertRow();
	copies.setAttribute('aria-hidden', 'true');
	headers.forEach((header) => {
		const copy = header.cloneNode(true) as HTMLElement;
		[copy, ...Array.from(copy.querySelectorAll('[id]'))].forEach((each) => each.removeAttribute('id'));
		// What held() keeps it at is the least it is scaled to, not its content.
		(copy.firstElementChild as HTMLElement | null)?.style.removeProperty('min-width');
		copies.append(copy);
	});
	try {
		return measure();
	} finally {
		(own ? copies : head).remove();
	}
}

/**
 * The widths `base` scaled to share `total` pixels, as Advanced Widgets' ResizableColumns shares them: a column the
 * scale would make narrower than its `least` gets that, and the others share what is left.
 */
function within(base: number[], total: number, least: number[]): number[] {
	const fixed = base.map(() => false);
	const widths = base.slice();
	for (;;) {
		let room = total;
		let shares = 0;
		base.forEach((width, index) => {
			if (fixed[index]) {
				room -= least[index];
			} else {
				shares += width;
			}
		});
		base.forEach((width, index) => {
			widths[index] = fixed[index] ? least[index] : shares > 0 ? Math.max(room, 0) * width / shares : 0;
		});
		let changed = false;
		base.forEach((_, index) => {
			if (!fixed[index] && widths[index] < least[index]) {
				fixed[index] = true;
				changed = true;
			}
		});
		if (!changed) {
			return widths;
		}
	}
}

/**
 * The widths of the columns of the table laid out by their content `content`: as they are, or, for a table as wide as
 * its parent, scaled to its width, as Advanced Widgets scales them, but for the empty one that ends each row, which
 * gets the least it takes. A column with a data-min-width gets no narrower than it, the table then wider than a parent
 * too narrow; the others give it what it needs only down to the narrowest a column is resized to.
 */
function fitted(table: HTMLTableElement, content: Content): number[] {
	const { widths } = content;
	const cells = headerCells(table);
	if (!content.fill) {
		return table.matches(OWN) ? widths.map((width, index) => Math.max(width, ownLeast(cells[index]))) : widths.slice();
	}
	const filler = endsWithFiller(table) ? widths.length - 1 : -1;
	const room = roomOf(table) - spacingOf(table, widths.length) - (filler >= 0 ? FILLER_LEAST : 0);
	const shared = widths.filter((_, index) => index !== filler);
	if (room <= 0 || shared.length === 0) {
		return whole(widths.map((width, index) => index === filler ? FILLER_LEAST : width));
	}
	const total = shared.reduce((sum, width) => sum + width, 0);
	const least = widths.map((width, index) => ownLeast(cells[index]) || Math.min(width * room / total, leastOf(table)))
		.filter((_, index) => index !== filler);
	const scaled = within(shared, room, least);
	return whole(widths.map((_, index) => index === filler ? FILLER_LEAST : scaled.shift()!));
}

/** The widths `widths` in whole pixels that add up to their sum, rounded. */
function whole(widths: number[]): number[] {
	let sum = 0;
	let rounded = 0;
	return widths.map((width) => {
		sum += width;
		const next = Math.round(sum);
		const each = next - rounded;
		rounded = next;
		return each;
	});
}

/**
 * Lays the columns of a table whose columns stretch it, and which the server gave no widths, out by their content, as
 * Advanced Widgets lays those of its JSON grid out (#797): measured as the table is laid out by its content, then
 * fixed, the table as wide as its parent when it is. The table keeps those widths as the server draws it again, but for
 * those of the columns that rows come since are too wide for, which grow (#1832). Once it had rows, one whose columns
 * have less room than they take keeps them all: its cells are cut anyway, and a push would move what the user presses.
 */
function layOut(page: Page, table: HTMLTableElement): void {
	table.classList.add(STRETCH);
	refits.set(table, () => layOut(page, table));
	const columns = headerCells(table).map((cell) => cell.getAttribute(COLUMN_ID));
	const kept = keepsWidths(table) ? page.contents.get(table.id) : undefined;
	let content: Content;
	if (kept && kept.columns.length === columns.length && kept.columns.every((id, index) => id === columns[index])) {
		content = kept;
	} else {
		if (table.getClientRects().length === 0) {
			return;
		}
		const { widths, rows } = measured(table);
		if (widths.length !== columns.length || widths.length === 0) {
			return;
		}
		content = { columns, widths, fill: table.hasAttribute(FILL), empty: !hasRows(table) };
		// Without its rows yet, it is measured again once they come and make it taller.
		if (table.id && rows) {
			page.contents.set(table.id, content);
		}
	}
	if (content.fill && table.getClientRects().length === 0) {
		return;
	}
	if (content.fill) {
		table.setAttribute(FILL, '');
	}
	apply(table, fitted(table, content));
	table.classList.add(LAID_OUT);
	const first = content.empty;
	content.empty = first && !hasRows(table);
	if (content === kept && (first || !squeezed(table, content)) && cuts(table)) {
		const { widths } = measured(table);
		if (widths.some((width, index) => width > content.widths[index])) {
			content.widths = content.widths.map((width, index) => Math.max(width, widths[index]));
			apply(table, fitted(table, content));
		}
	}
}

/** Whether the table shows a row, each with its cells. */
function hasRows(table: HTMLTableElement): boolean {
	const count = headerCells(table).length;
	return Array.from(table.querySelectorAll<HTMLTableRowElement>('tbody tr'))
		.some((row) => row.cells.length === count && tableOf(row) === table);
}

/** Whether the table is as wide as its parent, which has less room than the columns take by their content. */
function squeezed(table: HTMLTableElement, content: Content): boolean {
	const count = content.widths.length - (endsWithFiller(table) ? 1 : 0);
	const taken = content.widths.slice(0, count).reduce((sum, width) => sum + width, 0);
	return content.fill && taken >= roomOf(table) - spacingOf(table, content.widths.length);
}

/** Whether a cell of the table's rows is too narrow for what it holds. */
function cuts(table: HTMLTableElement): boolean {
	const count = headerCells(table).length;
	return Array.from(table.querySelectorAll<HTMLTableRowElement>('tbody tr'))
		.filter((row) => row.cells.length === count && tableOf(row) === table)
		.some((row) => Array.from(row.cells).some((cell) => cell.scrollWidth > cell.clientWidth));
}

/**
 * The shares, in percent, the server gives the columns of the table that fill its parent, when one of them has a least
 * width, which a layout by shares does not hold; null otherwise. The empty last column has none.
 */
function sharesOf(table: HTMLTableElement): number[] | null {
	const colgroup = Array.from(table.children).find((each) => each.matches(COLGROUP));
	const cells = headerCells(table);
	if (!colgroup || fits(table) || !table.hasAttribute(FILL) || colgroup.children.length !== cells.length
		|| !cells.some((cell) => ownLeast(cell) > 0)) {
		return null;
	}
	const filler = endsWithFiller(table) ? cells.length - 1 : -1;
	const given = Array.from(colgroup.children)
		.map((col, index) => index === filler ? 0 : Number(col.getAttribute(WIDTH)?.match(SHARE_PATTERN)?.[1] ?? NaN));
	return given.every((share) => Number.isFinite(share)) ? given : null;
}

/**
 * Lays out the columns the server gave the shares `given` as `fitted` does those measured: a column gets its share of
 * the room, or its least width, the table then wider than its parent.
 */
function layOutShares(page: Page, table: HTMLTableElement, given: number[]): void {
	shares.set(table, given);
	refits.set(table, () => layOutShares(page, table, given));
	if (table.getClientRects().length === 0) {
		return;
	}
	const cells = headerCells(table);
	const room = roomOf(table) - spacingOf(table, cells.length) - (endsWithFiller(table) ? FILLER_LEAST : 0);
	const sum = given.reduce((total, share) => total + share, 0);
	if (cells.length !== given.length || room <= 0 || sum <= 0) {
		return;
	}
	const columns = cells.map((cell) => cell.getAttribute(COLUMN_ID));
	table.setAttribute(FILL, '');
	apply(table, fitted(table, { columns, widths: given.map((share) => room * share / sum), fill: true }));
	table.classList.add(LAID_OUT, SHARED);
}

/** Whether the columns of the table stretch it and the server gave them no widths, or this module laid them out. */
function byContent(table: HTMLTableElement): boolean {
	if (fits(table)) {
		return false;
	}
	if (table.classList.contains(LAID_OUT)) {
		return refits.has(table);
	}
	const colgroup = Array.from(table.children).find((each) => each.matches(COLGROUP));
	return !colgroup || Array.from(colgroup.children).every((col) => !col.hasAttribute(WIDTH));
}

/** Measures the table again once it or what holds it changes its size. */
function watch(table: HTMLTableElement, parent: Element): void {
	const view = table.ownerDocument.defaultView;
	if (watched.has(table) || !view?.ResizeObserver) {
		return;
	}
	watched.add(table);
	// In the next frame, as what it writes may resize what is observed.
	const observer = new view.ResizeObserver(() => view.requestAnimationFrame(() => {
		refits.get(table)?.();
		widened(table);
	}));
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

/** Whether the table keeps the widths its columns took by their content as it is drawn again. */
function keepsWidths(table: HTMLTableElement): boolean {
	return !table.matches(OWN) || table.hasAttribute(KEEP_WIDTHS);
}

/** Puts the handles and the edges into the header cells of a table of the application's own, where they are missing. */
function equip(table: HTMLTableElement): void {
	const move = table.getAttribute(MOVE_LABEL);
	const resize = table.getAttribute(RESIZE_LABEL);
	const fixed = (table.getAttribute(FIXED) ?? '').split(',');
	headerCells(table).forEach((cell, index) => {
		const moves = move !== null && isOwnColumn(cell) && !fixed.includes(cell.getAttribute(COLUMN_ID)!);
		const resizes = resize !== null && isOwnColumn(cell) && (!fits(table) || neighbourOf(table, index) >= 0);
		const mover = Array.from(cell.children).find((each) => each.matches(MOVER));
		const resizer = Array.from(cell.children).find((each) => each.matches(RESIZER));
		if (!moves) {
			mover?.remove();
		} else if (!mover) {
			cell.prepend(madeMover(table.ownerDocument, move));
		}
		if (!resizes) {
			resizer?.remove();
		} else if (!resizer) {
			cell.append(madeResizer(table.ownerDocument, resize));
		}
	});
}

function madeMover(document: Document, label: string): HTMLElement {
	const mover = document.createElement('button');
	mover.type = 'button';
	mover.className = 'antilia-col-mover';
	mover.title = label;
	mover.setAttribute('aria-label', label);
	const drawing = document.createElementNS(SVG, 'svg');
	const attributes = { 'aria-hidden': 'true', focusable: 'false', viewBox: '0 0 10 16', width: '8', height: '14' };
	Object.entries(attributes).forEach(([name, value]) => drawing.setAttribute(name, value));
	const dots = document.createElementNS(SVG, 'path');
	dots.setAttribute('fill', 'currentColor');
	dots.setAttribute('d', DOTS);
	drawing.append(dots);
	mover.append(drawing);
	return mover;
}

function madeResizer(document: Document, label: string): HTMLElement {
	const resizer = document.createElement('span');
	resizer.className = RESIZER.slice(1);
	resizer.tabIndex = 0;
	resizer.title = label;
	const attributes = { role: 'separator', 'aria-orientation': 'vertical', 'aria-label': label };
	Object.entries(attributes).forEach(([name, value]) => resizer.setAttribute(name, value));
	return resizer;
}

/**
 * Gives the columns of a table of the application's own the widths the user gave them, those without one as wide as
 * they are; false when the user gave none.
 */
function applyOwn(table: HTMLTableElement): boolean {
	const given = new Map((table.getAttribute(OWN_WIDTHS) ?? '').split(',')
		.map((pair) => pair.split(':'))
		.filter(([id, width]) => ID_PATTERN.test(id) && PIXELS_PATTERN.test(width ?? '') && Number(width) > 0)
		.map(([id, width]) => [id, Number(width)]));
	const cells = headerCells(table);
	const widths = cells.map((cell) => given.get(cell.getAttribute(COLUMN_ID) ?? ''));
	if (widths.every((width) => width === undefined)) {
		return false;
	}
	if (widths.some((width) => width === undefined) && table.getClientRects().length === 0) {
		// Measured once it is shown.
		refits.set(table, () => {
			refits.delete(table);
			applyOwn(table);
		});
		widened(table);
		return true;
	}
	refits.delete(table);
	apply(table, widths.map((width, index) => width ?? cells[index].getBoundingClientRect().width));
	return true;
}

/** The tables of the application's own that fill their parent, whose data-dt-fill `apply` removes. */
const filling = new WeakSet<HTMLTableElement>();

/**
 * Lays a table of the application's own out by the shares the server gives its columns, `<id>:<percent>,…`; false when
 * it gives none. A column without one keeps the width of its content, and the others share what is left of the width of
 * the parent, or, for a table that stretches without filling it, of the width the table has.
 */
function layOutOwnShares(table: HTMLTableElement): boolean {
	const given = new Map((table.getAttribute(OWN_SHARES) ?? '').split(',')
		.map((pair) => pair.split(':'))
		.filter(([id, share]) => ID_PATTERN.test(id) && SHARE_PATTERN.test(`${share}%`))
		.map(([id, share]) => [id, Number(share)]));
	const cells = headerCells(table);
	const own = cells.map((cell) => given.get(cell.getAttribute(COLUMN_ID) ?? ''));
	const sum = own.reduce<number>((total, share) => total + (share ?? 0), 0);
	if (sum <= 0) {
		return false;
	}
	if (table.hasAttribute(FILL)) {
		filling.add(table);
	}
	const fills = filling.has(table) || fits(table);
	refits.set(table, () => layOutOwnShares(table));
	if (table.getClientRects().length === 0 || (!fills && table.classList.contains(LAID_OUT))) {
		return true;
	}
	const content = own.includes(undefined) ? natural(table, cells) : [];
	const kept = own.map((share, index) =>
		share === undefined ? content[index] ?? cells[index].getBoundingClientRect().width : 0);
	const room = (fills ? roomOf(table) : table.getBoundingClientRect().width) - spacingOf(table, cells.length)
		- kept.reduce((total, width) => total + width, 0);
	const base = own.map((share) => Math.max(room, 0) * (share ?? 0) / sum);
	const least = cells.map((cell, index) => own[index] === undefined
		? kept[index]
		: Math.max(ownLeast(cell), room > 0 ? Math.min(base[index], leastOf(table)) : leastOf(table)));
	const total = Math.max(room, 0) + kept.reduce((all, width) => all + width, 0);
	apply(table, whole(within(base, total, least)));
	table.classList.add(LAID_OUT, SHARED);
	return true;
}

/** Lays a table of the application's own that keeps its width out by the widths its columns have. */
function layOutFit(page: Page, table: HTMLTableElement): void {
	const cells = headerCells(table);
	const columns = cells.map((cell) => cell.getAttribute(COLUMN_ID));
	const kept = keepsWidths(table) ? page.contents.get(table.id) : undefined;
	if (kept?.columns.length === columns.length && kept.columns.every((id, index) => id === columns[index])) {
		apply(table, kept.widths);
		return;
	}
	if (!keepsWidths(table) || cells.length === 0 || table.getClientRects().length === 0) {
		return;
	}
	const widths = cells.map((cell) => cell.getBoundingClientRect().width);
	page.contents.set(table.id, { columns, widths, fill: false });
	apply(table, widths);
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
		if (table.matches(OWN)) {
			equip(table);
		}
		held(table);
		const given = sharesOf(table) ?? (table.classList.contains(LAID_OUT) ? shares.get(table) : undefined);
		if (!table.hasAttribute(RESIZE)) {
			if (given) {
				layOutShares(page, table, given);
			}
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
		if (table.matches(OWN) && page.resize?.table !== table && !page.waiting.has(table)) {
			if (applyOwn(table)) {
				continue;
			}
			if (layOutOwnShares(table)) {
				labelled(table);
				continue;
			}
			if (fits(table)) {
				layOutFit(page, table);
			}
		}
		if (!sent && given) {
			layOutShares(page, table, given);
		} else if (!sent && byContent(table)) {
			layOut(page, table);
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
	const page: Page = { document, move: null, dragged: false, resize: null, refocus: null, waiting: new Map(),
		sent: new Map(), firing: null, contents: new Map() };
	document.addEventListener('pointerdown', (event) => {
		page.dragged = false;
		const target = event.target instanceof Element ? event.target : null;
		if (event.button !== 0 || !target || page.move || page.resize) {
			return;
		}
		const mover = target.closest<HTMLElement>(MOVER);
		const resizer = target.closest<HTMLElement>(RESIZER);
		if (mover && tableOf(mover)) {
			startMove(page, event, mover, true);
		} else if (resizer && tableOf(resizer)) {
			startResize(page, event, resizer);
		} else if (event.pointerType === 'mouse' && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey) {
			const around = moverAround(target);
			if (around) {
				startMove(page, event, around, false);
			}
		}
	});
	// The browser's own drag, of a header's link, would end the column's.
	document.addEventListener('dragstart', (event) => {
		const target = event.target instanceof Element ? event.target : (event.target as Node | null)?.parentElement;
		if (target && !target.closest('[draggable="true"]') && inHeader(target)) {
			event.preventDefault();
		}
	});
	document.addEventListener('selectstart', (event) => {
		if (page.move) {
			event.preventDefault();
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
	// A handle's click, or a drag's, is not the header cell's own, which may sort the table.
	document.addEventListener('click', (event) => {
		if (page.dragged && event.detail > 0) {
			page.dragged = false;
			event.preventDefault();
			event.stopImmediatePropagation();
			return;
		}
		const handle = event.target instanceof Element ? event.target.closest(`${MOVER}, ${RESIZER}`) : null;
		if (handle && tableOf(handle)?.matches(OWN)) {
			event.stopPropagation();
		}
	}, true);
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
