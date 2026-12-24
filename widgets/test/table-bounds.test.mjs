/*
 * The tables of a rich text held to a size the browser can edit (#1668), on nodes as ProseMirror's are read. With Node
 * alone: node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { addedCells, boundTables, MOST_ADDED_CELLS } from '../src/shared/table-bounds.ts';

function node(tableRole, attrs, children, isTextblock = false) {
	return {
		type: { spec: { tableRole }, create: (given, content) => node(tableRole, given, content, isTextblock) },
		attrs,
		marks: [],
		isTextblock,
		isLeaf: false,
		children,
		forEach: (visit) => children.forEach((child) => visit(child))
	};
}

const text = (said) => ({ ...node(undefined, { said }, [], true) });
const cell = (colspan = 1, rowspan = 1, content = [text('x')]) => node('cell', { colspan, rowspan, colwidth: null }, content);
const table = (...rows) => node('table', {}, rows.map((cells) => node('row', {}, cells)));
const doc = (...children) => node(undefined, {}, children);
const times = (count, make) => Array.from({ length: count }, make);

/** The document in short: a table as its rows of spans, a text as what it says. */
const shape = (each) =>
	each.isTextblock
		? each.attrs.said
		: each.type.spec.tableRole === 'cell'
			? `${each.attrs.colspan}x${each.attrs.rowspan}`
			: each.children.map(shape);

test('a grid counts the cells its rows lack and its merged cells cover', () => {
	assert.equal(addedCells([]), 0);
	assert.equal(addedCells([[[1, 1], [1, 1]], [[1, 1], [1, 1]]]), 0);
	assert.equal(addedCells([[[2, 1]], [[1, 1], [1, 1]]]), 1);
	assert.equal(addedCells([[[1, 2], [1, 1]], [[1, 1]]]), 1);
	assert.equal(addedCells([[[1, 1], [1, 1], [1, 1]], [[1, 1]]]), 2);
	assert.equal(addedCells([[[1, 999_999], [1, 1]], [[1, 1]]]), 1, 'a cell spans no row the table has not');
	assert.equal(addedCells([[[999_999, 1]], [[1, 1]]]), 2 * 999_999 - 2);
});

test('tables of any size a user writes stay as they are', () => {
	const kept = doc(
		text('before'),
		table(...times(2000, () => times(20, () => cell()))),
		table([cell(100)], ...times(400, () => times(100, () => cell()))),
		table([cell(1, 1000), cell()], ...times(999, () => [cell()]))
	);
	assert.equal(boundTables(kept), kept);
});

test('a table of spans too large loses them, and the others stay', () => {
	const small = table([cell(2)], [cell(), cell()]);
	for (const huge of [
		table([cell(999_999)], [cell()]),
		table([cell(1000), cell(1000)], ...times(50, () => [cell()])),
		table(...times(40, () => times(40, () => cell(40, 40)))),
		table([cell('1e9'), cell(1, 5)])
	]) {
		const bounded = boundTables(doc(small, huge, text('after')));
		assert.equal(bounded.children[0], small);
		assert.ok(bounded.children[1].children.every((row) => row.children.every((each) => shape(each) === '1x1')));
		assert.equal(bounded.children[1].children.length, huge.children.length);
		assert.equal(shape(bounded.children[2]), 'after');
		assert.equal(boundTables(bounded), bounded);
	}
});

test('a table without spans whose rows lack too many cells gives way to its content', () => {
	const said = (each) => cell(1, 1, [text(each)]);
	const ragged = table(times(1000, () => said('a')), ...times(1000, () => [said('b')]));
	const bounded = boundTables(doc(text('before'), ragged, text('after')));
	assert.deepEqual(shape(bounded), ['before', ...times(1000, () => 'a'), ...times(1000, () => 'b'), 'after']);
});

test('many tables, and those inside others, are counted together', () => {
	const wide = () => table([cell(1000)], [cell()]);
	const asks = (each) => (each.isTextblock ? 0 : (each.type.spec.tableRole === 'table'
		? addedCells(each.children.map((row) => row.children.map(({ attrs }) => [attrs.colspan, attrs.rowspan]))) : 0)
		+ each.children.reduce((sum, child) => sum + asks(child), 0));
	const beside = boundTables(doc(...times(100, wide)));
	assert.ok(asks(beside) <= MOST_ADDED_CELLS);
	assert.equal(shape(beside.children[0])[0][0], '1000x1', 'the first stay as they are');
	const nested = boundTables(doc(table([cell(1, 1, times(100, wide))])));
	assert.ok(asks(nested) <= MOST_ADDED_CELLS);
	assert.equal(nested.children[0].children[0].children[0].children.length, 100);
});
