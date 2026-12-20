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

/** The elements an icon is built of. */
const DRAWN = new Set(['i', 'span', 'svg', 'g', 'path', 'circle', 'ellipse', 'line', 'polyline', 'polygon', 'rect', 'text',
	'tspan', 'title', 'defs', 'linearGradient', 'radialGradient', 'stop', 'clipPath', 'mask']);

/** The attributes of an icon's elements: none that runs script, names an address or is a style. */
const DRAWING = new RegExp('^(?:class|id|role|focusable|aria-[a-z]+|viewBox|preserveAspectRatio|width|height|d|x|y|x1|y1|x2|y2|' +
	'cx|cy|r|rx|ry|fx|fy|dx|dy|points|pathLength|transform|color|opacity|offset|mask|(?:fill|stroke|stop|clip)(?:-[a-z]+)*|' +
	'font-(?:family|size|style|weight)|text-anchor|dominant-baseline|vector-effect|paint-order|shape-rendering|' +
	'gradientUnits|gradientTransform|spreadMethod|clipPathUnits|maskUnits|maskContentUnits)$');

/** An address in a value but one of the icon itself. */
const FOREIGN_URL = /url\((?!\s*["']?#)|\\/i;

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
			copyDrawn(new DOMParser().parseFromString(markup, 'text/html').body, icon, 0);
		}
		if (icons.size >= MOST_ICONS) {
			icons.clear();
		}
		icons.set(markup, icon);
	}
	return document.importNode(icon, true);
}

function copyDrawn(from: Element, to: Node, depth: number): void {
	for (const child of Array.from(from.childNodes)) {
		if (child instanceof Text) {
			to.appendChild(document.createTextNode(child.data));
		} else if (child instanceof Element && DRAWN.has(child.localName) && depth < MOST_ICON_DEPTH) {
			const copy = document.createElementNS(child.namespaceURI, child.localName);
			for (const { name, value } of Array.from(child.attributes)) {
				if (DRAWING.test(name) && !FOREIGN_URL.test(value)) {
					copy.setAttribute(name, value);
				}
			}
			copyDrawn(child, copy, depth + 1);
			to.appendChild(copy);
		}
	}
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
