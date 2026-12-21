/*
 * Where the Markdown preview scrolls to keep in step with its editor (#1238). With Node alone:
 * node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { lastBlockAt, matchingHeight, stepTop } from '../src/shared/preview-step.ts';

/** Lines of 10 characters and 20 pixels after a padding of 4; blocks at lines 0, 10 and 20 of 40. */
const blocks = [
	{ from: 0, element: { top: 10 } },
	{ from: 100, element: { top: 110 } },
	{ from: 200, element: { top: 710 } }
];
const contents = {
	lineEndAt: (height) => Math.max(0, Math.min(39, Math.floor((height - 4) / 20))) * 10 + 9,
	lineTop: (position) => 4 + Math.floor(position / 10) * 20,
	blockTop: (element) => element.top,
	editorHeight: 808,
	previewHeight: 1000
};

test('the block of a place is the last starting at it or before it', () => {
	assert.deepEqual([-1, 0, 99, 100, 199, 200, 999].map((at) => lastBlockAt(blocks, at)), [-1, 0, 0, 1, 1, 2, 2]);
	assert.equal(lastBlockAt([], 5), -1);
});

test('a height is as far between the blocks around it in the preview as in the editor', () => {
	const heights = [0, 2, 4, 104, 204, 304, 404, 606, 808];
	assert.deepEqual(heights.map((at) => matchingHeight(blocks, contents, at)), [0, 5, 10, 60, 110, 410, 710, 855, 1000]);
	assert.equal(matchingHeight([], contents, 404), 500);
});

test('with the cursor a page out of sight, the start shows with the start and the end with the end', () => {
	for (const cursor of [404, 784]) {
		assert.equal(stepTop(blocks, contents, { scrollTop: 0, height: 200, cursor }, 50), 0, `start, ${cursor}`);
	}
	for (const cursor of [4, 204, 404]) {
		assert.equal(stepTop(blocks, contents, { scrollTop: 608, height: 200, cursor }, 50), 950, `end, ${cursor}`);
	}
});

test('the part at the cursor shows as high in the preview as the cursor in the editor', () => {
	const shown = { scrollTop: 204, height: 200, cursor: 304 };
	assert.equal(stepTop(blocks, contents, shown, 300), 410 - 150);
});

test('the preview never jumps as the editor scrolls past its cursor', () => {
	let last = 0;
	for (let scrollTop = 0; scrollTop <= 608; scrollTop++) {
		const top = stepTop(blocks, contents, { scrollTop, height: 200, cursor: 304 }, 300);
		assert.ok(Math.abs(top - last) < 12, `from ${last} to ${top} at ${scrollTop}`);
		last = top;
	}
	assert.equal(last, 700);
});
