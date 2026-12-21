/*
 * What the trees (tree.ts) and the tree grids (tree-grid.ts) made from JSON share: a branch's children read from the
 * component's resource, and a node's template copied from the component's own and filled as text alone.
 */

/** The most nodes built from one answer. */
export const MOST_NODES = 5000;

/** The deepest level shown. */
export const MOST_LEVEL = 64;

/** The most bytes of a key, as the server takes them. */
const MOST_KEY = 200;

/** A field of a template: `{{name}}`, `{{{name}}}`, `{{@key}}` or `{{a.b}}`. */
const FIELD_PATTERN = /\{\{\{?\s*(@?[A-Za-z0-9_.-]{1,100})\s*\}?\}\}/g;

/** The attributes of the markup of a node's own icon, and of a branch's open, on the element of its icon. */
const ICON = 'data-antilia-tree-icon';
const ICON_OPEN = 'data-antilia-tree-icon-open';

/** The most characters of an icon's markup, the most elements in one another in it, and the most icons kept built. */
const MOST_ICON = 50_000;
const MOST_ICON_DEPTH = 16;
const MOST_ICONS = 500;

/** The elements an icon is built of, by their name in lower case, as markup may write it; `i` and `span` are HTML's. */
const DRAWN = new Map(['i', 'span', 'svg', 'g', 'path', 'circle', 'ellipse', 'line', 'polyline', 'polygon', 'rect', 'text',
	'tspan', 'title', 'defs', 'linearGradient', 'radialGradient', 'stop', 'clipPath', 'mask'].map((name) => [name.toLowerCase(), name]));
const HTML_DRAWN = new Set(['i', 'span']);

/** The elements of HTML that have no end. */
const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'source', 'track', 'wbr']);

/** The attributes of an icon's elements: none that runs script, names an address or is a style. */
const DRAWING = new RegExp('^(?:class|id|role|focusable|aria-[a-z]+|viewBox|preserveAspectRatio|width|height|d|x|y|x1|y1|x2|y2|' +
	'cx|cy|r|rx|ry|fx|fy|dx|dy|points|pathLength|transform|color|opacity|offset|mask|(?:fill|stroke|stop|clip)(?:-[a-z]+)*|' +
	'font-(?:family|size|style|weight)|text-anchor|dominant-baseline|vector-effect|paint-order|shape-rendering|' +
	'gradientUnits|gradientTransform|spreadMethod|clipPathUnits|maskUnits|maskContentUnits)$');

/** The attributes of SVG with capitals in their name, by their name in lower case. */
const SVG_CASED = new Map(['viewBox', 'preserveAspectRatio', 'pathLength', 'gradientUnits', 'gradientTransform', 'spreadMethod',
	'clipPathUnits', 'maskUnits', 'maskContentUnits'].map((name) => [name.toLowerCase(), name]));

/** An address in a value but one of the icon itself. */
const FOREIGN_URL = /url\((?!\s*["']?#)|\\/i;

/** The namespaces of an icon's elements. */
const HTML_NS = 'http://www.w3.org/1999/xhtml';
const SVG_NS = 'http://www.w3.org/2000/svg';

/** The elements whose tags the body takes as no element. */
const IGNORED = new Set(['html', 'head', 'body']);

/** The pieces of markup: a comment, an end tag, another tag that is no element, an element's start, an attribute. */
const COMMENT = /<!--(?:-?>|[\s\S]*?(?:-->|$))/y;
const END_TAG = /<\/([A-Za-z][^\s/>]*)[^>]*(?:>|$)/y;
const NO_ELEMENT = /<[!?/][^>]*(?:>|$)/y;
const START_TAG = /<([A-Za-z][^\s/>]*)/y;
const ATTRIBUTE = /[\s/]*([^\s/>][^\s/>=]*)(?:\s*=\s*(?:"([^"]*)("?)|'([^']*)('?)|([^\s>]*)))?/y;
const TAG_END = /[\s/]*(>|$)/y;

/** A reference to a character: by its number, decimal or hexadecimal, or by one of the names icons use. */
const REFERENCE = /&(?:#([0-9]{1,7})|#[xX]([0-9a-fA-F]{1,6})|(amp|lt|gt|quot|apos|nbsp));/g;
const NAMED: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0' };

/** The icons built, by their markup. */
const icons = new Map<string, DocumentFragment>();

/** A node as the resource gives it. */
export interface JsonNode {
	key: string;
	leaf: boolean;
	data: unknown;
	/** The markup of an icon of the node's own, and of a branch's as it is open (#1193). */
	icon?: string;
	iconOpen?: string;
	children?: JsonNode[];
}

function isIcon(value: unknown): boolean {
	return value === undefined || typeof value === 'string';
}

export function isNode(value: unknown): value is JsonNode {
	if (value === null || typeof value !== 'object') {
		return false;
	}
	const node = value as Record<string, unknown>;
	return typeof node.key === 'string' && node.key !== '' && node.key.length <= MOST_KEY &&
		typeof node.leaf === 'boolean' && isIcon(node.icon) && isIcon(node.iconOpen) && (node.children === undefined || Array.isArray(node.children));
}

/** A copy of the component's template `part`. */
export function copyPart(host: HTMLElement, name: string): DocumentFragment {
	const template = Array.from(host.querySelectorAll<HTMLTemplateElement>(':scope > template.antilia-tree-template'))
		.find((each) => each.getAttribute('data-antilia-tree-part') === name);
	return template ? document.importNode(template.content, true) : document.createDocumentFragment();
}

/** Keeps the icons of a node's own on its element `icon`, as the server writes a branch's. */
export function keepIcons(icon: Element | null, node: JsonNode): void {
	if (node.icon !== undefined) {
		icon?.setAttribute(ICON, node.icon);
	}
	if (node.iconOpen !== undefined) {
		icon?.setAttribute(ICON_OPEN, node.iconOpen);
	}
}

/** Draws the icon of a node whose `aria-expanded` is `expanded`: its own, or a leaf's, or a branch's closed or open. */
export function drawIcon(host: HTMLElement, icon: Element | null | undefined, expanded: string | null): void {
	const own = icon?.getAttribute(expanded === 'true' ? ICON_OPEN : ICON);
	icon?.replaceChildren(own != null
		? ownIcon(own)
		: copyPart(host, expanded === null ? 'leaf' : expanded === 'true' ? 'folder-open' : 'folder'));
}

/** The icon of `markup`, built from the elements and the attributes that draw one alone. */
function ownIcon(markup: string): DocumentFragment {
	let icon = icons.get(markup);
	if (!icon) {
		icon = document.createDocumentFragment();
		if (markup.length <= MOST_ICON) {
			build(readIcon(markup), icon);
		}
		if (icons.size >= MOST_ICONS) {
			icons.clear();
		}
		icons.set(markup, icon);
	}
	return document.importNode(icon, true);
}

function build(nodes: IconNode[], to: Node): void {
	for (const node of nodes) {
		if (typeof node === 'string') {
			to.appendChild(document.createTextNode(node));
		} else {
			const element = document.createElementNS(node.svg ? SVG_NS : HTML_NS, node.name);
			for (const [name, value] of node.attributes) {
				element.setAttribute(name, value);
			}
			build(node.children, element);
			to.appendChild(element);
		}
	}
}

/** An element of an icon, or a text. */
export type IconNode = string | IconElement;

export interface IconElement {
	name: string;
	svg: boolean;
	attributes: [string, string][];
	children: IconNode[];
}

/** An element open as the markup is read: its name in lower case, and its children, `null` for one not drawn. */
interface Open {
	name: string;
	svg: boolean;
	children: IconNode[] | null;
}

/**
 * The elements and the texts that draw an icon of `markup`, read as the browser reads HTML in the main but without its
 * parser (#1470), to which a page that requires Trusted Types gives no string: an element not drawn goes with all in it.
 */
export function readIcon(markup: string): IconNode[] {
	const top: IconNode[] = [];
	const open: Open[] = [{ name: '', svg: false, children: top }];
	let at = 0;
	while (at < markup.length) {
		const parent = open[open.length - 1] as Open;
		const next = markup.indexOf('<', at);
		if (next !== at) {
			const end = next < 0 ? markup.length : next;
			addText(parent, markup.slice(at, end));
			at = end;
			continue;
		}
		const endTag = matchAt(END_TAG, markup, at);
		const startTag = endTag ? null : matchAt(START_TAG, markup, at);
		const comment = endTag || startTag ? null : matchAt(COMMENT, markup, at) ?? matchAt(NO_ELEMENT, markup, at);
		if (endTag) {
			const name = (endTag[1] as string).toLowerCase();
			let index = open.length - 1;
			while (index > 0 && open[index]?.name !== name) {
				index -= 1;
			}
			if (index > 0) {
				open.length = index;
			}
			at += endTag[0].length;
		} else if (startTag) {
			const tag = readTag(markup, at + startTag[0].length);
			if (!tag) {
				break;
			}
			start(open, (startTag[1] as string).toLowerCase(), tag);
			at = tag.end;
		} else if (comment) {
			at += comment[0].length;
		} else {
			addText(parent, '<');
			at += 1;
		}
	}
	return top;
}

/** A start tag read: its attributes, by their name in lower case, whether it ends with `/>`, and where it ends. */
interface Tag {
	attributes: [string, string][];
	selfClosing: boolean;
	end: number;
}

function matchAt(pattern: RegExp, markup: string, at: number): RegExpExecArray | null {
	pattern.lastIndex = at;
	return pattern.exec(markup);
}

/** The tag whose attributes start at `from`, `null` where the markup ends in it. */
function readTag(markup: string, from: number): Tag | null {
	const attributes: [string, string][] = [];
	const names = new Set<string>();
	let at = from;
	for (;;) {
		const end = matchAt(TAG_END, markup, at);
		if (end) {
			const close = at + end[0].length;
			return end[1] === '>' ? { attributes, selfClosing: end[0].endsWith('/>'), end: close } : null;
		}
		const attribute = matchAt(ATTRIBUTE, markup, at);
		if (!attribute || attribute[3] === '' || attribute[5] === '') {
			return null;
		}
		const name = (attribute[1] as string).toLowerCase();
		if (!names.has(name)) {
			names.add(name);
			attributes.push([name, decoded(attribute[2] ?? attribute[4] ?? attribute[6] ?? '')]);
		}
		at += attribute[0].length;
	}
}

/** Opens the element `name` of `tag` in the one open last, kept where it draws, and alone where it ends at once. */
function start(open: Open[], name: string, tag: Tag): void {
	if (IGNORED.has(name)) {
		return;
	}
	const parent = open[open.length - 1] as Open;
	const svg = parent.svg ? !HTML_DRAWN.has(name) : name === 'svg';
	const drawn = DRAWN.get(name);
	let children: IconNode[] | null = null;
	if (parent.children && drawn !== undefined && (HTML_DRAWN.has(name) ? !parent.svg : svg) && open.length <= MOST_ICON_DEPTH) {
		const element: IconElement = { name: drawn, svg, attributes: [], children: [] };
		for (const [lower, value] of tag.attributes) {
			const attribute = svg ? SVG_CASED.get(lower) ?? lower : lower;
			if (DRAWING.test(attribute) && !FOREIGN_URL.test(value)) {
				element.attributes.push([attribute, value]);
			}
		}
		parent.children.push(element);
		children = element.children;
	}
	if (svg ? !tag.selfClosing : !VOID.has(name)) {
		open.push({ name, svg, children });
	}
}

function addText(parent: Open, text: string): void {
	const { children } = parent;
	if (children) {
		const last = children.length - 1;
		if (typeof children[last] === 'string') {
			children[last] += decoded(text);
		} else {
			children.push(decoded(text));
		}
	}
}

function decoded(text: string): string {
	return text.replace(REFERENCE, (reference, decimal?: string, hex?: string, name?: string) => {
		if (name !== undefined) {
			return NAMED[name] ?? reference;
		}
		const code = decimal !== undefined ? Number.parseInt(decimal, 10) : Number.parseInt(hex ?? '', 16);
		return code > 0 && code <= 0x10ffff && (code < 0xd800 || code > 0xdfff) ? String.fromCodePoint(code) : '\ufffd';
	});
}

/** The id of the element of the node `key` of a tree or a tree grid made from JSON, as the server writes it. */
export function nodeId(host: HTMLElement, key: string): string {
	const digits = Array.from(new TextEncoder().encode(key), (byte) => byte.toString(16).padStart(2, '0')).join('');
	return `${host.getAttribute('data-antilia-tree-nodes') ?? ''}${digits}`;
}

/** The value at `path` of a node's fields, as text. */
function valueOf(data: unknown, meta: Record<string, string>, path: string): string {
	if (path.startsWith('@')) {
		return meta[path.slice(1)] ?? '';
	}
	let value: unknown = data;
	for (const name of path.split('.')) {
		value = value !== null && typeof value === 'object' && Object.hasOwn(value, name)
			? (value as Record<string, unknown>)[name]
			: undefined;
	}
	return typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean' ? String(value) : '';
}

/** Whether a template fills the attribute `name`: none that runs script or names an address. */
function fillable(name: string): boolean {
	return name === 'class' || name === 'title' || name === 'alt' || name.startsWith('aria-') ||
		(name.startsWith('data-') && !name.startsWith('data-bails'));
}

/** Fills the fields of a node's template in its text and the attributes it may, as text alone. */
export function fill(root: Node, data: unknown, meta: Record<string, string>): void {
	const filled = (text: string): string => text.replace(FIELD_PATTERN, (_, path: string) => valueOf(data, meta, path));
	const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
	for (let node = walker.nextNode(); node; node = walker.nextNode()) {
		if (node instanceof Text) {
			if (node.data.includes('{{')) {
				node.data = filled(node.data);
			}
		} else if (node instanceof Element) {
			for (const attribute of Array.from(node.attributes)) {
				if (!attribute.value.includes('{{')) {
					continue;
				}
				if (fillable(attribute.name)) {
					attribute.value = filled(attribute.value);
				} else {
					node.removeAttribute(attribute.name);
				}
			}
		}
	}
}

/** Whether `url` is of the page's own site. */
function siteUrl(url: string): boolean {
	return url !== '' && !/^[A-Za-z][A-Za-z0-9+.-]*:/.test(url) && !url.startsWith('//') && !url.includes('\\');
}

/** Reads the children of the branch whose lineage is `keys`, root first, from `url`; null when they cannot be read. */
export async function readChildren(url: string, keys: string[]): Promise<JsonNode[] | null> {
	if (!siteUrl(url)) {
		return null;
	}
	const address = new URL(url, document.baseURI);
	const state = document.querySelector('meta[name="bails-state"]')?.getAttribute('content');
	if (state) {
		address.searchParams.set('s', state);
	}
	for (const key of keys) {
		address.searchParams.append('key', key);
	}
	try {
		const response = await fetch(address.href, { credentials: 'same-origin', headers: { Accept: 'application/json' } });
		const answer = response.ok ? await response.json() as { nodes?: unknown } : null;
		return Array.isArray(answer?.nodes) ? answer.nodes as JsonNode[] : null;
	} catch {
		return null;
	}
}
