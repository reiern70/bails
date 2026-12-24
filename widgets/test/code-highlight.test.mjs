/*
 * The colors of a block of code (#558): the editor's lexers cut each text of the fixture into its pieces, as the
 * server's do (antilia-widgets' tests/rich_text_highlight.rs). With Node alone: node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

import { highlight, HIGHLIGHTED } from '../src/shared/code-highlight.ts';

const fixture = JSON.parse(readFileSync(join(import.meta.dirname, 'contracts', 'code-highlight.json'), 'utf8'));

test('each text of the fixture is cut into its pieces', () => {
	for (const { name, language, code, pieces } of fixture.cases) {
		assert.deepEqual(highlight(language, code), pieces, name);
	}
});

test('the pieces hold the whole text, none empty, none next to one of its class', () => {
	for (const { name, language, code } of fixture.cases) {
		const pieces = highlight(language, code);
		assert.equal(pieces.map((piece) => piece[1]).join(''), code, name);
		pieces.forEach(([kind, text], index) => {
			assert.notEqual(text, '', name);
			assert.notEqual(kind, pieces[index - 1]?.[0], name);
			assert.match(kind, /^(?:tok-[a-zA-Z0-9]+)?$/, name);
		});
	}
});

test('links not closed are searched for once', () => {
	const from = performance.now();
	for (const piece of ['[', '[](', '[a']) {
		const text = piece.repeat(1_000_000);
		assert.deepEqual(highlight('markdown', text), [['', text]]);
	}
	assert.deepEqual(highlight('markdown', '[[a](b) [c](d [e'), [['tok-string2', '[[a](b)'], ['', ' [c](d [e']]);
	assert.ok(performance.now() - from < 60_000);
});

test('the fixture has a text in each language highlighted', () => {
	for (const language of HIGHLIGHTED) {
		assert.ok(fixture.cases.some((each) => each.language === language), language);
	}
});
