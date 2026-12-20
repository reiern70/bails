/*
 * Pasted HTML made ready for the editor. Its tags first lose the attributes a page's Content Security Policy reports
 * while the browser parses them (#554): the `on…` attributes go, `/ ` in the place of each, which the parser reads as a
 * mere separator, and each `style` becomes [PASTED_STYLE], an attribute of no effect. Once parsed, what those styles say
 * the editor has a mark or an alignment for becomes its element or class (#1215). It is no cleaning: the editor's schema
 * drops the rest, and the server cleans the text again.
 */

/** The elements whose content the parser reads as text up to their end tag. */
const RAW_TEXT = new Set(['iframe', 'noembed', 'noframes', 'script', 'style', 'textarea', 'title', 'xmp']);

function space(char: string): boolean {
	return char === ' ' || char === '\t' || char === '\n' || char === '\f' || char === '\r';
}

function letter(char: string): boolean {
	return (char >= 'a' && char <= 'z') || (char >= 'A' && char <= 'Z');
}

/** The attribute the `style` of a pasted element becomes. */
export const PASTED_STYLE = 'data-antilia-style';

/** Where the text that starts at `from` ends: past the first `end`, or the end of `html`. */
function past(html: string, from: number, end: string): number {
	const at = html.indexOf(end, from);
	return at < 0 ? html.length : at + end.length;
}

/** What a paste holds: its elements and its event handlers, counted by name, and its links by where they go. */
export interface Counted {
	elements: Map<string, number>;
	handlers: Map<string, number>;
	safeLinks: number;
	unsafeLinks: number;
}

/** What a paste lost, as the server reads it: the names of what the editor left out, each with how many times. */
export interface Lost {
	elements: Record<string, number>;
	attributes: Record<string, number>;
}

/** The most names of each kind a paste's loss tells, as the server's report keeps. */
export const MOST_LOST_NAMES = 32;

/** A name of an element or an attribute the loss of a paste tells. */
export const LOST_NAME = /^[a-z][a-z0-9:._-]{0,39}$/;

/** The elements a clipboard wraps the HTML copied in, which no paste loses. */
const WRAPPERS = new Set(['html', 'head', 'body', 'meta']);

/** The elements no feature of the editor writes but one of the page's own. */
const NEVER_KEPT = 'script iframe frame frameset object embed applet form input button select textarea video audio canvas svg math';

/** The elements the editor keeps one for one. */
const ONE_FOR_ONE = new Set(`${NEVER_KEPT} h1 h2 h3 h4 h5 h6 blockquote pre hr table img ul ol`.split(' '));

/** The marks of text, which the editor joins as it writes them: only one kept nowhere is lost. */
const MARKS = new Set(['strong', 'em', 'u', 's', 'code', 'sup', 'sub', 'mark']);

/** The other names of a mark, by the one the editor writes. */
const SAME_AS = new Map([['b', 'strong'], ['i', 'em'], ['strike', 's'], ['del', 's']]);

/** Counts, in `counted`, one more of `name`. */
export function countName(counted: Map<string, number>, name: string): void {
	counted.set(name, (counted.get(name) ?? 0) + 1);
}

/** An empty count. */
export function counted(): Counted {
	return { elements: new Map(), handlers: new Map(), safeLinks: 0, unsafeLinks: 0 };
}

/** Counts into `seen` the elements under `root`, its links by whether `safe` takes their addresses. */
export function countPasted(root: ParentNode, safe: (url: string) => boolean, seen: Counted): void {
	for (const element of Array.from(root.querySelectorAll('*'))) {
		const name = element.localName.toLowerCase();
		const address = name === 'a' ? element.getAttribute('href') : null;
		if (address !== null) {
			if (safe(address)) {
				seen.safeLinks++;
			} else {
				seen.unsafeLinks++;
			}
		} else if (name !== 'code' || !element.closest('pre')) {
			countName(seen.elements, SAME_AS.get(name) ?? name);
		}
	}
}

/**
 * What a paste lost, of what it held, `pasted`, and the elements the editor writes of it, `written`: the blocks, the
 * images and what no feature writes, each not written again; the marks and the links written nowhere; the links to
 * addresses the editor does not take; and the event handlers. The spans and the styles of a word processor are no loss:
 * their text stays. At most [MOST_LOST_NAMES] of each kind, those of a name not [LOST_NAME] left out; `null` for nothing
 * lost.
 */
export function lostOf(pasted: Counted, written: Map<string, number>): Lost | null {
	const elements: [string, number][] = [];
	for (const [name, times] of pasted.elements) {
		if (ONE_FOR_ONE.has(name)) {
			elements.push([name, times - (written.get(name) ?? 0)]);
		} else if (MARKS.has(name) && !written.has(name)) {
			elements.push([name, times]);
		}
	}
	elements.push(['a', pasted.unsafeLinks + (written.has('a') ? 0 : pasted.safeLinks)]);
	const most = (names: [string, number][]): Record<string, number> =>
		Object.fromEntries(names.filter(([name, times]) => times > 0 && LOST_NAME.test(name)).slice(0, MOST_LOST_NAMES));
	const lost = { elements: most(elements), attributes: most([...pasted.handlers]) };
	return Object.keys(lost.elements).length + Object.keys(lost.attributes).length > 0 ? lost : null;
}

/** What the line of a paste's loss names, in its order. */
export const LOSSES = ['scripts', 'embedded', 'forms', 'images', 'tables', 'links', 'formatting'] as const;

export type Loss = (typeof LOSSES)[number];

const ELEMENTS_OF: Partial<Record<Loss, string>> = {
	scripts: 'script',
	embedded: 'iframe frame frameset object embed applet video audio canvas svg math',
	forms: 'form input button select textarea',
	images: 'img',
	tables: 'table',
	links: 'a'
};

const LOSS_OF = new Map<string, Loss>(
	LOSSES.flatMap((loss) => (ELEMENTS_OF[loss]?.split(' ') ?? []).map((name) => [name, loss] as const))
);

/** What the user is told a paste lost: the kinds of the elements lost, its event handlers as scripts. */
export function lossesOf(lost: Lost | null): Loss[] {
	const losses = new Set<Loss>(Object.keys(lost?.elements ?? {}).map((name) => LOSS_OF.get(name) ?? 'formatting'));
	if (Object.keys(lost?.attributes ?? {}).length > 0) {
		losses.add('scripts');
	}
	return LOSSES.filter((loss) => losses.has(loss));
}

/** The elements of text, whose styles may be marks: not the blocks, whose headings are bold by themselves. */
const INLINE = new Set(
	'a abbr b bdi bdo big cite code del dfn em font i ins kbd label mark q s samp small span strike strong sub sup time tt u var'
		.split(' ')
);

/** The declarations of a style, by their names in lowercase, the last of each. */
function declarationsOf(style: string): Map<string, string> {
	const declarations = new Map<string, string>();
	for (const declaration of style.toLowerCase().split(';')) {
		const colon = declaration.indexOf(':');
		if (colon > 0) {
			declarations.set(declaration.slice(0, colon).trim(), declaration.slice(colon + 1).replace('!important', '').trim());
		}
	}
	return declarations;
}

/**
 * The marks the style of an element named `name` gives its text, as the names of their elements; and whether the
 * element is a bold one the style makes plain, as the `<b style="font-weight:normal">` Google Docs wraps a paste in.
 */
export function marksOf(name: string, style: string): { marks: string[]; plain: boolean } {
	const marks: string[] = [];
	if (!INLINE.has(name)) {
		return { marks, plain: false };
	}
	const declarations = declarationsOf(style);
	const weight = declarations.get('font-weight') ?? '';
	const heavy = /^\d+$/.test(weight) ? Number(weight) >= 600 : weight === 'bold' || weight === 'bolder';
	if (heavy) {
		marks.push('strong');
	}
	if (/^(italic|oblique)\b/.test(declarations.get('font-style') ?? '')) {
		marks.push('em');
	}
	const lines = `${declarations.get('text-decoration') ?? ''} ${declarations.get('text-decoration-line') ?? ''}`.split(/\s+/);
	if (lines.includes('underline')) {
		marks.push('u');
	}
	if (lines.includes('line-through')) {
		marks.push('s');
	}
	const raised = declarations.get('vertical-align');
	if (raised === 'super' || raised === 'sub') {
		marks.push(raised === 'super' ? 'sup' : 'sub');
	}
	return { marks, plain: (name === 'b' || name === 'strong') && !heavy && /^(normal|\d+)$/.test(weight) };
}

/** The alignment the style of a block, else its `align`, gives its text; `null` for the start, the default. */
export function alignmentOf(style: string, align: string): 'center' | 'right' | 'justify' | null {
	const given = declarationsOf(style).get('text-align') ?? align.trim().toLowerCase();
	const alignment = given === 'end' ? 'right' : given;
	return alignment === 'center' || alignment === 'right' || alignment === 'justify' ? alignment : null;
}

/** Writes what the styles pasted under `root` say as the elements and the classes the editor's schema reads. */
export function stylesToElements(root: ParentNode): void {
	for (const element of Array.from(root.querySelectorAll(`[${PASTED_STYLE}], [align]`))) {
		const style = element.getAttribute(PASTED_STYLE) ?? '';
		element.removeAttribute(PASTED_STYLE);
		const name = element.localName;
		if (/^(p|h[1-6]|td|th)$/.test(name) && !/\bantilia-text-/.test(element.className)) {
			const alignment = alignmentOf(style, element.getAttribute('align') ?? '');
			if (alignment) {
				element.classList.add(`antilia-text-${alignment}`);
			}
		}
		// the text of a code block has no marks
		const { marks, plain } = element.closest('pre') ? { marks: [], plain: false } : marksOf(name, style);
		if (element.hasChildNodes()) {
			for (const mark of marks) {
				const inner = element.ownerDocument.createElement(mark);
				inner.append(...Array.from(element.childNodes));
				element.append(inner);
			}
		}
		if (plain) {
			element.replaceWith(...Array.from(element.childNodes));
		}
	}
}

/**
 * The HTML pasted, without the `on…` attributes of its tags, counted into `handlers`, those of the clipboard's wrappers
 * apart, and with each `style` as [PASTED_STYLE].
 */
export function withoutInlineAttributes(html: string, handlers?: Map<string, number>): string {
	const parts: string[] = [];
	let kept = 0;
	let at = 0;
	while (at < html.length) {
		const open = html.indexOf('<', at);
		if (open < 0) {
			break;
		}
		const next = html.charAt(open + 1);
		if (html.startsWith('<!--', open)) {
			at = Math.min(past(html, open + 2, '-->'), past(html, open + 4, '--!>'));
			continue;
		}
		const closing = next === '/';
		if (next === '!' || next === '?' || (closing && !letter(html.charAt(open + 2)))) {
			at = past(html, open + 2, '>');
			continue;
		}
		if (!closing && !letter(next)) {
			at = open + 1;
			continue;
		}
		let index = closing ? open + 2 : open + 1;
		const nameStart = index;
		while (index < html.length && !space(html[index]) && html[index] !== '/' && html[index] !== '>') {
			index++;
		}
		const name = html.slice(nameStart, index).toLowerCase();
		const told = closing || WRAPPERS.has(name) ? undefined : handlers;
		for (;;) {
			while (index < html.length && (space(html[index]) || html[index] === '/')) {
				index++;
			}
			if (index >= html.length || html[index] === '>') {
				break;
			}
			const start = index++;
			while (index < html.length && !space(html[index]) && !'/>='.includes(html[index])) {
				index++;
			}
			const attribute = html.slice(start, index).toLowerCase();
			const end = index;
			let value = index;
			while (value < html.length && space(html[value])) {
				value++;
			}
			if (html[value] === '=') {
				value++;
				while (value < html.length && space(html[value])) {
					value++;
				}
				const quote = html[value];
				if (quote === '"' || quote === "'") {
					index = past(html, value + 1, quote);
				} else {
					while (value < html.length && !space(html[value]) && html[value] !== '>') {
						value++;
					}
					index = value;
				}
			}
			if (attribute === 'style') {
				parts.push(html.slice(kept, start), PASTED_STYLE);
				kept = end;
			} else if (attribute.startsWith('on')) {
				if (told) {
					countName(told, attribute);
				}
				parts.push(html.slice(kept, start), '/ ');
				kept = index;
			}
		}
		at = index + 1;
		if (closing) {
			continue;
		}
		if (name === 'plaintext') {
			break;
		}
		if (RAW_TEXT.has(name)) {
			const end = new RegExp(`</${name}[\\t\\n\\f\\r />]`, 'gi');
			end.lastIndex = at;
			at = end.exec(html)?.index ?? html.length;
		}
	}
	parts.push(html.slice(kept));
	return parts.join('');
}
