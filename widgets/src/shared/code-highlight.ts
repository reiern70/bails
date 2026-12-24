/*
 * The colors of a block of code in a language (#558): a small lexer of each language the rich text editor highlights,
 * which cuts the text into pieces, each with the class of the code editor's colors, tok-keyword and so on, or none.
 * The server's view of a saved text cuts it the same way (antilia-widgets' rich_text::highlight), both checked by the
 * fixture widgets/test/contracts/code-highlight.json.
 */

/** The languages highlighted, as the class of a block of code names them. */
export const HIGHLIGHTED = ['java', 'javascript', 'typescript', 'json', 'markdown'];

/** A piece of the text: its class, `''` for none, and its text. */
export type Piece = [string, string];

const JAVA_KEYWORDS = new Set(
	'abstract assert boolean break byte case catch char class const continue default do double else enum extends final finally float for goto if implements import instanceof int interface long native new package permits private protected public record return sealed short static strictfp super switch synchronized this throw throws transient try var void volatile while yield'.split(
		' '
	)
);

const JAVASCRIPT_KEYWORDS = 'async await break case catch class const continue debugger default delete do else export extends finally for function if import in instanceof let new return static super switch this throw try typeof var void while with yield';

const JS_KEYWORDS = new Set(JAVASCRIPT_KEYWORDS.split(' '));

const TS_KEYWORDS = new Set(
	`${JAVASCRIPT_KEYWORDS} abstract any as asserts bigint boolean declare enum implements infer interface is keyof module namespace never number object override private protected public readonly satisfies string symbol type unique unknown`.split(
		' '
	)
);

const OPERATORS = '+-*/%=<>!&|^~?:';

function digit(char: string): boolean {
	return char >= '0' && char <= '9';
}

function letter(char: string): boolean {
	return (char >= 'a' && char <= 'z') || (char >= 'A' && char <= 'Z');
}

/** A character an identifier starts with: a letter, `_`, `$` or any character past ASCII. */
function identifierStart(char: string): boolean {
	return letter(char) || char === '_' || char === '$' || char.charCodeAt(0) > 0x7f;
}

function identifierPart(char: string): boolean {
	return identifierStart(char) || digit(char);
}

/** The pieces, those next to each other of one class joined. */
class Pieces {
	readonly list: Piece[] = [];

	push(kind: string, text: string): void {
		if (text === '') {
			return;
		}
		const last = this.list[this.list.length - 1];
		if (last && last[0] === kind) {
			last[1] += text;
		} else {
			this.list.push([kind, text]);
		}
	}
}

/** Where a string quoted by `quote` from `from` ends: past its closing quote, the end of its line unless `lines`, or the end. */
function stringEnd(text: string, from: number, quote: string, lines: boolean): number {
	let at = from + 1;
	while (at < text.length) {
		const char = text[at];
		if (char === '\\') {
			at += 2;
		} else if (char === quote) {
			return at + 1;
		} else if (char === '\n' && !lines) {
			return at;
		} else {
			at++;
		}
	}
	return text.length;
}

function lineEnd(text: string, from: number): number {
	const at = text.indexOf('\n', from);
	return at < 0 ? text.length : at;
}

/** Java, JavaScript or TypeScript: comments, strings, numbers, keywords, literals, types, annotations and operators. */
function cLike(text: string, language: string): Piece[] {
	const keywords = language === 'java' ? JAVA_KEYWORDS : language === 'typescript' ? TS_KEYWORDS : JS_KEYWORDS;
	const pieces = new Pieces();
	let at = 0;
	while (at < text.length) {
		const char = text[at];
		const next = text[at + 1] ?? '';
		let end = at + 1;
		let kind = '';
		if (char === '/' && next === '/') {
			end = lineEnd(text, at);
			kind = 'tok-comment';
		} else if (char === '/' && next === '*') {
			const close = text.indexOf('*/', at + 2);
			end = close < 0 ? text.length : close + 2;
			kind = 'tok-comment';
		} else if (char === '"' || char === "'" || (char === '`' && language !== 'java')) {
			end = stringEnd(text, at, char, char === '`');
			kind = 'tok-string';
		} else if (digit(char) || (char === '.' && digit(next))) {
			while (end < text.length && (identifierPart(text[end]) || text[end] === '.')) {
				end++;
			}
			kind = 'tok-number';
		} else if (char === '@' && language === 'java' && identifierStart(next)) {
			end = at + 2;
			while (end < text.length && (identifierPart(text[end]) || text[end] === '.')) {
				end++;
			}
			kind = 'tok-meta';
		} else if (identifierStart(char)) {
			while (end < text.length && identifierPart(text[end])) {
				end++;
			}
			const word = text.slice(at, end);
			if (keywords.has(word)) {
				kind = 'tok-keyword';
			} else if (word === 'true' || word === 'false') {
				kind = 'tok-bool';
			} else if (word === 'null' || (word === 'undefined' && language !== 'java')) {
				kind = 'tok-atom';
			} else if (char >= 'A' && char <= 'Z') {
				kind = 'tok-typeName';
			}
		} else if (OPERATORS.includes(char)) {
			while (end < text.length && OPERATORS.includes(text[end]) && !(text[end] === '/' && (text[end + 1] === '/' || text[end + 1] === '*'))) {
				end++;
			}
			kind = 'tok-operator';
		}
		pieces.push(kind, text.slice(at, end));
		at = end;
	}
	return pieces.list;
}

function space(char: string): boolean {
	return char === ' ' || char === '\t' || char === '\n' || char === '\r';
}

/** JSON: the names of the members, strings, numbers and literals. */
function json(text: string): Piece[] {
	const pieces = new Pieces();
	let at = 0;
	while (at < text.length) {
		const char = text[at];
		let end = at + 1;
		let kind = '';
		if (char === '"') {
			end = stringEnd(text, at, '"', false);
			let after = end;
			while (after < text.length && space(text[after])) {
				after++;
			}
			kind = text[after] === ':' ? 'tok-propertyName' : 'tok-string';
		} else if (digit(char) || (char === '-' && digit(text[at + 1] ?? ''))) {
			while (end < text.length && (digit(text[end]) || '.eE+-'.includes(text[end]))) {
				end++;
			}
			kind = 'tok-number';
		} else if (letter(char)) {
			while (end < text.length && letter(text[end])) {
				end++;
			}
			const word = text.slice(at, end);
			kind = word === 'true' || word === 'false' ? 'tok-bool' : word === 'null' ? 'tok-atom' : '';
		}
		pieces.push(kind, text.slice(at, end));
		at = end;
	}
	return pieces.list;
}

/** Where a span of Markdown opened by `mark` at `from` closes, past its mark, on its line; -1 if it does not. */
function closing(line: string, from: number, mark: string): number {
	if (from + mark.length >= line.length || space(line[from + mark.length])) {
		return -1;
	}
	const at = line.indexOf(mark, from + mark.length + 1);
	return at < 0 ? -1 : at + mark.length;
}

/**
 * A search for `needle` in `line`, read from its start to its end: where it is next found from a place on, never before
 * that of the last call; -1 if nowhere. Each part of the line is searched once, however often it is asked.
 */
function nextOf(line: string, needle: string): (from: number) => number {
	let found: number | null = null;
	return (from) => {
		if (found === null || (found >= 0 && found < from)) {
			found = line.indexOf(needle, from);
		}
		return found;
	};
}

/** A line of Markdown out of a fence: code, strong and emphasized text, and links. */
function inline(line: string, pieces: Pieces): void {
	const labelFrom = nextOf(line, '](');
	const targetFrom = nextOf(line, ')');
	let at = 0;
	while (at < line.length) {
		const char = line[at];
		let end = -1;
		let kind = '';
		if (char === '`') {
			end = closing(line, at, '`');
			kind = 'tok-string';
		} else if ((char === '*' || char === '_') && line[at + 1] === char) {
			end = closing(line, at, char + char);
			kind = 'tok-strong';
		} else if (char === '*' || char === '_') {
			end = closing(line, at, char);
			kind = 'tok-emphasis';
		} else if (char === '[') {
			const label = labelFrom(at + 1);
			const target = label < 0 ? -1 : targetFrom(label + 2);
			end = target < 0 ? -1 : target + 1;
			kind = 'tok-string2';
		}
		if (end < 0) {
			pieces.push('', char);
			at++;
		} else {
			pieces.push(kind, line.slice(at, end));
			at = end;
		}
	}
}

/** Markdown, line by line: headings, fenced code, the marks of lists and quotes, and the text's spans. */
function markdown(text: string): Piece[] {
	const pieces = new Pieces();
	let fence: string | null = null;
	for (const [index, line] of text.split('\n').entries()) {
		if (index > 0) {
			pieces.push(fence === null ? '' : 'tok-meta', '\n');
		}
		const trimmed = line.trimStart();
		const opens = /^(`{3,}|~{3,})/.exec(trimmed)?.[1] ?? null;
		if (fence !== null) {
			pieces.push('tok-meta', line);
			if (opens !== null && opens[0] === fence[0] && opens.length >= fence.length && trimmed.trim() === opens) {
				fence = null;
			}
			continue;
		}
		if (opens !== null) {
			fence = opens;
			pieces.push('tok-meta', line);
			continue;
		}
		if (/^ {0,3}#{1,6}(?:[ \t]|$)/.test(line)) {
			pieces.push('tok-heading', line);
			continue;
		}
		const mark = /^ {0,3}(?:[-*+]|\d{1,9}[.)]|>)(?=[ \t]|$)/.exec(line)?.[0] ?? '';
		pieces.push('tok-keyword', mark);
		inline(line.slice(mark.length), pieces);
	}
	return pieces.list;
}

/** The pieces of `text` in `language`, one piece of no class if the language is not highlighted. */
export function highlight(language: string, text: string): Piece[] {
	switch (language) {
		case 'java':
		case 'javascript':
		case 'typescript':
			return cLike(text, language);
		case 'json':
			return json(text);
		case 'markdown':
			return markdown(text);
		default:
			return text === '' ? [] : [['', text]];
	}
}
