/*
 * Pasted HTML without the attributes a page's Content Security Policy reports while the editor parses it (#554): the
 * `style` and the `on…` attributes of its tags, which the editor's schema drops anyway, as the server does again. It is
 * no cleaning: it reads the tags as the browser's parser does in HTML content, puts `/ ` in the place of each of those
 * attributes, which the parser reads as a mere separator, and leaves the rest as it was.
 */

/** The elements whose content the parser reads as text up to their end tag. */
const RAW_TEXT = new Set(['iframe', 'noembed', 'noframes', 'script', 'style', 'textarea', 'title', 'xmp']);

function space(char: string): boolean {
	return char === ' ' || char === '\t' || char === '\n' || char === '\f' || char === '\r';
}

function letter(char: string): boolean {
	return (char >= 'a' && char <= 'z') || (char >= 'A' && char <= 'Z');
}

/** True for an attribute the policy reports: a style, or an event handler. */
function inline(name: string): boolean {
	const lower = name.toLowerCase();
	return lower === 'style' || lower.startsWith('on');
}

/** Where the text that starts at `from` ends: past the first `end`, or the end of `html`. */
function past(html: string, from: number, end: string): number {
	const at = html.indexOf(end, from);
	return at < 0 ? html.length : at + end.length;
}

/** The elements and the attributes of HTML, counted by their names in lowercase. */
export interface Counted {
	elements: Map<string, number>;
	attributes: Map<string, number>;
}

/** What a paste lost, as the server reads it: the names of what the editor dropped, each with how many times. */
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

/** Counts, in `counted`, `count` more of `name`. */
export function countName(counted: Map<string, number>, name: string, times = 1): void {
	counted.set(name, (counted.get(name) ?? 0) + times);
}

/** An empty count. */
export function counted(): Counted {
	return { elements: new Map(), attributes: new Map() };
}

/**
 * What a paste lost: the elements no rule of the editor's schema reads, `read` telling those it does, and the
 * attributes of the pasted HTML, `pasted`, more than the editor writes of the text it took, `written`; at most
 * [MOST_LOST_NAMES] of each, those of a name not [LOST_NAME] left out; `null` for nothing lost.
 */
export function lostOf(pasted: Counted, read: (element: string) => boolean, written: Counted): Lost | null {
	const elements: Record<string, number> = {};
	const attributes: Record<string, number> = {};
	let any = false;
	let names = 0;
	for (const [name, times] of pasted.elements) {
		if (names < MOST_LOST_NAMES && LOST_NAME.test(name) && !read(name)) {
			elements[name] = times;
			names++;
			any = true;
		}
	}
	names = 0;
	for (const [name, times] of pasted.attributes) {
		const lost = times - (written.attributes.get(name) ?? 0);
		if (names < MOST_LOST_NAMES && lost > 0 && LOST_NAME.test(name)) {
			attributes[name] = lost;
			names++;
			any = true;
		}
	}
	return any ? { elements, attributes } : null;
}

/** What the line of a paste's loss names, in its order. */
export const LOSSES = ['scripts', 'embedded', 'forms', 'images', 'tables', 'links', 'formatting'] as const;

export type Loss = (typeof LOSSES)[number];

const ELEMENTS_OF: Record<Loss, string> = {
	scripts: 'script noscript',
	embedded: 'iframe frame frameset object embed applet video audio canvas svg math',
	forms: 'form input button select textarea',
	images: 'img picture',
	tables: 'table',
	links: 'a',
	formatting: 'h1 h2 h3 h4 h5 h6 b strong i em u s strike del code pre sub sup mark ul ol li blockquote hr'
};

const LOSS_OF = new Map<string, Loss>(LOSSES.flatMap((loss) => ELEMENTS_OF[loss].split(' ').map((name) => [name, loss] as const)));

/**
 * What the user is told a paste lost: the kinds of the elements `lost`, its event handlers as scripts, and the images
 * and the links of `pasted` the editor did not write, `written`, for their addresses. The wrappers and the styles of a
 * word processor are no loss: their text stays.
 */
export function lossesOf(lost: Lost | null, pasted: Counted, written: Counted): Loss[] {
	const losses = new Set<Loss>();
	for (const name of Object.keys(lost?.elements ?? {})) {
		const loss = LOSS_OF.get(name);
		if (loss) {
			losses.add(loss);
		}
	}
	if (Object.keys(lost?.attributes ?? {}).some((name) => name.startsWith('on'))) {
		losses.add('scripts');
	}
	if ((pasted.elements.get('img') ?? 0) > (written.elements.get('img') ?? 0)) {
		losses.add('images');
	}
	if (pasted.elements.has('a') && !written.elements.has('a')) {
		losses.add('links');
	}
	return LOSSES.filter((loss) => losses.has(loss));
}

/**
 * The HTML pasted, without the `style` and the `on…` attributes of its tags; its elements and their attributes
 * counted into `seen`, those of the clipboard's wrappers apart.
 */
export function withoutInlineAttributes(html: string, seen?: Counted): string {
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
		const told = seen && !closing && !WRAPPERS.has(name) ? seen : undefined;
		if (told) {
			countName(told.elements, name);
		}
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
			const attribute = html.slice(start, index);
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
			if (told) {
				countName(told.attributes, attribute.toLowerCase());
			}
			if (inline(attribute)) {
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
