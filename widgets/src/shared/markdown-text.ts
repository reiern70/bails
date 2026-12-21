/*
 * What the preview of Markdown reads of a text beside its grammar (#1237): the escapes and entities of addresses and
 * titles, the comments left out, whether a list is loose, and the addresses of links and pictures it follows.
 */

/** The characters of the named entities a preview writes as they are meant. */
const ENTITIES = new Map([
	['amp', '&'],
	['lt', '<'],
	['gt', '>'],
	['quot', '"'],
	['apos', "'"],
	['nbsp', '\u00a0'],
	['copy', '©'],
	['reg', '®'],
	['trade', '™'],
	['hellip', '…'],
	['mdash', '—'],
	['ndash', '–'],
	['laquo', '«'],
	['raquo', '»'],
	['euro', '€'],
	['middot', '·'],
	['times', '×'],
	['larr', '←'],
	['rarr', '→']
]);

const ENTITY = /&(?:#x[0-9a-f]+|#\d+|\w+);/gi;

const ESCAPE_OR_ENTITY = /\\([!-/:-@[-`{-~])|&(?:#x[0-9a-f]+|#\d+|\w+);/gi;

const COMMENT = /<!--[\s\S]*?(?:-->|$)/g;

/** The addresses of links: of the application, or web and mail ones. */
const LINK_SCHEME = /^(?:https?|mailto):/i;

/** A scheme at the start of an address. */
const SCHEME = /^[a-z][a-z0-9+.-]*:/i;

/** The pictures of data: addresses a preview shows. */
const DATA_IMAGE = /^data:image\/(?:png|gif|jpeg|webp);base64,[a-z0-9+/=\s]*$/i;

/** The node of a syntax tree, as far as a list needs it. */
interface ListNode {
	name: string;
	from: number;
	to: number;
	parent: ListNode | null;
	firstChild: ListNode | null;
	lastChild: ListNode | null;
	nextSibling: ListNode | null;
	prevSibling: ListNode | null;
}

/** The character an entity stands for, else the entity as it is written. */
export function entity(written: string): string {
	const name = written.slice(1, -1);
	if (name.startsWith('#')) {
		const code = /^#x/i.test(name) ? Number.parseInt(name.slice(2), 16) : Number.parseInt(name.slice(1), 10);
		return Number.isInteger(code) && code > 0 && code <= 0x10ffff && (code < 0xd800 || code > 0xdfff)
			? String.fromCodePoint(code)
			: '\ufffd';
	}
	return ENTITIES.get(name) ?? written;
}

/** `text` with its entities as what they stand for. */
export function withoutEntities(text: string): string {
	return text.replace(ENTITY, entity);
}

/** `text` with its escapes and entities as what they stand for. */
export function unescaped(text: string): string {
	return text.replace(ESCAPE_OR_ENTITY, (written, escaped: string | undefined) => escaped ?? entity(written));
}

export function withoutComments(html: string): string {
	return html.replace(COMMENT, '');
}

export function hasScheme(address: string): boolean {
	return SCHEME.test(address);
}

/** The address of a link, or none for one the preview does not follow. */
export function linkAddress(raw: string): string | null {
	const address = raw.replace(/[\u0000-\u001f\u007f]/g, '').trim();
	if (address === '' || address.startsWith('//')) {
		return null;
	}
	return !SCHEME.test(address) || LINK_SCHEME.test(address) ? address : null;
}

/** The address of a picture, read against `base`: of data, or of the origin `site`, of any for none; none for another. */
export function imageAddress(raw: string, base: string, site: string | null): string | null {
	const address = raw.trim();
	if (DATA_IMAGE.test(address)) {
		return address;
	}
	if (address === '') {
		return null;
	}
	try {
		const url = new URL(address, base);
		return /^https?:$/.test(url.protocol) && (site === null || url.origin === site) ? url.href : null;
	} catch {
		return null;
	}
}

function isMark(node: ListNode): boolean {
	return node.name === 'ListMark' || node.name === 'QuoteMark';
}

/** Where the last block in `node` ends, without the marks of the quotes around it that follow. */
function endOf(node: ListNode): number {
	if (/^(?:BulletList|OrderedList|ListItem)$/.test(node.name)) {
		for (let child = node.lastChild; child; child = child.prevSibling) {
			if (!isMark(child)) {
				return endOf(child);
			}
		}
	}
	return node.to;
}

/** Whether a list is loose: an empty line between its items, or between the blocks of one of them. */
export function isLoose(list: ListNode, text: string): boolean {
	let quotes = 0;
	for (let around = list.parent; around; around = around.parent) {
		quotes += around.name === 'Blockquote' ? 1 : 0;
	}
	const empty = new RegExp(`\\n[ \\t\\r]*(?:>[ \\t\\r]*){0,${quotes}}\\n`);
	const parted = (parent: ListNode): boolean => {
		let end = -1;
		for (let child = parent.firstChild; child; child = child.nextSibling) {
			if (isMark(child)) {
				continue;
			}
			if (end >= 0 && empty.test(text.slice(end, child.from))) {
				return true;
			}
			end = endOf(child);
		}
		return false;
	};
	if (parted(list)) {
		return true;
	}
	for (let item = list.firstChild; item; item = item.nextSibling) {
		if (item.name === 'ListItem' && parted(item)) {
			return true;
		}
	}
	return false;
}
