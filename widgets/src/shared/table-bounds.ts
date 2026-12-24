/*
 * The tables of a rich text held to a size the browser can draw and edit (#1668). ProseMirror holds a table as a grid as
 * wide as its widest row, and writes a cell wherever a row falls short of it once the table is edited: a short text of
 * one huge `colspan`, or of one row of a thousand cells above a thousand rows of one, asks for more cells than a page
 * can hold. A text whose tables ask for too many more than they have loses their spans, and what tables those do not
 * mend, but for their content.
 */

/** How many cells the tables of a text may ask for besides those they have; a merged cell asks for those it covers. */
export const MOST_ADDED_CELLS = 50_000;

/** What this module reads of a node of ProseMirror's, which never changes, and how it makes another. */
export interface ReadNode<N> {
	readonly type: {
		readonly spec: { readonly tableRole?: string };
		create(attrs: Record<string, unknown>, content: N[], marks: readonly unknown[]): N;
	};
	readonly attrs: Record<string, unknown>;
	readonly marks: readonly unknown[];
	readonly isTextblock: boolean;
	readonly isLeaf: boolean;
	forEach(visit: (child: N) => void): void;
}

function childrenOf<N extends ReadNode<N>>(node: N): N[] {
	const children: N[] = [];
	node.forEach((child) => children.push(child));
	return children;
}

/** How many cells the grid of `rows`, each cell as its columns and its rows, has besides those of the rows. */
export function addedCells(rows: ReadonlyArray<ReadonlyArray<readonly [number, number]>>): number {
	// how many columns more, or fewer, the cells of the rows above take from each row on
	const changes = new Float64Array(rows.length + 1);
	let above = 0;
	let widest = 0;
	let cells = 0;
	rows.forEach((row, at) => {
		above += changes[at];
		let width = above;
		for (const [columns, spanned] of row) {
			width += columns;
			if (spanned > 1 && at + 1 < rows.length) {
				changes[at + 1] += columns;
				changes[Math.min(rows.length, at + spanned)] -= columns;
			}
		}
		widest = Math.max(widest, width);
		cells += row.length;
	});
	return Math.max(0, widest * rows.length - cells);
}

/** The span `value` says, 1 for none. */
function span(value: unknown): number {
	return Math.max(1, Math.floor(Number(value)) || 1);
}

/** The cells the table `table` asks for besides those it has, its spans told or not. */
function addedBy<N extends ReadNode<N>>(table: N, spans: boolean): number {
	return addedCells(
		childrenOf(table).map((row) => childrenOf(row).map((cell) => (spans ? [span(cell.attrs.colspan), span(cell.attrs.rowspan)] : [1, 1])))
	);
}

/** What the nodes ask for, each counted once: an edit makes anew only those around it. */
const counted = new WeakMap<object, number>();

/** The cells the tables in `node`, itself among them, ask for besides those they have. */
function addedIn<N extends ReadNode<N>>(node: N): number {
	if (node.isTextblock || node.isLeaf) {
		return 0;
	}
	let added = counted.get(node);
	if (added === undefined) {
		added = node.type.spec.tableRole === 'table' ? addedBy(node, true) : 0;
		for (const child of childrenOf(node)) {
			added += addedIn(child);
		}
		counted.set(node, added);
	}
	return added;
}

/** `doc`, or one in its place whose tables ask for no more than `most` cells they have not. */
export function boundTables<N extends ReadNode<N>>(doc: N, most = MOST_ADDED_CELLS): N {
	if (addedIn(doc) <= most) {
		return doc;
	}
	let left = most;
	const made = (node: N, content: N[], attrs = node.attrs): N => node.type.create(attrs, content, node.marks);
	const within = (node: N): N[] => childrenOf(node).flatMap(bounded);
	function bounded(node: N): N[] {
		const all = addedIn(node);
		if (all <= left) {
			left -= all;
			return [node];
		}
		if (node.type.spec.tableRole !== 'table') {
			return [made(node, within(node))];
		}
		const asked = addedBy(node, true);
		if (asked <= left) {
			left -= asked;
			return [made(node, within(node))];
		}
		const rows = childrenOf(node);
		const plain = addedBy(node, false);
		if (plain <= left) {
			left -= plain;
			const cell = (each: N): N => made(each, within(each), { ...each.attrs, colspan: 1, rowspan: 1, colwidth: null });
			return [made(node, rows.map((row) => made(row, childrenOf(row).map(cell))))];
		}
		return rows.flatMap((row) => childrenOf(row).flatMap(within));
	}
	return bounded(doc)[0];
}
