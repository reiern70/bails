/*
 * The HTML the rich text editor parses on a paste (#554): without the `style` and the `on…` attributes a Content
 * Security Policy reports, and else as it was pasted. With Node alone: node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { withoutInlineAttributes } from '../src/shared/pasted-html.ts';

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
