/*
 * The markup of a tree node's own icon (#1193), read without the browser's HTML parser, which a page that requires
 * Trusted Types refuses a string (#1470): the elements and the attributes that draw it alone. With Node alone:
 * node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { readIcon } from '../src/shared/tree-nodes.ts';

const html = (name, attributes = [], children = []) => ({ name, svg: false, attributes, children });
const svg = (name, attributes = [], children = []) => ({ name, svg: true, attributes, children });

test("a font's icon and an SVG's are read as the browser reads them", () => {
	assert.deepEqual(readIcon('<i class="fa-solid fa-book" aria-hidden="true"></i>'), [
		html('i', [['class', 'fa-solid fa-book'], ['aria-hidden', 'true']])
	]);
	assert.deepEqual(
		readIcon('<svg viewBox="0 0 24 24" width="1em" height="1em"><a href="/away"><path d="M0 0h9"/></a>' +
			'<path class="petal" fill="currentColor" d="M3 3h9v9z"/></svg>'),
		[svg('svg', [['viewBox', '0 0 24 24'], ['width', '1em'], ['height', '1em']], [
			svg('path', [['class', 'petal'], ['fill', 'currentColor'], ['d', 'M3 3h9v9z']])
		])]
	);
});

test("the names are read in any case, and SVG's with their capitals", () => {
	assert.deepEqual(
		readIcon(`<SVG VIEWBOX='0 0 1 1'><LinearGradient GradientUnits=userSpaceOnUse /><clippath/><Rect Width=1></rect></SVG>`),
		[svg('svg', [['viewBox', '0 0 1 1']], [
			svg('linearGradient', [['gradientUnits', 'userSpaceOnUse']]),
			svg('clipPath'),
			svg('rect', [['width', '1']])
		])]
	);
	assert.deepEqual(readIcon('<i viewBox="0 0 1 1" class="a" CLASS="b"></i>'), [html('i', [['class', 'a']])]);
});

test('no attribute that runs script, names an address or is a style is kept', () => {
	assert.deepEqual(readIcon('<i onclick="x" style="color:red" class="a" href="/b" data-c="d"></i>'), [
		html('i', [['class', 'a']])
	]);
	assert.deepEqual(
		readIcon('<svg><path fill="url(https://away/#a)" stroke="url(#own)" mask="url(\\61 way)" d="M0"/></svg>'),
		[svg('svg', [], [svg('path', [['stroke', 'url(#own)'], ['d', 'M0']])])]
	);
});

test('an element not drawn goes with all in it, and one of HTML has no place in an SVG, nor one of SVG out of it', () => {
	assert.deepEqual(
		readIcon('<span><script>alert(1)</script><img src=x onerror=y><b><i class="c"></i></b>text</span>'),
		[html('span', [], ['text'])]
	);
	assert.deepEqual(readIcon('<path d="M0"></path><svg><span>a</span><text>b</text><foreignObject><i></i></foreignObject></svg>'), [
		svg('svg', [], [svg('text', [], ['b'])])
	]);
});

test('an element of HTML ends with its end tag, or that of one it is in, and one of SVG also with />', () => {
	assert.deepEqual(readIcon('<i class="a"/><i class="b"></i>'), [html('i', [['class', 'a']], [html('i', [['class', 'b']])])]);
	assert.deepEqual(readIcon('<span><svg><g><path/></span><i class="z"></i></g>'), [
		html('span', [], [svg('svg', [], [svg('g', [], [svg('path')])])]),
		html('i', [['class', 'z']])
	]);
	assert.deepEqual(readIcon('<svg><path d=M0/><rect/></svg>'), [svg('svg', [], [svg('path', [['d', 'M0/']], [svg('rect')])])]);
	assert.deepEqual(readIcon('<body class="x"><i></i></body></i><i></i>'), [html('i'), html('i')]);
});

test('the references to characters are read, in texts and in values', () => {
	assert.deepEqual(readIcon('<span aria-label="&quot;a&apos;">&lt;&#x2605;&#9733;&amp;&bogus;&#0;&#xD800;a < b</span>'), [
		html('span', [['aria-label', `"a'`]], ['<★★&&bogus;\ufffd\ufffda < b'])
	]);
});

test('comments and declarations are no elements, and a tag the markup ends in is none either', () => {
	assert.deepEqual(readIcon('<!-- <i class="x"></i> --><!doctype html><!--><?y?></ ><i class="y"></i>'), [html('i', [['class', 'y']])]);
	assert.deepEqual(readIcon('<i class="a"></i><i class="b'), [html('i', [['class', 'a']])]);
	assert.deepEqual(readIcon('<svg><path d="M0'), [svg('svg')]);
	assert.deepEqual(readIcon('<i class=a'), []);
	assert.deepEqual(readIcon('<!-- <i>'), []);
});

test('elements deeper than sixteen are not drawn', () => {
	let depth = 0;
	let [node] = readIcon(`<svg>${'<g>'.repeat(30)}</svg>`);
	while (node) {
		depth += 1;
		[node] = node.children;
	}
	assert.equal(depth, 16);
});
