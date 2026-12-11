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

/** The HTML pasted, without the `style` and the `on…` attributes of its tags. */
export function withoutInlineAttributes(html: string): string {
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
