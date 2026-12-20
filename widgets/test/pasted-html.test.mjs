/*
 * The HTML the rich text editor parses on a paste (#554): without the `style` and the `on…` attributes a Content
 * Security Policy reports, and else as it was pasted. With Node alone: node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { alignmentOf, counted, lossesOf, lostOf, marksOf, MOST_LOST_NAMES, withoutInlineAttributes } from '../src/shared/pasted-html.ts';

test('the event handlers of the tags are taken out, each for a separator, and the styles have no effect', () => {
	assert.equal(
		withoutInlineAttributes('<p style="color:red">a</p><img src=x onerror="alert(1)">'),
		'<p data-antilia-style="color:red">a</p><img src=x / >'
	);
	assert.equal(
		withoutInlineAttributes(`<a href="/a" STYLE = 'b' OnClick=c title="d">e</a>`),
		`<a href="/a" data-antilia-style = 'b' /  title="d">e</a>`
	);
	assert.equal(withoutInlineAttributes('<td style>a</td>'), '<td data-antilia-style>a</td>');
	assert.equal(withoutInlineAttributes('</p style=a>'), '</p data-antilia-style=a>');
});

test('a value is read to its end, whatever it holds', () => {
	assert.equal(
		withoutInlineAttributes(`<a title="b > style=c" data-d='<e onclick=f>' style="g">h</a>`),
		`<a title="b > style=c" data-d='<e onclick=f>' data-antilia-style="g">h</a>`
	);
	assert.equal(withoutInlineAttributes('<a title=b/style=c>d</a>'), '<a title=b/style=c>d</a>');
	assert.equal(withoutInlineAttributes('<a title= style=c>d</a>'), '<a title= style=c>d</a>');
});

test('the tag keeps its shape', () => {
	assert.equal(withoutInlineAttributes('<svg><rect style="fill:red"/></svg>'), '<svg><rect data-antilia-style="fill:red"/></svg>');
	assert.equal(withoutInlineAttributes('<p/style=a>b</p>'), '<p/data-antilia-style=a>b</p>');
	assert.equal(withoutInlineAttributes('<br style=a/>'), '<br data-antilia-style=a/>');
	// without the separator, `b` would take `=c` for its value
	assert.equal(withoutInlineAttributes('<p b\nstyle="a"=c>d</p>'), '<p b\ndata-antilia-style="a"=c>d</p>');
	assert.equal(withoutInlineAttributes('<p a="b"style="c"d=e>'), '<p a="b"data-antilia-style="c"d=e>');
});

test('what the parser reads as text or as a comment stays as it was', () => {
	for (const html of [
		'a style="b" 1 < 2 <3 </ p style=c',
		'<!-- <p style="a"> --><!--!><p style="b"> --><!-- a --!><b>',
		'<!doctype html><?xml version="1.0"?><!a style=b>',
		'<textarea><p style="a"></textarea ><b>',
		'<STYLE>p { color: red } <p style="a"></style>',
		'<title><p onclick=a></TITLE/><script>"<p style=a>"</script>',
		'<plaintext><p style="a"></plaintext><p style="b">',
		'<p class="a" data-b=c>d</p>'
	]) {
		assert.equal(withoutInlineAttributes(html), html);
	}
	assert.equal(withoutInlineAttributes('<!--> <p style=a>'), '<!--> <p data-antilia-style=a>');
	assert.equal(withoutInlineAttributes('<!---> <p style=a>'), '<!---> <p data-antilia-style=a>');
	assert.equal(
		withoutInlineAttributes('<textarea>a</textareas><p style=b></textarea>'),
		'<textarea>a</textareas><p style=b></textarea>'
	);
});

test('what the office suites put on the clipboard changes in its inline styles only', () => {
	assert.equal(
		withoutInlineAttributes(
			'<html><head><meta charset="utf-8"><style>p.MsoNormal { margin: 0 }</style></head><body lang=EN-US ' +
				'style="tab-interval:36.0pt"><!--StartFragment--><p class=MsoNormal><span style=\'font-size:11pt\'>Hi' +
				'</span></p><!--EndFragment--></body></html>'
		),
		'<html><head><meta charset="utf-8"><style>p.MsoNormal { margin: 0 }</style></head><body lang=EN-US ' +
			'data-antilia-style="tab-interval:36.0pt"><!--StartFragment--><p class=MsoNormal><span data-antilia-style=\'font-size:11pt\'>Hi</span></p><!--EndFragment--></body></html>'
	);
});

test('the event handlers pasted are counted, the wrappers of a clipboard apart (#557)', () => {
	const handlers = new Map();
	withoutInlineAttributes('<body onload=a><p class=a STYLE="b" onclick=c>d</p onclick=e><P ONCLICK=f>g</P></body>', handlers);
	assert.deepEqual([...handlers], [['onclick', 2]]);
});

/** What a paste of `elements`, each with its count, holds. */
function held(elements, more = {}) {
	return { ...counted(), elements: new Map(Object.entries(elements)), ...more };
}

test('a paste lost the blocks not written again, the marks and links written nowhere and its handlers (#1215)', () => {
	const handlers = new Map([['onclick', 1]]);
	assert.deepEqual(
		lostOf(held({ h2: 2, strong: 3, u: 2, iframe: 1 }, { handlers, safeLinks: 2, unsafeLinks: 1 }), new Map([['h2', 1], ['strong', 1], ['a', 1]])),
		{ elements: { h2: 1, u: 2, iframe: 1, a: 1 }, attributes: { onclick: 1 } }
	);
	assert.deepEqual(lostOf(held({}, { safeLinks: 2 }), new Map()), { elements: { a: 2 }, attributes: {} });
	// the wrappers of a word processor are no loss
	assert.equal(lostOf(held({ span: 4, div: 1, font: 1, 'o:p': 1, a: 1 }), new Map()), null);
});

test('a loss tells at most its number of names of each kind, those of no name left out (#557)', () => {
	const handlers = new Map([['on"', 1]]);
	for (let index = 0; index < MOST_LOST_NAMES + 5; index++) {
		handlers.set(`onx${index}`, 1);
	}
	const lost = lostOf(held({}, { handlers }), new Map());
	assert.equal(Object.keys(lost.attributes).length, MOST_LOST_NAMES);
	assert.equal(lost.attributes['on"'], undefined);
});

test('the user is told the kinds of what a paste lost (#1042)', () => {
	assert.deepEqual(lossesOf({ elements: { table: 1, input: 1, iframe: 1 }, attributes: { onclick: 1 } }), [
		'scripts',
		'embedded',
		'forms',
		'tables'
	]);
	assert.deepEqual(lossesOf({ elements: { strong: 1, a: 1, img: 1 }, attributes: {} }), ['images', 'links', 'formatting']);
	assert.deepEqual(lossesOf(null), []);
});

test('the style of a text gives its marks, that of a block none (#1215)', () => {
	const marks = (name, style) => marksOf(name, style).marks;
	assert.deepEqual(marks('span', 'font-weight:700;font-style:italic;text-decoration:underline'), ['strong', 'em', 'u']);
	assert.deepEqual(marks('span', 'FONT-WEIGHT: Bold !important; text-decoration-line: underline line-through'), ['strong', 'u', 's']);
	assert.deepEqual(marks('span', 'vertical-align:super'), ['sup']);
	assert.deepEqual(marks('span', 'vertical-align:sub'), ['sub']);
	assert.deepEqual(marks('span', 'font-weight:400;font-style:normal;text-decoration:none;vertical-align:baseline'), []);
	assert.deepEqual(marks('h2', 'font-weight:700'), []);
});

test('a bold element its style makes plain is no bold (#1215)', () => {
	assert.equal(marksOf('b', 'font-weight:normal').plain, true);
	assert.equal(marksOf('strong', 'font-weight:400').plain, true);
	assert.equal(marksOf('b', 'font-weight:700').plain, false);
	assert.equal(marksOf('b', 'color:red').plain, false);
	assert.equal(marksOf('span', 'font-weight:normal').plain, false);
});

test('a block aligns by its style, else by its attribute (#1215)', () => {
	assert.equal(alignmentOf('text-align: center', 'right'), 'center');
	assert.equal(alignmentOf('color:red', 'RIGHT'), 'right');
	assert.equal(alignmentOf('text-align:end', ''), 'right');
	assert.equal(alignmentOf('text-align:left', 'center'), null);
	assert.equal(alignmentOf('text-align:url(x)', ''), null);
});
