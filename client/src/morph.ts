/*
 * Morphing: an element of the page becomes the HTML of an update while keeping the nodes that stay, so the focus, the
 * caret and what the user typed survive. Children are matched by their id, and otherwise by their place and tag. An
 * element with data-bails-widget is left alone while its version stays the same, and replaced whole when it changes;
 * one with data-bails-replace="1" is replaced whole (#852).
 */

import { REPLACE_ATTRIBUTE, WIDGET_ATTRIBUTE, WIDGET_KEPT_EVENT } from './protocol.ts';
import { trustedAttribute, trustedHtml } from './trusted.ts';

/** What a morph tells the client, and what it asks it. */
export interface MorphContext {
	/** An element is about to be taken out of the page. */
	removing(element: Element): void;

	/** An element was put into the page. */
	added(element: Element): void;

	/** Whether a form control keeps the value the user gave it, instead of the update's. */
	keeps(control: Element): boolean;

	/** A form control matched by its place, not by an id, got another `name` (#857). */
	renamed(control: Element): void;
}

const ELEMENT_NODE = 1;
const HTML_NAMESPACE = 'http://www.w3.org/1999/xhtml';

/** The elements whose `open` is the page's state as much as the server's markup (#856). */
const OPENABLE = 'details, dialog';

/** The `open` the server last wrote of each <details> and <dialog>. */
const written = new WeakMap<Element, boolean>();

/** The start of an update's HTML whose element is the page's <body>. */
const BODY_START = /^\s*<body[\s/>]/i;

/**
 * The element an update's HTML describes: the one at its top with the id, or else the first. A <body>, which the
 * parser drops from a template, is read as the body of a document of its own, with its attributes. Inside an SVG or a
 * MathML element it is read as what stands there, HTML again inside a <foreignObject> (#1812).
 *
 * @param html the element's outer HTML
 * @param id its markup id
 * @param document the page, whose parser reads it
 * @param parent the element of the page it goes into
 */
export function parse(html: string, id: string, document: Document, parent: Element | null = null): Element | null {
	if (BODY_START.test(html)) {
		return parsePage(html, document).body;
	}
	const template = document.createElement('template');
	let root: ParentNode = template.content;
	if (parent === null || parent.namespaceURI === HTML_NAMESPACE) {
		template.innerHTML = trustedHtml(document, html);
	} else {
		// A copy in the template's document, which runs and loads nothing.
		const context = template.content.ownerDocument.importNode(parent, false);
		context.innerHTML = trustedHtml(document, html);
		root = context;
	}
	const elements = Array.from(root.children);
	return elements.find((element) => element.id === id) ?? elements[0] ?? null;
}

/**
 * The document that a page's HTML describes, of its own, which runs and loads nothing.
 *
 * @param html the page, or its body alone
 * @param document the page, whose parser reads it
 */
export function parsePage(html: string, document: Document): Document {
	const page = document.implementation.createHTMLDocument('');
	page.documentElement.innerHTML = trustedHtml(document, html);
	return page;
}

/**
 * Whether an update replaces its element whole instead of morphing it (#852): as the update's element says with
 * data-bails-replace, `1` or `0`, else as the page does.
 *
 * @param next the update's element
 * @param byDefault whether the page's updates replace
 */
export function replaces(next: Element, byDefault: boolean): boolean {
	const value = next.getAttribute(REPLACE_ATTRIBUTE);
	return value === '1' || (value !== '0' && byDefault);
}

/**
 * Makes an element of the page into another one, which is taken from where it is: morphed, or replaced whole.
 *
 * @param target the element of the page
 * @param next what it becomes
 * @param cx the client
 * @param whole whether `next` takes the place of `target` whole (#852)
 */
export function morph(target: Element, next: Element, cx: MorphContext, whole = false): void {
	if (whole) {
		replace(target, next, cx);
	} else {
		morphNode(target, next, cx, false);
	}
}

/**
 * Remembers the `open` the server wrote of the <details> and <dialog> in `root` that are not known yet: the page's
 * markup, before the user opens one, or an element an update put in.
 *
 * @param root the page, or an element put into it
 */
export function remember(root: ParentNode): void {
	const elements = Array.from(root.querySelectorAll(OPENABLE));
	if (root instanceof Element && isOpenable(root)) {
		elements.push(root);
	}
	for (const element of elements) {
		if (!written.has(element)) {
			written.set(element, element.hasAttribute('open'));
		}
	}
}

function isOpenable(element: Element): boolean {
	return element.namespaceURI === HTML_NAMESPACE && (element.localName === 'details' || element.localName === 'dialog');
}

/**
 * An update that writes the `open` the server last wrote leaves the element as the page has it; one that writes
 * another opens or closes it. A dialog is opened with `show()` and closed with `close()`, so a modal one never stays
 * modal and hidden.
 */
function morphOpen(element: Element, next: Element): void {
	const open = next.hasAttribute('open');
	const before = written.get(element);
	written.set(element, open);
	if (before === open || element.hasAttribute('open') === open) {
		return;
	}
	if (element.localName === 'dialog') {
		const dialog = element as HTMLDialogElement;
		if (open) {
			dialog.show();
		} else {
			dialog.close();
		}
	} else if (open) {
		element.setAttribute('open', '');
	} else {
		element.removeAttribute('open');
	}
}

function morphNode(from: ChildNode, to: ChildNode, cx: MorphContext, byPlace: boolean): void {
	if (from.nodeType !== to.nodeType) {
		replace(from, to, cx);
		return;
	}
	if (from.nodeType !== ELEMENT_NODE) {
		if (from.nodeValue !== to.nodeValue) {
			from.nodeValue = to.nodeValue;
		}
		return;
	}
	const element = from as Element;
	const next = to as Element;
	if (!sameTag(element, next) || next.getAttribute(REPLACE_ATTRIBUTE) === '1') {
		replace(element, next, cx);
		return;
	}
	const version = element.getAttribute(WIDGET_ATTRIBUTE);
	const nextVersion = next.getAttribute(WIDGET_ATTRIBUTE);
	if (version !== null || nextVersion !== null) {
		if (version !== nextVersion) {
			replace(element, next, cx);
		} else {
			element.dispatchEvent(new CustomEvent(WIDGET_KEPT_EVENT, { detail: next, bubbles: true }));
		}
		return;
	}
	morphElement(element, next, cx, byPlace);
}

function morphElement(from: Element, to: Element, cx: MorphContext, byPlace: boolean): void {
	if (isControl(from) && from.getAttribute('name') !== to.getAttribute('name')) {
		// What the user gave another field is never sent under this one's name (#857).
		if (byPlace) {
			cx.renamed(from);
		}
		cx = { ...cx, keeps: () => false };
	}
	const openable = isOpenable(from);
	syncAttributes(from, to, openable);
	if (openable) {
		morphOpen(from, to);
	}
	const tag = from.namespaceURI === HTML_NAMESPACE ? from.localName : '';
	if (tag === 'template') {
		if (from.innerHTML !== to.innerHTML) {
			(from as HTMLTemplateElement).content.replaceChildren((to as HTMLTemplateElement).content);
		}
	} else if (tag === 'textarea') {
		morphTextArea(from as HTMLTextAreaElement, to as HTMLTextAreaElement, cx);
	} else if (tag === 'select') {
		morphSelect(from as HTMLSelectElement, to, cx);
	} else if ((from as HTMLElement).isContentEditable === true && from.ownerDocument.activeElement === from) {
		// What the user is typing into is theirs: only the attributes change.
	} else {
		morphChildren(from, to, cx);
		if (tag === 'input') {
			morphInput(from as HTMLInputElement, cx);
		}
	}
}

function syncAttributes(from: Element, to: Element, openable: boolean): void {
	for (const attribute of Array.from(from.attributes)) {
		const keeps = isNonce(attribute) || holdsFocus(from, attribute) || (openable && isOpen(attribute));
		if (!keeps && !to.hasAttributeNS(attribute.namespaceURI, attribute.localName)) {
			from.removeAttributeNS(attribute.namespaceURI, attribute.localName);
		}
	}
	for (const attribute of Array.from(to.attributes)) {
		if (!isNonce(attribute) && !(openable && isOpen(attribute)) && from.getAttributeNS(attribute.namespaceURI, attribute.localName) !== attribute.value) {
			const value = trustedAttribute(from, attribute);
			if (value === null) {
				continue;
			}
			// An attribute without a namespace by its name: one with a colon, as development's `bails:path`, is no
			// prefix there, which `setAttributeNS` would refuse.
			if (attribute.namespaceURI === null) {
				from.setAttribute(attribute.name, value);
			} else {
				from.setAttributeNS(attribute.namespaceURI, attribute.name, value);
			}
		}
	}
}

function isOpen(attribute: Attr): boolean {
	return attribute.namespaceURI === null && attribute.localName === 'open';
}

/** Whether `attribute` is what lets a script's focus stay on `element` (#572), which an update that has none keeps. */
function holdsFocus(element: Element, attribute: Attr): boolean {
	return attribute.name === 'tabindex' && attribute.value === '-1' && element.ownerDocument.activeElement === element;
}

/**
 * Whether `attribute` is a nonce (#183), which the page's element keeps: the page's, whose value the browser hid, not
 * an update's, which carries none.
 */
function isNonce(attribute: Attr): boolean {
	return attribute.namespaceURI === null && attribute.localName === 'nonce';
}

/** The attributes are the update's now; the value and the checkedness follow them unless the user's are kept. */
function morphInput(input: HTMLInputElement, cx: MorphContext): void {
	if (input.type === 'file' || cx.keeps(input)) {
		return;
	}
	if (input.type === 'checkbox' || input.type === 'radio') {
		input.checked = input.defaultChecked;
	} else if (input.value !== input.defaultValue) {
		input.value = input.defaultValue;
	}
}

function morphTextArea(area: HTMLTextAreaElement, to: HTMLTextAreaElement, cx: MorphContext): void {
	const text = to.defaultValue;
	if (area.defaultValue !== text) {
		area.defaultValue = text;
	}
	if (!cx.keeps(area) && area.value !== text) {
		area.value = text;
	}
}

function morphSelect(select: HTMLSelectElement, to: Element, cx: MorphContext): void {
	const kept = cx.keeps(select) ? Array.from(select.selectedOptions, (option) => option.value) : null;
	morphChildren(select, to, cx);
	for (const option of Array.from(select.options)) {
		option.selected = kept === null ? option.defaultSelected : kept.includes(option.value);
	}
	if (kept === null && !select.multiple && select.size <= 1 && select.selectedIndex < 0) {
		const first = Array.from(select.options).find((option) => !option.disabled);
		if (first) {
			first.selected = true;
		}
	}
}

/**
 * The children of `from` become those of `to`. A child with an id takes the old child with that id, wherever it is; a
 * child without one takes the old child in its place when that has the same tag and no id. Old children with an id
 * that the new ones do not have are taken out as the walk reaches them, so they do not stand in the way.
 */
function morphChildren(from: Element, to: Element, cx: MorphContext): void {
	const wanted = new Set<string>();
	for (const child of Array.from(to.children)) {
		if (child.id) {
			wanted.add(child.id);
		}
	}
	const byId = new Map<string, Element>();
	for (const child of Array.from(from.children)) {
		if (child.id && wanted.has(child.id) && !byId.has(child.id)) {
			byId.set(child.id, child);
		}
	}

	let cursor = from.firstChild;
	let next = to.firstChild;
	while (next) {
		const following: ChildNode | null = next.nextSibling;
		while (cursor && hasId(cursor) && byId.get((cursor as Element).id) !== cursor) {
			const gone: ChildNode = cursor;
			cursor = cursor.nextSibling;
			remove(gone, cx);
		}

		let match: ChildNode | null = null;
		if (hasId(next)) {
			const id = (next as Element).id;
			match = byId.get(id) ?? null;
			byId.delete(id);
		} else if (cursor && sameKind(cursor, next)) {
			match = cursor;
		}

		if (match === null) {
			from.insertBefore(next, cursor);
			if (next.nodeType === ELEMENT_NODE) {
				remember(next as Element);
				cx.added(next as Element);
			}
		} else {
			if (match === cursor) {
				cursor = cursor.nextSibling;
			} else {
				move(from, match, cursor);
			}
			morphNode(match, next, cx, !hasId(next));
		}
		next = following;
	}

	while (cursor) {
		const gone: ChildNode = cursor;
		cursor = cursor.nextSibling;
		remove(gone, cx);
	}
}

function isControl(element: Element): boolean {
	return element.namespaceURI === HTML_NAMESPACE && ['input', 'select', 'textarea'].includes(element.localName);
}

type Mover = { moveBefore?(node: Node, child: Node | null): void };

/** Moves `node` before `child` with `moveBefore`, which keeps its frames, scroll, focus and animations, where it can. */
function move(parent: Node, node: ChildNode, child: Node | null): void {
	const mover = parent as Node & Mover;
	if (typeof mover.moveBefore === 'function') {
		try {
			mover.moveBefore(node, child);
			return;
		} catch {
			// moveBefore refuses some moves (a node from another document, or across a shadow root): insert it then.
		}
	}
	parent.insertBefore(node, child);
}

function hasId(node: Node): boolean {
	return node.nodeType === ELEMENT_NODE && (node as Element).id !== '';
}

/** Whether an old node without an id can become a new one without an id. */
function sameKind(old: ChildNode, next: ChildNode): boolean {
	if (old.nodeType !== next.nodeType) {
		return false;
	}
	return old.nodeType !== ELEMENT_NODE || (!hasId(old) && sameTag(old as Element, next as Element));
}

function sameTag(a: Element, b: Element): boolean {
	return a.localName === b.localName && a.namespaceURI === b.namespaceURI;
}

function replace(from: ChildNode, to: ChildNode, cx: MorphContext): void {
	if (from.nodeType === ELEMENT_NODE) {
		cx.removing(from as Element);
	}
	from.replaceWith(to);
	if (to.nodeType === ELEMENT_NODE) {
		remember(to as Element);
		cx.added(to as Element);
	}
}

function remove(node: ChildNode, cx: MorphContext): void {
	if (node.nodeType === ELEMENT_NODE) {
		cx.removing(node as Element);
	}
	node.remove();
}
