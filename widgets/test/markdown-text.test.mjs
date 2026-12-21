/*
 * What the preview of Markdown reads beside its grammar (#1237): escapes, comments, loose lists and addresses. With
 * Node alone: node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { entity, imageAddress, isLoose, linkAddress, unescaped, withoutComments, withoutEntities } from '../src/shared/markdown-text.ts';
import { markdownLanguage } from '../vendor/codemirror/codemirror.js';

/** Whether each list of `text` is loose, in the order they start. */
function loose(text) {
	const found = [];
	markdownLanguage.parser.parse(text).iterate({
		enter: ({ name, node }) => {
			if (name === 'BulletList' || name === 'OrderedList') {
				found.push(isLoose(node, text));
			}
		}
	});
	return found;
}

test('escapes and entities are what they stand for, each read once', () => {
	const read = {
		'a\\_b\\(c\\)?x=1&amp;y=2': 'a_b(c)?x=1&y=2',
		'\\&amp;': '&amp;',
		'\\\\*': '\\*',
		'c:\\dir': 'c:\\dir',
		'&#38;&#x26;&copy;': '&&©',
		'&unknown; &constructor; &': '&unknown; &constructor; &',
		'&#0;&#xd800;&#x110000;&#99999999999;': '\ufffd\ufffd\ufffd\ufffd'
	};
	for (const [written, meant] of Object.entries(read)) {
		assert.equal(unescaped(written), meant, written);
	}
	assert.equal(withoutEntities('a\\_b&amp;c'), 'a\\_b&c');
	assert.equal(entity('&nbsp;'), '\u00a0');
});

test('comments are left out, one not closed to the end', () => {
	assert.equal(withoutComments('<!-- a\nb --> c <!-- d -->'), ' c ');
	assert.equal(withoutComments('a <!-- b\nc'), 'a ');
});

test('a list is loose with an empty line between its items or between the blocks of one', () => {
	const lists = [
		['- a\n- b', [false]],
		['- a\n\n- b', [true]],
		['- a\n\n  b\n- c', [true]],
		['- a\n- b\n\nafter', [false]],
		['1. a\n   ```\n   x\n\n   y\n   ```\n2. b', [false]],
		['- a\n  - b\n\n    c\n- d', [false, true]],
		['- a\n  - b\n\n- c', [true, false]],
		['* a\n  > b\n  >\n* c', [false]],
		['> - a\n> - b', [false]],
		['> - a\n>\n> - b', [true]],
		['> - a\n>   - x\n>\n> - b', [true, false]],
		['- [x] a\n- [ ] b', [false]],
		['- [x] a\n\n- [ ] b', [true]],
		['- a\r\n\r\n- b', [true]]
	];
	for (const [text, expected] of lists) {
		assert.deepEqual(loose(text), expected, JSON.stringify(text));
	}
});

test('a link goes to the application, the web or mail, however its address is written', () => {
	for (const address of ['./', '#there', 'my file.pdf', 'https://example.org/?a=1&b=2', 'mailto:a@example.org']) {
		assert.equal(linkAddress(` ${address}\n`), address);
	}
	const refused = ['', ' ', '//example.org', 'javascript:x()', 'java&#10;script:x()', '&#106;avascript:x()', 'javascript\\:x()', '&#1; javascript:x()', 'data:text/html,x', 'vbscript:x'];
	for (const written of refused) {
		assert.equal(linkAddress(unescaped(written)), null, written);
	}
});

test('a picture is of data or of the site, or of any web site when allowed', () => {
	const base = 'https://app.example/notes/1';
	const site = 'https://app.example';
	const shown = (written, from = site) => imageAddress(written, base, from);
	assert.equal(shown('a b.png'), 'https://app.example/notes/a%20b.png');
	assert.equal(shown('data:image/png;base64,AA=='), 'data:image/png;base64,AA==');
	for (const elsewhere of ['https://img.example/a.png', '//img.example/a.png', 'http://app.example/a.png']) {
		assert.equal(shown(elsewhere), null, elsewhere);
		assert.equal(shown(elsewhere, null), new URL(elsewhere, base).href, elsewhere);
	}
	for (const never of ['', 'javascript:x()', 'data:image/svg+xml,<svg/>', 'data:text/html,x', 'blob:https://app.example/1', 'file:///a.png', 'https://']) {
		assert.equal(shown(never), null, never);
		assert.equal(shown(never, null), null, never);
	}
});
