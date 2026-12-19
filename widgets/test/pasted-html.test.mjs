/*
 * The HTML the rich text editor parses on a paste (#554): without the `style` and the `on…` attributes a Content
 * Security Policy reports, and else as it was pasted. With Node alone: node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { counted, lossesOf, lostOf, MOST_LOST_NAMES, withoutInlineAttributes } from '../src/shared/pasted-html.ts';

test('the styles and the event handlers of the tags are taken out, each for a separator', () => {
	assert.equal(
		withoutInlineAttributes('<p style="color:red">a</p><img src=x onerror="alert(1)">'),
		'<p / >a</p><img src=x / >'
	);
	assert.equal(
		withoutInlineAttributes(`<a href="/a" STYLE = 'b' OnClick=c title="d">e</a>`),
		`<a href="/a" /  /  title="d">e</a>`
	);
	assert.equal(withoutInlineAttributes('<td style>a</td>'), '<td / >a</td>');
	assert.equal(withoutInlineAttributes('</p style=a>'), '</p / >');
});

test('a value is read to its end, whatever it holds', () => {
	assert.equal(
		withoutInlineAttributes(`<a title="b > style=c" data-d='<e onclick=f>' style="g">h</a>`),
		`<a title="b > style=c" data-d='<e onclick=f>' / >h</a>`
	);
	assert.equal(withoutInlineAttributes('<a title=b/style=c>d</a>'), '<a title=b/style=c>d</a>');
	assert.equal(withoutInlineAttributes('<a title= style=c>d</a>'), '<a title= style=c>d</a>');
});

test('the tag keeps its shape', () => {
	assert.equal(withoutInlineAttributes('<svg><rect style="fill:red"/></svg>'), '<svg><rect / /></svg>');
	assert.equal(withoutInlineAttributes('<p/style=a>b</p>'), '<p// >b</p>');
	assert.equal(withoutInlineAttributes('<br style=a/>'), '<br / >');
	// without the separator, `b` would take `=c` for its value
	assert.equal(withoutInlineAttributes('<p b\nstyle="a"=c>d</p>'), '<p b\n/ =c>d</p>');
	assert.equal(withoutInlineAttributes('<p a="b"style="c"d=e>'), '<p a="b"/ d=e>');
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
	assert.equal(withoutInlineAttributes('<!--> <p style=a>'), '<!--> <p / >');
	assert.equal(withoutInlineAttributes('<!---> <p style=a>'), '<!---> <p / >');
	assert.equal(
		withoutInlineAttributes('<textarea>a</textareas><p style=b></textarea>'),
		'<textarea>a</textareas><p style=b></textarea>'
	);
});

test('what the office suites put on the clipboard loses its inline styles only', () => {
	assert.equal(
		withoutInlineAttributes(
			'<html><head><meta charset="utf-8"><style>p.MsoNormal { margin: 0 }</style></head><body lang=EN-US ' +
				'style="tab-interval:36.0pt"><!--StartFragment--><p class=MsoNormal><span style=\'font-size:11pt\'>Hi' +
				'</span></p><!--EndFragment--></body></html>'
		),
		'<html><head><meta charset="utf-8"><style>p.MsoNormal { margin: 0 }</style></head><body lang=EN-US ' +
			'/ ><!--StartFragment--><p class=MsoNormal><span / >Hi</span></p><!--EndFragment--></body></html>'
	);
});

test('the elements and the attributes pasted are counted, the wrappers of a clipboard apart (#557)', () => {
	const seen = counted();
	withoutInlineAttributes(
		'<html><head><meta charset="utf-8"></head><body class="x"><p class=a STYLE="b">c<font color=red>d</font></p></p ignored=1><P onclick=e>f</P></body></html>',
		seen
	);
	assert.deepEqual([...seen.elements], [['p', 2], ['font', 1]]);
	assert.deepEqual([...seen.attributes], [['class', 1], ['style', 1], ['color', 1], ['onclick', 1]]);
});

test('a paste lost the elements no rule reads and the attributes not written again (#557)', () => {
	const pasted = counted();
	withoutInlineAttributes('<p class=a style=b>c<font color=red>d</font><a href="/e" class="f">g</a></p><o:p></o:p>', pasted);
	const written = counted();
	written.elements.set('p', 1).set('a', 1);
	written.attributes.set('href', 1).set('class', 1);
	assert.deepEqual(lostOf(pasted, (name) => name === 'p' || name === 'a', written), {
		elements: { font: 1, 'o:p': 1 },
		attributes: { class: 1, style: 1, color: 1 }
	});
	const kept = counted();
	withoutInlineAttributes('<p>a</p>', kept);
	assert.equal(lostOf(kept, () => true, counted()), null);
});

test('a loss tells at most its number of names of each kind, those of no name left out (#557)', () => {
	const pasted = counted();
	for (let index = 0; index < MOST_LOST_NAMES + 5; index++) {
		pasted.elements.set(`x${index}`, 1);
	}
	pasted.elements.set('9', 1);
	const lost = lostOf(pasted, () => false, counted());
	assert.equal(Object.keys(lost.elements).length, MOST_LOST_NAMES);
	assert.equal(lost.elements['9'], undefined);
});

test('the user is told the kinds of what a paste lost, not the wrappers of a word processor (#1042)', () => {
	const losses = (html, read, kept = '') => {
		const pasted = counted();
		const written = counted();
		withoutInlineAttributes(html, pasted);
		withoutInlineAttributes(kept, written);
		return lossesOf(lostOf(pasted, (name) => read.includes(name), written), pasted, written);
	};
	assert.deepEqual(losses('<h2 onclick="a()">b</h2><iframe></iframe><input><table></table>', ['h2']), [
		'scripts',
		'embedded',
		'forms',
		'tables'
	]);
	assert.deepEqual(losses('<b>a</b><script>b</script>', []), ['scripts', 'formatting']);
	assert.deepEqual(losses('<p class=a style="color:red"><span>b</span><o:p></o:p></p>', ['p']), []);
	assert.deepEqual(losses('<img src="data:a"><a href="javascript:b">c</a>', ['img', 'a']), ['images', 'links']);
	assert.deepEqual(losses('<img src="/a"><a href="/b">c</a>', ['img', 'a'], '<img src="/a"><a href="/b">c</a>'), []);
});
