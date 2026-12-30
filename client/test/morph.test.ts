import { afterEach, beforeEach, describe, expect, test } from 'vitest';

import { morph, parse, remember, replaces, type MorphContext } from '../src/morph.ts';

/** A morph context that records what it is told, and keeps the controls in `kept`. */
function context(kept: Element[] = []) {
	const log: string[] = [];
	const cx: MorphContext = {
		removing: (element) => log.push(`removing ${named(element)} ${element.isConnected ? 'in' : 'out'}`),
		added: (element) => log.push(`added ${named(element)}`),
		keeps: (control) => kept.includes(control),
		renamed: (control) => log.push(`renamed ${control.getAttribute('name') ?? ''}`)
	};
	return { cx, log };
}

function named(element: Element): string {
	return element.id ? `#${element.id}` : element.localName;
}

/** Puts `html` into the page and morphs its first element into `next`. */
function update(html: string, next: string, cx: MorphContext): Element {
	document.body.innerHTML = html;
	const target = document.body.firstElementChild!;
	morph(target, parse(next, target.id, document)!, cx);
	return document.body.firstElementChild!;
}

afterEach(() => {
	document.body.innerHTML = '';
});

describe('parse', () => {
	test('takes the element with the id, or else the first', () => {
		expect(parse('<p>a</p><span id="x">b</span>', 'x', document)?.outerHTML).toBe('<span id="x">b</span>');
		expect(parse(' <p>a</p><b>c</b>', 'x', document)?.outerHTML).toBe('<p>a</p>');
		expect(parse('text only', 'x', document)).toBeNull();
	});

	test('reads table rows as rows', () => {
		expect(parse('<tr id="r"><td>1</td></tr>', 'r', document)?.outerHTML).toBe('<tr id="r"><td>1</td></tr>');
	});

	test('reads a body as a body, with its attributes', () => {
		expect(parse(' <body id="b" class="dark"><p>a</p></body>', 'b', document)?.outerHTML).toBe(
			'<body id="b" class="dark"><p>a</p></body>'
		);
		expect(parse('<body>', 'b', document)?.outerHTML).toBe('<body></body>');
		expect(parse('<bodyguard id="b"></bodyguard>', 'b', document)?.localName).toBe('bodyguard');
	});

	const SVG = 'http://www.w3.org/2000/svg';
	const MATH = 'http://www.w3.org/1998/Math/MathML';
	const HTML = 'http://www.w3.org/1999/xhtml';

	test('reads an element inside an <svg> or a <math> as one of theirs (#1812)', () => {
		document.body.innerHTML =
			'<svg><g id="g"><circle id="c"/><path/></g><foreignObject id="f"><p id="p"></p></foreignObject></svg><math><mrow id="m"><mi id="i">x</mi></mrow></math>';
		const inside = (html: string, id: string) => parse(html, id, document, document.getElementById(id)!.parentElement)!;
		const spaces = (element: Element) => [element, ...element.querySelectorAll('*')].map((each) => `${each.localName} ${each.namespaceURI}`);

		expect(spaces(inside('<circle id="c" r="2"/>', 'c'))).toEqual([`circle ${SVG}`]);
		const group = inside('<g id="g"><circle/><path/></g>', 'g');
		expect(spaces(group)).toEqual([`g ${SVG}`, `circle ${SVG}`, `path ${SVG}`]);
		expect(group.children.length).toBe(2);
		expect(spaces(inside('<foreignobject id="f"><p>a</p></foreignobject>', 'f'))).toEqual([`foreignObject ${SVG}`, `p ${HTML}`]);
		expect(spaces(inside('<p id="p"><b>a</b></p>', 'p'))).toEqual([`p ${HTML}`, `b ${HTML}`]);
		expect(spaces(inside('<mrow id="m"><mi>y</mi></mrow>', 'm'))).toEqual([`mrow ${MATH}`, `mi ${MATH}`]);
		expect(spaces(inside('<template id="c"></template>', 'c'))).toEqual([`template ${SVG}`]);
	});

	test('runs no script', () => {
		const script = parse('<div id="d"><script>window.ran = true</script></div>', 'd', document)!;
		document.body.append(script);
		expect((window as unknown as { ran?: boolean }).ran).toBeUndefined();
	});
});

describe('morph', () => {
	test("leaves the nonces of the page's elements as they are", () => {
		const { cx } = context();

		const kept = update('<div id="d" nonce="" class="a"></div>', '<div id="d" class="b"></div>', cx);
		expect(kept.outerHTML).toBe('<div id="d" nonce="" class="b"></div>');

		const unchanged = update('<div id="d"></div>', '<div id="d" nonce="abc"></div>', cx);
		expect(unchanged.hasAttribute('nonce')).toBe(false);
	});

	test('keeps the tabindex that holds the focus a script put on an element', () => {
		const { cx } = context();
		document.body.innerHTML = '<div id="d" tabindex="-1"></div>';
		const target = document.getElementById('d')!;
		target.focus();

		morph(target, parse('<div id="d" class="b"></div>', 'd', document)!, cx);
		expect(target.getAttribute('tabindex')).toBe('-1');
		expect(document.activeElement).toBe(target);

		target.blur();
		morph(target, parse('<div id="d"></div>', 'd', document)!, cx);
		expect(target.hasAttribute('tabindex')).toBe(false);
	});

	test("keeps the page's body, and changes its attributes and children", () => {
		const { cx } = context();
		const body = document.body;
		body.id = 'b';
		body.innerHTML = '<p>old</p>';

		morph(body, parse('<body id="b" class="dark"><p>new</p></body>', 'b', document)!, cx);

		expect(document.body).toBe(body);
		expect(body.className).toBe('dark');
		expect(body.innerHTML).toBe('<p>new</p>');
		body.removeAttribute('id');
		body.removeAttribute('class');
	});

	test('changes the attributes and the text, and keeps the element', () => {
		const { cx, log } = context();
		document.body.innerHTML = '<p id="p" class="a" title="t">old <b>bold</b></p>';
		const paragraph = document.getElementById('p')!;
		const bold = paragraph.querySelector('b');

		morph(paragraph, parse('<p id="p" class="b" lang="es">new <b>bolder</b></p>', 'p', document)!, cx);

		expect(document.getElementById('p')).toBe(paragraph);
		expect(paragraph.outerHTML).toBe('<p id="p" class="b" lang="es">new <b>bolder</b></p>');
		expect(paragraph.querySelector('b')).toBe(bold);
		expect(log).toEqual([]);
	});

	test('changes the attributes whose names hold a colon, as the paths of rows without ids in development', () => {
		const { cx } = context();
		const list = update(
			'<ul id="list"><li bails:id="items" bails:path="list:items:1">Ana</li></ul>',
			'<ul id="list"><li bails:id="items" bails:path="list:items:21">Luis</li></ul>',
			cx
		);

		const item = list.firstElementChild!;
		expect(item.getAttribute('bails:path')).toBe('list:items:21');
		expect(item.textContent).toBe('Luis');
	});

	test('keeps the nodes that stay', () => {
		const { cx } = context();
		document.body.innerHTML = '<ul id="l"><li>a</li><li>b</li></ul>';
		const list = document.getElementById('l')!;
		const [a, b] = Array.from(list.children);

		morph(list, parse('<ul id="l"><li>A</li><li>B</li><li>C</li></ul>', 'l', document)!, cx);

		expect(document.getElementById('l')).toBe(list);
		expect(list.children[0]).toBe(a);
		expect(list.children[1]).toBe(b);
		expect(list.textContent).toBe('ABC');
	});

	test('moves the children with ids to their new places', () => {
		const { cx, log } = context();
		document.body.innerHTML = '<ul id="l"><li id="a">a</li><li id="b">b</li><li id="c">c</li></ul>';
		const list = document.getElementById('l')!;
		const [a, b, c] = Array.from(list.children);

		morph(list, parse('<ul id="l"><li id="c">c</li><li id="a">a!</li><li id="d">d</li></ul>', 'l', document)!, cx);

		expect(Array.from(list.children).map((li) => li.id)).toEqual(['c', 'a', 'd']);
		expect(list.children[0]).toBe(c);
		expect(list.children[1]).toBe(a);
		expect(a.textContent).toBe('a!');
		expect(b.isConnected).toBe(false);
		expect(log).toEqual(['removing #b in', 'added #d']);
	});

	describe('with moveBefore', () => {
		const original = Object.getOwnPropertyDescriptor(Element.prototype, 'moveBefore');
		let moves: string[];

		beforeEach(() => {
			moves = [];
			Object.defineProperty(Element.prototype, 'moveBefore', {
				configurable: true,
				value(this: Element, node: Element, child: Node | null) {
					if (node.id === 'refused') throw new DOMException('refused', 'HierarchyRequestError');
					moves.push(node.id);
					this.insertBefore(node, child);
				}
			});
		});

		afterEach(() => {
			if (original) Object.defineProperty(Element.prototype, 'moveBefore', original);
			else delete (Element.prototype as { moveBefore?: unknown }).moveBefore;
		});

		test('moves the children with ids with it', () => {
			const { cx } = context();
			document.body.innerHTML = '<ul id="l"><li id="a">a</li><li id="b">b</li><li id="c">c</li></ul>';
			const list = document.getElementById('l')!;
			const [a, b, c] = Array.from(list.children);

			morph(list, parse('<ul id="l"><li id="c">c</li><li id="a">a</li><li id="b">b</li></ul>', 'l', document)!, cx);

			expect(moves).toEqual(['c']);
			expect(Array.from(list.children)).toEqual([c, a, b]);
		});

		test('inserts a child it refuses to move', () => {
			const { cx } = context();
			document.body.innerHTML = '<ul id="l"><li id="a">a</li><li id="refused">r</li></ul>';
			const list = document.getElementById('l')!;
			const [a, refused] = Array.from(list.children);

			morph(list, parse('<ul id="l"><li id="refused">r</li><li id="a">a</li></ul>', 'l', document)!, cx);

			expect(moves).toEqual([]);
			expect(Array.from(list.children)).toEqual([refused, a]);
		});
	});

	test('does not let a child that goes away stand in the way of those after it', () => {
		const { cx } = context();
		document.body.innerHTML = '<div id="d"><p id="gone">x</p><span>keep</span></div>';
		const span = document.querySelector('span');

		morph(document.getElementById('d')!, parse('<div id="d"><span>kept</span></div>', 'd', document)!, cx);

		expect(document.querySelector('span')).toBe(span);
		expect(document.getElementById('d')!.innerHTML).toBe('<span>kept</span>');
	});

	test('replaces an element whose tag changes, and tells about both', () => {
		const { cx, log } = context();

		const after = update('<div id="x"><p>a</p></div>', '<section id="x"><p>a</p></section>', cx);

		expect(after.outerHTML).toBe('<section id="x"><p>a</p></section>');
		expect(log).toEqual(['removing #x in', 'added #x']);
	});

	test('tells about an element before it takes it out, and once it put one in', () => {
		const { cx, log } = context();

		update('<div id="x"><p>a</p><em>b</em></div>', '<div id="x"><p>a</p><i>c</i></div>', cx);

		expect(log).toEqual(['added i', 'removing em in']);
	});

	test('shows a hidden component in the place of its placeholder', () => {
		const { cx, log } = context();

		const after = update('<template id="bails-x" data-bails-placeholder></template>', '<p id="bails-x">x</p>', cx);

		expect(after.outerHTML).toBe('<p id="bails-x">x</p>');
		expect(log).toEqual(['removing #bails-x in', 'added #bails-x']);
	});
});

describe('open', () => {
	/** What the page did to its dialogs: jsdom has no show() nor close(), which set `open` as a browser's do. */
	let calls: string[] = [];

	beforeEach(() => {
		calls = [];
		const prototype = window.HTMLElement.prototype as unknown as Record<string, unknown>;
		prototype.show = function (this: HTMLElement) {
			calls.push(`show #${this.id}`);
			this.setAttribute('open', '');
		};
		prototype.close = function (this: HTMLElement) {
			calls.push(`close #${this.id}`);
			this.removeAttribute('open');
		};
	});

	afterEach(() => {
		const prototype = window.HTMLElement.prototype as unknown as Record<string, unknown>;
		delete prototype.show;
		delete prototype.close;
	});

	/** Puts `html` into the page, as it loads. */
	function load(html: string): void {
		document.body.innerHTML = html;
		remember(document);
	}

	function to(html: string): void {
		const { cx } = context();
		morph(document.getElementById('t')!, parse(html, 't', document)!, cx);
	}

	test('a <details> the user opened stays open through an update that writes it closed as before', () => {
		load('<div id="t"><details id="d"><summary>s</summary>a</details></div>');
		const details = document.getElementById('d') as HTMLDetailsElement;
		details.open = true;

		to('<div id="t"><details id="d" class="c"><summary>s</summary>b</details></div>');

		expect(details.open).toBe(true);
		expect(details.className).toBe('c');
		expect(details.textContent).toBe('sb');
	});

	test('a <details> closes when the server writes it closed after it wrote it open, and opens the other way', () => {
		load('<div id="t"><details id="d" open></details></div>');
		const details = document.getElementById('d') as HTMLDetailsElement;

		to('<div id="t"><details id="d"></details></div>');
		expect(details.open).toBe(false);

		details.open = true;
		to('<div id="t"><details id="d"></details></div>');
		expect(details.open).toBe(true);

		details.open = false;
		to('<div id="t"><details id="d" open></details></div>');
		expect(details.open).toBe(true);
	});

	test('a dialog a script opened stays open through an update that writes it closed as before', () => {
		load('<div id="t"><dialog id="d"></dialog></div>');
		const dialog = document.getElementById('d')!;
		dialog.setAttribute('open', '');

		to('<div id="t"><dialog id="d"><p>b</p></dialog></div>');

		expect(dialog.hasAttribute('open')).toBe(true);
		expect(calls).toEqual([]);
	});

	test('a dialog is opened with show() and closed with close(), never by its attribute alone', () => {
		load('<div id="t"><dialog id="d"></dialog></div>');

		to('<div id="t"><dialog id="d" open></dialog></div>');
		to('<div id="t"><dialog id="d"></dialog></div>');

		expect(calls).toEqual(['show #d', 'close #d']);
		expect(document.getElementById('d')!.hasAttribute('open')).toBe(false);
	});

	test('an element an update puts in is remembered as the update wrote it', () => {
		load('<div id="t"></div>');

		to('<div id="t"><details id="d"></details></div>');
		const details = document.getElementById('d') as HTMLDetailsElement;
		details.open = true;
		to('<div id="t"><details id="d"></details></div>');

		expect(details.open).toBe(true);
	});

	test('an element the client does not know follows the update', () => {
		document.body.innerHTML = '<div id="t"><details id="d" open></details></div>';

		to('<div id="t"><details id="d"></details></div>');

		expect((document.getElementById('d') as HTMLDetailsElement).open).toBe(false);
	});
});

describe('widgets', () => {
	test('a widget whose version stays is left alone', () => {
		const { cx, log } = context();
		document.body.innerHTML = '<div id="t"><table id="w" data-bails-widget="1" class="a"></table></div>';
		const table = document.getElementById('w')!;
		table.innerHTML = '<tbody><tr><td>drawn in the browser</td></tr></tbody>';
		table.classList.add('ready');

		morph(document.getElementById('t')!, parse('<div id="t"><table id="w" data-bails-widget="1" class="b"></table></div>', 't', document)!, cx);

		expect(document.getElementById('w')).toBe(table);
		expect(table.className).toBe('a ready');
		expect(table.textContent).toBe('drawn in the browser');
		expect(log).toEqual([]);
	});

	test('a widget whose version changes is replaced whole', () => {
		const { cx, log } = context();
		document.body.innerHTML = '<div id="t"><table id="w" data-bails-widget="1"></table></div>';
		const table = document.getElementById('w')!;
		table.innerHTML = '<tbody><tr><td>drawn</td></tr></tbody>';

		morph(document.getElementById('t')!, parse('<div id="t"><table id="w" data-bails-widget="2"></table></div>', 't', document)!, cx);

		const now = document.getElementById('w')!;
		expect(now).not.toBe(table);
		expect(now.outerHTML).toBe('<table id="w" data-bails-widget="2"></table>');
		expect(log).toEqual(['removing #w in', 'added #w']);
	});

	test('an element that becomes a widget, or stops being one, is replaced whole', () => {
		const { cx, log } = context();

		update('<div id="w"><p>a</p></div>', '<div id="w" data-bails-widget="1"></div>', cx);
		update('<div id="w" data-bails-widget="1"><p>drawn</p></div>', '<div id="w"><p>a</p></div>', cx);

		expect(log).toEqual(['removing #w in', 'added #w', 'removing #w in', 'added #w']);
	});

	test('an update of the widget itself follows the same rule', () => {
		const { cx } = context();
		document.body.innerHTML = '<div id="w" data-bails-widget="v">drawn</div>';
		const widget = document.getElementById('w')!;

		morph(widget, parse('<div id="w" data-bails-widget="v"></div>', 'w', document)!, cx);

		expect(document.getElementById('w')).toBe(widget);
		expect(widget.textContent).toBe('drawn');
	});

	test('a widget left alone hears of the element the update brings, one replaced does not', () => {
		const { cx } = context();
		document.body.innerHTML = '<div id="w" data-bails-widget="v">drawn</div>';
		const heard: unknown[] = [];
		const listener = (event: Event): void => {
			heard.push([(event.target as Element).id, ((event as CustomEvent).detail as Element).getAttribute('data-a')]);
		};
		document.addEventListener('bails:widget-kept', listener);

		morph(document.getElementById('w')!, parse('<div id="w" data-bails-widget="v" data-a="1"></div>', 'w', document)!, cx);
		morph(document.getElementById('w')!, parse('<div id="w" data-bails-widget="u" data-a="2"></div>', 'w', document)!, cx);

		document.removeEventListener('bails:widget-kept', listener);
		expect(heard).toEqual([['w', '1']]);
	});
});

describe('form controls', () => {
	test('a control takes the update\'s value', () => {
		const { cx } = context();
		document.body.innerHTML = '<form id="f"><input name="a" value="1"><input type="checkbox" name="b"><textarea name="c">x</textarea></form>';
		const [a, b] = Array.from(document.querySelectorAll('input'));
		const c = document.querySelector('textarea')!;
		a.value = 'typed';
		b.checked = true;
		c.value = 'typed';

		morph(document.getElementById('f')!, parse('<form id="f"><input name="a" value="2"><input type="checkbox" name="b"><textarea name="c">y</textarea></form>', 'f', document)!, cx);

		expect(a.value).toBe('2');
		expect(b.checked).toBe(false);
		expect(c.value).toBe('y');
	});

	test('a control the client keeps keeps what the user gave it', () => {
		document.body.innerHTML = '<form id="f"><input name="a" value="1"><input type="checkbox" name="b"><textarea name="c">x</textarea></form>';
		const [a, b] = Array.from(document.querySelectorAll('input'));
		const c = document.querySelector('textarea')!;
		const { cx } = context([a, b, c]);
		a.value = 'typed';
		b.checked = true;
		c.value = 'typed';

		morph(document.getElementById('f')!, parse('<form id="f"><input name="a" value="2" aria-invalid="true"><input type="checkbox" name="b"><textarea name="c">y</textarea></form>', 'f', document)!, cx);

		expect(a.value).toBe('typed');
		expect(a.getAttribute('aria-invalid')).toBe('true');
		expect(b.checked).toBe(true);
		expect(c.value).toBe('typed');
	});

	test('a control whose name changes takes the update\'s value, and one matched by place is told of', () => {
		document.body.innerHTML = '<form id="f"><div><input name="row:1" value="one"></div><div><input id="i" name="row:2" value="two"><select name="pick"><option value="a">A</option><option value="b">B</option></select></div></form>';
		const [first, second] = Array.from(document.querySelectorAll('input'));
		const select = document.querySelector('select')!;
		const { cx, log } = context([first, second, select]);
		second.value = 'typed';
		select.value = 'b';

		morph(document.getElementById('f')!, parse('<form id="f"><div><input name="row:0" value=""></div><div><input id="i" name="row:9" value="nine"><select name="other"><option value="a" selected>A</option><option value="b">B</option></select></div></form>', 'f', document)!, cx);

		expect(first.value).toBe('');
		expect(second.value).toBe('nine');
		expect(select.value).toBe('a');
		expect(log).toEqual(['renamed row:1', 'renamed pick']);
	});

	test('rows with ids keep their fields wherever they go', () => {
		document.body.innerHTML = '<ul id="l"><li id="bails-l-1"><input name="row:1" value="one"></li><li id="bails-l-2"><input name="row:2" value="two"></li></ul>';
		const [, second] = Array.from(document.querySelectorAll('input'));
		const { cx, log } = context([second]);
		second.value = 'typed';

		morph(document.getElementById('l')!, parse('<ul id="l"><li id="bails-l-0"><input name="row:0" value=""></li><li id="bails-l-1"><input name="row:1" value="one"></li><li id="bails-l-2"><input name="row:2" value="two"></li></ul>', 'l', document)!, cx);

		expect(document.querySelectorAll('input')[2]).toBe(second);
		expect(second.value).toBe('typed');
		expect(log).toEqual(['added #bails-l-0']);
	});

	test('a select takes the update\'s choice, or keeps the user\'s', () => {
		document.body.innerHTML = '<select id="s" name="s"><option value="a">A</option><option value="b">B</option></select>';
		const select = document.querySelector('select')!;
		const next = '<select id="s" name="s"><option value="a">A</option><option value="b">B</option><option value="c" selected>C</option></select>';

		select.value = 'b';
		morph(select, parse(next, 's', document)!, context().cx);
		expect(select.value).toBe('c');

		select.value = 'b';
		morph(select, parse(next, 's', document)!, context([select]).cx);
		expect(select.value).toBe('b');

		morph(select, parse('<select id="s" name="s"><option value="x">X</option><option value="y">Y</option></select>', 's', document)!, context().cx);
		expect(select.value).toBe('x');
	});

	test('what the user is typing into an element they edit stays', () => {
		document.body.innerHTML = '<div id="e" contenteditable="true">typed</div>';
		const editor = document.getElementById('e')!;
		Object.defineProperty(editor, 'isContentEditable', { value: true });
		editor.tabIndex = 0;
		editor.focus();

		morph(editor, parse('<div id="e" contenteditable="true" class="x">server</div>', 'e', document)!, context().cx);

		expect(editor.textContent).toBe('typed');
		expect(editor.className).toBe('x');
	});
});

describe('replacing whole (#852)', () => {
	test('an element is replaced whole when asked, and the page and the widgets in it hear of both', () => {
		document.body.innerHTML = '<div id="d"><input id="i" value="typed"><table id="w" data-bails-widget="1"></table></div>';
		const target = document.getElementById('d')!;
		const { cx, log } = context();

		morph(target, parse('<div id="d"><input id="i" value="x"><table id="w" data-bails-widget="1"></table></div>', 'd', document)!, cx, true);

		expect(document.getElementById('d')).not.toBe(target);
		expect((document.getElementById('i') as HTMLInputElement).value).toBe('x');
		expect(log).toEqual(['removing #d in', 'added #d']);
	});

	test('a child that asks to be replaced is replaced whole inside a morph', () => {
		document.body.innerHTML = '<div id="d"><p id="p" class="scripted">a</p><span id="s">b</span></div>';
		const paragraph = document.getElementById('p');
		const span = document.getElementById('s');
		const { cx, log } = context();

		morph(document.getElementById('d')!, parse('<div id="d"><p id="p" data-bails-replace="1">a</p><span id="s">c</span></div>', 'd', document)!, cx);

		expect(document.getElementById('p')).not.toBe(paragraph);
		expect(document.getElementById('p')!.className).toBe('');
		expect(document.getElementById('s')).toBe(span);
		expect(log).toEqual(['removing #p in', 'added #p']);
	});

	test('the element chooses, else the page', () => {
		const element = (attribute: string) => parse(`<div id="d"${attribute}></div>`, 'd', document)!;
		expect(replaces(element(''), false)).toBe(false);
		expect(replaces(element(''), true)).toBe(true);
		expect(replaces(element(' data-bails-replace="1"'), false)).toBe(true);
		expect(replaces(element(' data-bails-replace="0"'), true)).toBe(false);
	});
});
