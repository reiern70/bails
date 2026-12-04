/*
 * A small minifier for the client's own code, without dependencies: it takes out the comments and the white space
 * that JavaScript does not need, and renames nothing. A line break stays where taking it out could change how the
 * code reads (automatic semicolon insertion), so the result means what the source means.
 */

const WORD = /[\w$\u0080-\uffff]/;
const PUNCTUATORS = [
	'>>>=', '...', '===', '!==', '**=', '<<=', '>>=', '>>>', '&&=', '||=', '??=',
	'=>', '==', '!=', '<=', '>=', '&&', '||', '??', '?.', '++', '--', '+=', '-=', '*=', '/=', '%=', '&=', '|=', '^=',
	'**', '<<', '>>'
];
/** The words after which a slash starts a regular expression, not a division. */
const BEFORE_REGEX = new Set([
	'return', 'typeof', 'instanceof', 'in', 'of', 'new', 'delete', 'void', 'throw', 'case', 'do', 'else', 'yield',
	'await'
]);
/** After these a line break never ends a statement, so it can go. */
const OPEN_AFTER = new Set([
	';', '{', '(', '[', ',', ':', '?', '=', '=>', '.', '?.', '!', '~', '&&', '||', '??', '+', '-', '*', '/', '%',
	'**', '<', '>', '<=', '>=', '==', '===', '!=', '!==', '&', '|', '^', '<<', '>>', '>>>', '+=', '-=', '*=', '/=',
	'%=', '**=', '&=', '|=', '^=', '<<=', '>>=', '>>>=', '&&=', '||=', '??=', '...'
]);
/** Before these a line break never ends a statement, so it can go. */
const CLOSE_BEFORE = new Set([')', ']', '}', ',', ';', '.']);

/**
 * @param {string} source JavaScript
 * @returns {string} the same program, smaller
 */
export function minify(source) {
	let out = '';
	let previous = null;
	for (const token of tokenize(source)) {
		if (previous) {
			out += separator(previous, token);
		}
		out += token.text;
		previous = token;
	}
	return out;
}

function separator(previous, next) {
	if (next.newline && !OPEN_AFTER.has(previous.punctuator) && !CLOSE_BEFORE.has(next.punctuator)) {
		return '\n';
	}
	const last = previous.text[previous.text.length - 1];
	const first = next.text[0];
	const space =
		(WORD.test(last) && WORD.test(first)) ||
		(last === '+' && first === '+') ||
		(last === '-' && first === '-') ||
		(last === '/' && (first === '/' || first === '*')) ||
		(last === '<' && first === '!') ||
		(previous.kind === 'word' && /^\d/.test(previous.text) && first === '.');
	return space ? ' ' : '';
}

/**
 * The tokens of a program: words (names, keywords and numbers), strings, template literals (whole, their expressions
 * as written), regular expressions and punctuators; each knows whether a line break came before it.
 */
function tokenize(source) {
	const tokens = [];
	let i = 0;
	let newline = false;
	const push = (kind, start, punctuator) => {
		tokens.push({ kind, text: source.slice(start, i), newline, punctuator: punctuator ?? null });
		newline = false;
	};
	while (i < source.length) {
		const c = source[i];
		const start = i;
		if (c === '\n' || c === '\r' || c === '\u2028' || c === '\u2029') {
			newline = true;
			i++;
		} else if (/\s/.test(c)) {
			i++;
		} else if (source.startsWith('//', i)) {
			while (i < source.length && source[i] !== '\n') {
				i++;
			}
		} else if (source.startsWith('/*', i)) {
			const end = source.indexOf('*/', i + 2);
			if (end < 0) {
				throw new SyntaxError(`an unclosed comment at ${i}`);
			}
			if (/[\n\r\u2028\u2029]/.test(source.slice(i, end))) {
				newline = true;
			}
			i = end + 2;
		} else if (c === '"' || c === "'") {
			i = skipString(source, i);
			push('string', start);
		} else if (c === '`') {
			i = skipTemplate(source, i);
			push('template', start);
		} else if (/\d/.test(c) || (c === '.' && /\d/.test(source[i + 1] ?? ''))) {
			i = skipNumber(source, i);
			push('word', start);
		} else if (WORD.test(c)) {
			while (i < source.length && WORD.test(source[i])) {
				i++;
			}
			push('word', start);
		} else if (c === '/' && regexAllowed(tokens[tokens.length - 1])) {
			i = skipRegex(source, i);
			push('regex', start);
		} else {
			const punctuator = PUNCTUATORS.find((p) => source.startsWith(p, i)) ?? c;
			i += punctuator.length;
			push('punctuator', start, punctuator);
		}
	}
	return tokens;
}

function regexAllowed(previous) {
	if (!previous) {
		return true;
	}
	if (previous.kind === 'word') {
		return BEFORE_REGEX.has(previous.text);
	}
	return previous.kind === 'punctuator' && ![')', ']', '}'].includes(previous.punctuator);
}

function skipString(source, i) {
	const quote = source[i++];
	while (i < source.length && source[i] !== quote) {
		if (source[i] === '\n') {
			throw new SyntaxError(`an unclosed string at ${i}`);
		}
		i += source[i] === '\\' ? 2 : 1;
	}
	if (i >= source.length) {
		throw new SyntaxError('an unclosed string');
	}
	return i + 1;
}

/** Skips a template literal, with the expressions in it, which may hold strings, braces and templates of their own. */
function skipTemplate(source, i) {
	i++;
	while (i < source.length) {
		const c = source[i];
		if (c === '\\') {
			i += 2;
		} else if (c === '`') {
			return i + 1;
		} else if (source.startsWith('${', i)) {
			i = skipExpression(source, i + 2);
		} else {
			i++;
		}
	}
	throw new SyntaxError('an unclosed template literal');
}

function skipExpression(source, i) {
	let depth = 0;
	while (i < source.length) {
		const c = source[i];
		if (c === '"' || c === "'") {
			i = skipString(source, i);
		} else if (c === '`') {
			i = skipTemplate(source, i);
		} else if (c === '{') {
			depth++;
			i++;
		} else if (c === '}') {
			if (depth === 0) {
				return i + 1;
			}
			depth--;
			i++;
		} else {
			i++;
		}
	}
	throw new SyntaxError('an unclosed expression in a template literal');
}

function skipNumber(source, start) {
	const hex = /^0[xX]/.test(source.slice(start, start + 2));
	let i = start;
	while (i < source.length) {
		const c = source[i];
		if (/[\w.]/.test(c)) {
			i++;
		} else if ((c === '+' || c === '-') && !hex && /[eE]/.test(source[i - 1])) {
			i++;
		} else {
			break;
		}
	}
	return i;
}

function skipRegex(source, i) {
	i++;
	let inClass = false;
	while (i < source.length) {
		const c = source[i];
		if (c === '\n') {
			throw new SyntaxError(`an unclosed regular expression at ${i}`);
		}
		if (c === '\\') {
			i += 2;
			continue;
		}
		if (c === '[') {
			inClass = true;
		} else if (c === ']') {
			inClass = false;
		} else if (c === '/' && !inClass) {
			i++;
			while (i < source.length && /[a-z]/.test(source[i])) {
				i++;
			}
			return i;
		}
		i++;
	}
	throw new SyntaxError('an unclosed regular expression');
}
