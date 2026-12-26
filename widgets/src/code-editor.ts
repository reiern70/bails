/*
 * The code editors of antilia-widgets in the browser (#421): CodeMirror 6 in place of each editor's <textarea>, which
 * keeps the text for its form, and the text and the view sent to the server as the user works; whether the text has
 * changes not saved, as data-modified on the editor's element, and the errors the server found in it. And the previews
 * of Markdown, the text of an editor or the server's as a page shows it, never parsing HTML.
 */

import {
	bracketMatching,
	bracketMatchingHandle,
	classHighlighter,
	closeBrackets,
	closeBracketsKeymap,
	Compartment,
	completeFromList,
	ContextTracker,
	continuedIndent,
	crosshairCursor,
	defaultKeymap,
	defineLanguageFacet,
	delimitedIndent,
	drawSelection,
	dropCursor,
	EditorSelection,
	EditorState,
	EditorView,
	ExternalTokenizer,
	flatIndent,
	foldGutter,
	foldInside,
	foldKeymap,
	foldNodeProp,
	foldService,
	highlightActiveLine,
	highlightActiveLineGutter,
	highlightSelectionMatches,
	highlightSpecialChars,
	HighlightStyle,
	highlightTree,
	history,
	historyKeymap,
	ifNotIn,
	indentNodeProp,
	indentOnInput,
	indentService,
	indentUnit,
	indentWithTab,
	IterMode,
	java,
	javascript,
	json,
	keymap,
	Language,
	LanguageDescription,
	LanguageSupport,
	lineNumbers,
	LocalTokenGroup,
	LRLanguage,
	LRParser,
	markdown,
	markdownLanguage,
	NodeProp,
	NodeWeakMap,
	parseMixed,
	placeholder,
	rectangularSelection,
	search,
	searchKeymap,
	setDiagnostics,
	showPanel,
	snippetCompletion,
	StreamLanguage,
	styleTags,
	sublanguageProp,
	syntaxHighlighting,
	syntaxTree,
	tags
} from 'codemirror';
import { announce, type Sends, sendsOf, tellChange } from './shared/editor-sends.ts';
import { type KeptScroll, keepScroll } from './shared/kept-scroll.ts';
import {
	entity,
	hasScheme,
	imageAddress,
	isLoose,
	linkAddress,
	unescaped,
	withoutComments,
	withoutEntities
} from './shared/markdown-text.ts';
import { onLeave, onTextHeard } from './shared/leaving.ts';
import { type Block, stepTop } from './shared/preview-step.ts';
import { onDiscard, onWritten } from './shared/restored.ts';
import type { Diagnostic, Parser, SyntaxNode } from 'codemirror';

declare global {
	interface Window {
		/** The grammars of the page's own, by name in lower case, each a PageGrammar or `{ language, otherNames }`. */
		antiliaCodeLanguages?: Map<string, PageGrammar | NamedGrammar>;
	}
}

/** What a grammar of the page's own is made of: CodeMirror's classes, which its ready grammars import too. */
const KIT = Object.freeze({
	bracketMatchingHandle,
	completeFromList,
	ContextTracker,
	continuedIndent,
	defineLanguageFacet,
	delimitedIndent,
	EditorSelection,
	EditorState,
	EditorView,
	ExternalTokenizer,
	flatIndent,
	foldInside,
	foldNodeProp,
	foldService,
	HighlightStyle,
	ifNotIn,
	indentNodeProp,
	indentService,
	indentUnit,
	IterMode,
	keymap,
	Language,
	LanguageDescription,
	LanguageSupport,
	LocalTokenGroup,
	LRLanguage,
	LRParser,
	NodeProp,
	NodeWeakMap,
	parseMixed,
	snippetCompletion,
	StreamLanguage,
	styleTags,
	sublanguageProp,
	syntaxHighlighting,
	syntaxTree,
	tags
});

/** A stream parser of CodeMirror's, `{ token(stream, state) }`, or an extension made of the kit. */
type Grammar = object;

/** A grammar, or the function that makes it of the kit, maybe loading it first, as an editor or a text first needs it. */
type PageGrammar = Grammar | ((kit: typeof KIT) => Grammar | Promise<Grammar>);

/** A grammar with the other names of its language, as fenced code and the editors name it. */
interface NamedGrammar {
	language: PageGrammar;
	otherNames: readonly string[];
}

/** An editor's element, its options as JSON. */
const HOST = '[data-antilia-code-editor]';

/** The class of an editor CodeMirror draws. */
const DRAWN = 'antilia-code-editor';

/** The event a page's script dispatches on the document once it added a grammar to window.antiliaCodeLanguages. */
const LANGUAGES_ADDED = 'antilia-code-languages';

/** A grammar's name. */
const LANGUAGE_PATTERN = /^[a-z][a-z0-9-]{0,31}$/;

/** How long the editor waits for the user to stop before it sends what changed, in milliseconds. */
const WAIT = 400;

/** The most ranges of a selection the server takes. */
const MOST_RANGES = 100;

/** The most pixels of a scroll the server takes. */
const MOST_SCROLL = 10_000_000;

/** The attribute of an editor's key, the markup id of its path, which the server's calls and the previews name. */
const KEY_ATTRIBUTE = 'data-antilia-code-key';

/** The attribute of the text last saved, which the server writes while the text differs from it. */
const SAVED_ATTRIBUTE = 'data-antilia-code-saved';

/** The attribute of whether the text has changes not saved, which the tabs read. */
const MODIFIED_ATTRIBUTE = 'data-modified';

/**
 * The attribute of the errors the server found in the text, as JSON: `[[from, to, message], …]`, `from` and `to` null
 * for one about the whole text.
 */
const ERRORS_ATTRIBUTE = 'data-antilia-code-errors';

/** The function the server calls once it saved an editor's text: `(id, text)`. */
const SAVED_CALL = 'antilia-code-editor-saved';

/** The attribute of an editor whose form refused its text: the errors of the markup say why. */
const REFUSED_ATTRIBUTE = 'data-antilia-code-refused';

/** The event of an editor an update leaves as it is, with the element the update brings. */
const KEPT_EVENT = 'bails:widget-kept';

/** The function the server calls with the errors it found in an editor's text: `(id, [[from, to, message], …])`. */
const ERRORS_CALL = 'antilia-code-editor-errors';

/** The longest key of an editor. */
const MOST_KEY = 256;

/** The most errors an editor lists. */
const MOST_ERRORS = 100;

/** The most characters of an error's message. */
const MOST_MESSAGE = 500;

/** The class of an editor whose text has errors. */
const INVALID = 'antilia-code-editor-invalid';

interface Options {
	language: string;
	lineNumbers: boolean;
	folding: boolean;
	readOnly: boolean;
	selectable: boolean;
	wrap: boolean;
	tabSize: number;
	disabled: boolean;
	saveOnBlur: boolean;
	sends: Sends;
	placeholder: string | null;
	label: string | null;
	phrases: Record<string, string>;
}

interface Shown {
	ranges: Array<{ anchor: number; head: number }>;
	main: number;
	top: number;
	left: number;
}

interface Update {
	docChanged: boolean;
	selectionSet: boolean;
	state: EditorState;
	changes: { mapPos(position: number, assoc?: number): number };
}

interface Problem {
	/** Where in the text it is; null for one about the whole text. */
	at: { from: number; to: number } | null;
	message: string;
}

interface Editor {
	view: EditorView;
	area: HTMLTextAreaElement;
	scroll: KeptScroll;
	language: Compartment;
	/** The bar of the errors along the bottom, and the attributes of the text while it has errors. */
	invalid: Compartment;
	options: Options;
	/** The text the server last heard. */
	text: string | null;
	/** The view the server last heard, as its fields. */
	sent: string;
	/** The text the server answered it has. */
	heard: string | null;
	/** What was last sent as the page was left. */
	left: string;
	/** The text last saved, when the server tells it. */
	saved: string | null;
	/** The errors shown. */
	errors: Problem[];
	/** Whether they say why the form refused the text. */
	refused: boolean;
	timer: number;
	focused: boolean;
	/** The text as the editor took the focus. */
	entered: string | null;
}

const editors = new Map<HTMLElement, Editor>();

/** The property of a theme that says whether it is dark. */
const COLOR_SCHEME = '--antilia-theme-color-scheme';

/** The editor's look: the colors code-editor.css makes of the theme's. */
const THEME = EditorView.theme({
	'&': {
		height: '100%',
		color: 'var(--antilia-code-editor-text)',
		backgroundColor: 'var(--antilia-code-editor-background)',
		fontSize: 'var(--antilia-code-editor-font-size)'
	},
	'&.cm-focused': { outline: 'none' },
	'.cm-scroller': { fontFamily: 'var(--antilia-code-editor-font)', lineHeight: '1.5' },
	'.cm-content': { caretColor: 'var(--antilia-code-editor-cursor)' },
	'.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--antilia-code-editor-cursor)' },
	'.cm-gutters': {
		backgroundColor: 'var(--antilia-code-editor-gutter-background)',
		color: 'var(--antilia-code-editor-gutter-text)',
		border: 'none',
		borderRight: '1px solid var(--antilia-code-editor-border)'
	},
	'.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'var(--antilia-code-editor-active-line)' },
	'.cm-activeLineGutter': { color: 'var(--antilia-code-editor-text)' },
	'.cm-selectionBackground': { backgroundColor: 'var(--antilia-code-editor-selection-blurred)' },
	'&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
		backgroundColor: 'var(--antilia-code-editor-selection)'
	},
	'.cm-searchMatch, .cm-selectionMatch': { backgroundColor: 'var(--antilia-code-editor-match)' },
	'.cm-searchMatch.cm-searchMatch-selected': { backgroundColor: 'var(--antilia-code-editor-match-selected)' },
	'&.cm-focused .cm-matchingBracket': { backgroundColor: 'var(--antilia-code-editor-bracket)' },
	'&.cm-focused .cm-nonmatchingBracket': { color: 'var(--antilia-code-editor-invalid)' },
	'.cm-panels': { backgroundColor: 'var(--antilia-code-editor-panel-background)', color: 'inherit' },
	'.cm-panels.cm-panels-top': { borderBottom: '1px solid var(--antilia-code-editor-border)' },
	'.cm-panels.cm-panels-bottom': { borderTop: '1px solid var(--antilia-code-editor-border)' },
	'.cm-placeholder': { color: 'var(--antilia-code-editor-gutter-text)' },
	'.cm-textfield': {
		backgroundColor: 'var(--antilia-code-editor-background)',
		color: 'var(--antilia-code-editor-text)',
		border: '1px solid var(--antilia-code-editor-border)',
		borderRadius: '0.25em'
	},
	'.cm-button': {
		backgroundImage: 'none',
		backgroundColor: 'var(--antilia-code-editor-panel-button)',
		color: 'var(--antilia-code-editor-text)',
		border: '1px solid var(--antilia-code-editor-border)',
		borderRadius: '0.25em'
	},
	'.cm-tooltip': {
		backgroundColor: 'var(--antilia-code-editor-background)',
		color: 'var(--antilia-code-editor-text)',
		border: '1px solid var(--antilia-code-editor-border)'
	},
	'.cm-foldPlaceholder': {
		backgroundColor: 'var(--antilia-code-editor-panel-button)',
		border: 'none',
		color: 'inherit'
	},
	'.cm-lintRange-error': {
		backgroundImage: 'none',
		textDecoration: 'underline wavy var(--antilia-code-editor-invalid)',
		textDecorationSkipInk: 'none'
	},
	'.cm-lintPoint-error:after': { borderBottomColor: 'var(--antilia-code-editor-invalid)' },
	'.cm-diagnostic-error': { borderLeftColor: 'var(--antilia-code-editor-invalid)' }
});

/** Text typed over a selection, put in by CodeMirror: Chrome's own edit writes a style attribute the CSP blocks (#552). */
const TYPED_OVER = EditorView.domEventHandlers({
	beforeinput(event: InputEvent, view: EditorView) {
		const typed = event.data;
		const { state } = view;
		if (
			event.inputType !== 'insertText' ||
			!typed ||
			event.isComposing ||
			state.selection.ranges.every((range) => range.from === range.to)
		) {
			return false;
		}
		event.preventDefault();
		if (state.readOnly) {
			return true;
		}
		const { from, to } = state.selection.main;
		const insert = () => state.update(state.replaceSelection(typed), { scrollIntoView: true, userEvent: 'input.type' });
		if (!state.facet(EditorView.inputHandler).some((handler) => handler(view, from, to, typed, insert))) {
			view.dispatch(insert());
		}
		return true;
	}
});

function jsonOf(element: Element, attribute: string): unknown {
	try {
		return JSON.parse(element.getAttribute(attribute) ?? '');
	} catch {
		return null;
	}
}

function parsed(element: Element, attribute: string): Record<string, unknown> | null {
	const value = jsonOf(element, attribute);
	return typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function optionsOf(host: HTMLElement): Options | null {
	const raw = parsed(host, 'data-antilia-code-editor');
	if (!raw) {
		return null;
	}
	const flag = (name: string, otherwise: boolean): boolean =>
		typeof raw[name] === 'boolean' ? (raw[name] as boolean) : otherwise;
	const text = (name: string): string | null => (typeof raw[name] === 'string' ? (raw[name] as string) : null);
	const language = text('language') ?? '';
	const tab = raw.tabSize;
	const phrases: Record<string, string> = {};
	const given = raw.phrases;
	if (typeof given === 'object' && given !== null) {
		for (const [phrase, said] of Object.entries(given)) {
			if (typeof said === 'string') {
				phrases[phrase] = said;
			}
		}
	}
	return {
		language: LANGUAGE_PATTERN.test(language) ? language : '',
		lineNumbers: flag('lineNumbers', true),
		folding: flag('folding', true),
		readOnly: flag('readOnly', false),
		selectable: flag('selectable', true),
		wrap: flag('wrap', false),
		tabSize: typeof tab === 'number' && Number.isInteger(tab) && tab >= 1 && tab <= 16 ? tab : 4,
		disabled: flag('disabled', false),
		saveOnBlur: flag('saveOnBlur', false),
		sends: sendsOf(raw.sends, WAIT),
		placeholder: text('placeholder'),
		label: text('label'),
		phrases
	};
}

/** The view the server kept, within a text of `length`. */
function shownOf(host: HTMLElement, length: number): Shown {
	const raw = parsed(host, 'data-antilia-code-view') ?? {};
	const offset = (value: unknown): number =>
		typeof value === 'number' && Number.isInteger(value) ? Math.min(Math.max(value, 0), length) : 0;
	const pixels = (value: unknown): number =>
		typeof value === 'number' && Number.isFinite(value) ? Math.min(Math.max(value, 0), MOST_SCROLL) : 0;
	const ranges = Array.isArray(raw.ranges)
		? raw.ranges
				.slice(0, MOST_RANGES)
				.filter((range): range is unknown[] => Array.isArray(range) && range.length === 2)
				.map((range) => ({ anchor: offset(range[0]), head: offset(range[1]) }))
		: [];
	const main = typeof raw.main === 'number' && raw.main >= 0 && raw.main < ranges.length ? raw.main : 0;
	return { ranges, main, top: pixels(raw.top), left: pixels(raw.left) };
}

/** The other names of the languages the editor knows. */
const OTHER_NAMES = new Map([
	['js', 'javascript'],
	['ts', 'typescript'],
	['md', 'markdown']
]);

/** The page's grammars made, by what the page gave for each; none for one that loads. */
const made = new WeakMap<object, unknown>();

function isNamed(given: PageGrammar | NamedGrammar): given is NamedGrammar {
	return Array.isArray((given as { otherNames?: unknown }).otherNames);
}

/** What the page gave for the language `name`, by its name or another of its names. */
function pageGrammar(name: string): PageGrammar | NamedGrammar | null {
	const all = window.antiliaCodeLanguages;
	if (!all) {
		return null;
	}
	const usable = (given: unknown): boolean => (typeof given === 'object' && given !== null) || typeof given === 'function';
	const own = all.get(name);
	if (own && usable(own)) {
		return own;
	}
	for (const given of all.values()) {
		if (
			usable(given) &&
			isNamed(given) &&
			given.otherNames.some((other) => typeof other === 'string' && other.trim().toLowerCase() === name)
		) {
			return given;
		}
	}
	return null;
}

/** The extension of a page's grammar; throws for one CodeMirror does not take. */
function extensionOf(grammar: unknown): unknown {
	if (typeof grammar !== 'object' || grammar === null) {
		throw new TypeError('not a grammar of CodeMirror');
	}
	const extension = typeof (grammar as { token?: unknown }).token === 'function' ? StreamLanguage.define(grammar) : grammar;
	EditorState.create({ doc: '', extensions: extension });
	return extension;
}

/** The extension of what the page gave for `name`: none while it loads, and for one that fails, tried again later. */
function madeOf(name: string, given: PageGrammar | NamedGrammar): unknown {
	const known = made.get(given);
	if (known !== undefined) {
		return known;
	}
	const failed = (error: unknown): unknown[] => {
		made.delete(given);
		console.error(`The grammar of ${name} did not load`, error);
		return [];
	};
	try {
		const language = isNamed(given) ? given.language : given;
		const grammar: unknown = typeof language === 'function' ? language(KIT) : language;
		if (typeof (grammar as { then?: unknown } | null)?.then === 'function') {
			made.set(given, []);
			(grammar as Promise<unknown>)
				.then((loaded) => {
					made.set(given, extensionOf(loaded));
				})
				.then(languagesAdded, failed);
			return [];
		}
		const extension = extensionOf(grammar);
		made.set(given, extension);
		return extension;
	} catch (error) {
		return failed(error);
	}
}

/** The grammar of `name`, the page's own once its script gave it, none for plain text. */
function grammar(name: string): unknown {
	const given = name === '' ? null : pageGrammar(name);
	if (given) {
		return madeOf(name, given);
	}
	switch (name) {
		case 'java':
			return java();
		case 'javascript':
			return javascript();
		case 'typescript':
			return javascript({ typescript: true });
		case 'json':
			return json();
		case 'markdown':
			return markdown({ base: markdownLanguage, codeLanguages: (info: string) => fenced(info) });
		default:
			return [];
	}
}

/** The language of an extension, which may be a list of them; null for none. */
function languageOf(extension: unknown): unknown {
	if (Array.isArray(extension)) {
		return extension.map(languageOf).find((language) => language !== null) ?? null;
	}
	const support = extension as { language?: unknown; parser?: unknown } | null;
	return support?.language ?? (support?.parser ? support : null);
}

/** The grammar of a fenced block of Markdown, by its info string. */
function fenced(info: string): unknown {
	const said = info.trim().toLowerCase().split(/\s/)[0] ?? '';
	const name = pageGrammar(said) ? said : (OTHER_NAMES.get(said) ?? said);
	return name === 'markdown' ? null : languageOf(grammar(name));
}

/** The fields of what the editor shows, the text among them when the server has not heard it. */
function fieldsOf(editor: Editor): { fields: Record<string, string | number>; key: string; text: string } {
	const state = editor.view.state;
	const all = state.selection.ranges;
	let ranges = all.slice(0, MOST_RANGES);
	let main = state.selection.mainIndex;
	if (main >= MOST_RANGES) {
		ranges = [all[main], ...all.slice(0, MOST_RANGES - 1)];
		main = 0;
	}
	const scroll = editor.scroll.at();
	const fields: Record<string, string | number> = {
		ranges: ranges.map((range) => `${range.anchor}:${range.head}`).join(','),
		main,
		top: Math.min(Math.round(scroll.top), MOST_SCROLL),
		left: Math.min(Math.round(scroll.left), MOST_SCROLL)
	};
	const key = JSON.stringify(fields);
	const text = state.doc.toString();
	if (text !== editor.text) {
		fields.text = text;
	}
	return { fields, key, text };
}

/** Sends `event` with what the editor shows; a change only when there is something the server has not heard. */
function send(host: HTMLElement, event: string): void {
	const editor = editors.get(host);
	if (!editor) {
		return;
	}
	window.clearTimeout(editor.timer);
	const { fields, key, text } = fieldsOf(editor);
	if (event === 'code-change' && fields.text === undefined && key === editor.sent) {
		return;
	}
	if (window.Bails?.fire(host, event, fields)) {
		editor.text = text;
		editor.sent = key;
	}
}

/** Tells the page and the server that the user asked to save. */
function save(host: HTMLElement): void {
	announce(host, 'antilia-code-editor:save');
	send(host, 'code-save');
}

/** Sends what the server has not answered it has, as the page is left. */
function leave(): void {
	for (const [host, editor] of editors) {
		const { fields, key, text } = fieldsOf(editor);
		const left = JSON.stringify([key, text]);
		if ((text === editor.heard && key === editor.sent) || left === editor.left || !editor.options.sends.leave) {
			continue;
		}
		if (text !== editor.heard) {
			fields.text = text;
		}
		if (window.Bails?.leave(host, 'code-change', fields)) {
			editor.left = left;
			// Should the page stay, its version holds this text: the next change tells its own, whatever it is.
			editor.text = null;
			editor.heard = null;
		}
	}
}

const leaving = onLeave(leave);

/** Sends the state once the user pauses, as the options say for `what` they did. */
function later(host: HTMLElement, what: 'text' | 'selection' | 'scroll'): void {
	const editor = editors.get(host);
	if (!editor) {
		return;
	}
	const sends = editor.options.sends;
	if (sends.leave) {
		leaving.armed();
	}
	const wait = sends[what];
	if (wait !== null) {
		window.clearTimeout(editor.timer);
		editor.timer = window.setTimeout(() => send(host, 'code-change'), wait);
	}
}

/** The name assistive technology tells: the editor's own, else its text area's labels'. */
function nameOf(area: HTMLTextAreaElement, options: Options): string {
	if (options.label) {
		return options.label;
	}
	return Array.from(area.labels ?? [], (label) => label.textContent?.trim() ?? '')
		.filter((each) => each !== '')
		.join(' ');
}

/** The errors the server sent, within a text of `length`: at most MOST_ERRORS, their messages cut. */
function problemsOf(raw: unknown, length: number): Problem[] {
	if (!Array.isArray(raw)) {
		return [];
	}
	const offset = (value: unknown): number =>
		typeof value === 'number' && Number.isInteger(value) ? Math.min(Math.max(value, 0), length) : 0;
	return raw
		.slice(0, MOST_ERRORS)
		.filter((each): each is unknown[] => Array.isArray(each) && each.length === 3 && typeof each[2] === 'string')
		.map((each) => {
			const from = offset(each[0]);
			return {
				at: each[0] === null ? null : { from, to: Math.max(from, offset(each[1])) },
				message: (each[2] as string).slice(0, MOST_MESSAGE)
			};
		});
}

/** The bar along the editor's bottom that lists its errors, each that has a place a button that selects it. */
function errorsPanel(host: HTMLElement, editor: Editor): (view: EditorView) => { dom: HTMLElement; top: boolean } {
	return (view) => {
		const dom = document.createElement('div');
		dom.className = 'antilia-code-editor-errors';
		dom.id = `${host.id}-errors`;
		dom.setAttribute('role', 'alert');
		dom.setAttribute('aria-label', editor.options.phrases['Errors in the text'] ?? 'Errors in the text');
		for (const problem of editor.errors) {
			const at = problem.at;
			if (!at) {
				const item = document.createElement('div');
				item.className = 'antilia-code-editor-error';
				item.textContent = problem.message;
				dom.append(item);
				continue;
			}
			const button = document.createElement('button');
			button.type = 'button';
			button.className = 'antilia-code-editor-error';
			button.textContent = problem.message;
			button.addEventListener('click', () => {
				view.dispatch({ selection: { anchor: at.from, head: at.to }, scrollIntoView: true });
				view.focus();
			});
			dom.append(button);
		}
		return { dom, top: false };
	};
}

/**
 * Shows `errors` in the editor: each underlined where it is, if it has a place, and listed in a bar along its bottom;
 * none, no bar. Those it shows already stay, so they are not announced again.
 */
function showErrors(host: HTMLElement, editor: Editor, errors: Problem[]): void {
	const length = editor.view.state.doc.length;
	const shown = errors.map(({ at, message }) => ({
		at: at && { from: Math.min(at.from, length), to: Math.min(at.to, length) },
		message
	}));
	if (JSON.stringify(shown) === JSON.stringify(editor.errors)) {
		return;
	}
	editor.errors = shown;
	const invalid = editor.errors.length > 0;
	host.classList.toggle(INVALID, invalid);
	const diagnostics: Diagnostic[] = editor.errors.flatMap(({ at, message }) =>
		at ? [{ ...at, message, severity: 'error' }] : []
	);
	const effects = [
		editor.invalid.reconfigure(
			invalid
				? [
						showPanel.of(errorsPanel(host, editor)),
						EditorView.contentAttributes.of({ 'aria-invalid': 'true', 'aria-describedby': `${host.id}-errors` })
					]
				: []
		),
		setDiagnostics(editor.view.state, diagnostics).effects
	].flat();
	editor.view.dispatch({ effects });
}

/** Tells whether the text has changes not saved, as data-modified on the editor's element, when the server tracks it. */
function showModified(host: HTMLElement, editor: Editor): void {
	if (editor.saved !== null) {
		const modified = editor.view.state.doc.toString() !== editor.saved;
		const told = host.getAttribute(MODIFIED_ATTRIBUTE);
		host.setAttribute(MODIFIED_ATTRIBUTE, String(modified));
		if (told !== String(modified)) {
			announce(host, 'antilia-code-editor:modified', { modified });
		}
	}
}

/** Shows the text of the text area in the editor, which its longest text may refuse. */
function takeText(editor: Editor): void {
	const { area, view } = editor;
	const shown = view.state.doc.toString();
	if (area.value !== shown) {
		view.dispatch({ changes: { from: 0, to: shown.length, insert: area.value } });
		area.value = view.state.doc.toString();
	}
}

/** Shows the text last saved again, else the one the page was written with, as the user dropped the changes. */
function restore(host: HTMLElement): void {
	const editor = editors.get(host);
	if (editor) {
		const before = editor.view.state.doc.toString();
		editor.area.value = editor.saved ?? editor.area.defaultValue;
		takeText(editor);
		if (editor.view.state.doc.toString() !== before) {
			announce(host, 'antilia-code-editor:discard');
		}
	}
}

/** The element of the editor whose key, or whose `id`, is `key`, drawn or not yet. */
function hostByKey(key: unknown): HTMLElement | null {
	if (typeof key !== 'string' || key === '' || key.length > MOST_KEY) {
		return null;
	}
	const escaped = CSS.escape(key);
	return document.querySelector<HTMLElement>(`${HOST}[${KEY_ATTRIBUTE}="${escaped}"], ${HOST}[id="${escaped}"]`);
}

/** The server saved the text of the editor `key`, which it gives. */
function savedCall(key: unknown, text: unknown): void {
	const host = hostByKey(key);
	const editor = host && editors.get(host);
	if (host && editor && typeof text === 'string') {
		editor.saved = text;
		showModified(host, editor);
		editor.area.dispatchEvent(new Event('input', { bubbles: true }));
	}
}

/** The server found `errors` in the text of the editor `key`; none takes the errors shown away. */
function errorsCall(key: unknown, errors: unknown): void {
	const host = hostByKey(key);
	const editor = host && editors.get(host);
	if (host && editor) {
		if (pressed) {
			held.set(host, [key, errors]);
			return;
		}
		held.delete(host);
		editor.refused = false;
		showErrors(host, editor, problemsOf(errors, editor.view.state.doc.length));
	}
}

/**
 * Whether the main button of the mouse, or a finger, is down. The bar of the errors moves what is below the editor as
 * it comes and goes, so a button there would move from under the pointer, and the press be no click (#1798).
 */
let pressed = false;

/** The errors the server sent during the press, by their editor: shown once it ends. */
const held = new Map<HTMLElement, [key: unknown, errors: unknown]>();

/** The timer that ends the press, after its click. */
let pressEnd = 0;

function pressStarts(event: PointerEvent): void {
	if (event.isPrimary && event.button === 0) {
		// one that follows at once is not ended by the timer of the one before
		window.clearTimeout(pressEnd);
		pressed = true;
	}
}

/** The press ended: its click comes first, then the errors held. */
function pressEnds(): void {
	if (!pressed) {
		return;
	}
	window.clearTimeout(pressEnd);
	pressEnd = window.setTimeout(() => {
		pressed = false;
		for (const [host, [key, errors]] of [...held]) {
			held.delete(host);
			errorsCall(key, errors);
		}
	});
}

/** An update left an editor as it is: it shows why the form refused its text, or no longer. */
function kept(event: Event): void {
	const host = event.target as HTMLElement;
	const editor = editors.get(host);
	const next: unknown = (event as CustomEvent).detail;
	if (!editor || !(next instanceof Element)) {
		return;
	}
	const refused = next.hasAttribute(REFUSED_ATTRIBUTE);
	held.delete(host);
	if (refused || editor.refused) {
		editor.refused = refused;
		showErrors(host, editor, problemsOf(jsonOf(next, ERRORS_ATTRIBUTE), editor.view.state.doc.length));
	}
}

/** What the scroll bars lie over, which the cursor is kept clear of. */
function coveredByBars(view: EditorView): { bottom: number; right: number } {
	const track = (axis: string): HTMLElement | null | undefined =>
		view.scrollDOM.parentElement?.querySelector<HTMLElement>(`:scope > .antilia-scrollbar-track--${axis}`);
	return { bottom: track('x')?.offsetHeight ?? 0, right: track('y')?.offsetWidth ?? 0 };
}

function draw(host: HTMLElement): void {
	if (editors.has(host)) {
		return;
	}
	const area = host.querySelector<HTMLTextAreaElement>(':scope > textarea.antilia-code-editor-field');
	const options = optionsOf(host);
	if (!area || !options) {
		return;
	}
	const text = area.value;
	const shown = shownOf(host, text.length);
	const writable = options.selectable && !options.readOnly && !options.disabled;
	const most = area.maxLength >= 0 ? area.maxLength : Number.MAX_SAFE_INTEGER;
	const language = new Compartment();
	const invalid = new Compartment();
	const name = nameOf(area, options);
	const extensions: unknown[] = [
		language.of(grammar(options.language)),
		invalid.of([]),
		history(),
		drawSelection(),
		dropCursor(),
		highlightSpecialChars(),
		rectangularSelection(),
		crosshairCursor(),
		EditorState.allowMultipleSelections.of(true),
		indentOnInput(),
		bracketMatching(),
		closeBrackets(),
		TYPED_OVER,
		highlightSelectionMatches(),
		search({ top: true }),
		syntaxHighlighting(classHighlighter),
		EditorState.tabSize.of(options.tabSize),
		indentUnit.of(' '.repeat(options.tabSize)),
		EditorState.phrases.of(options.phrases),
		// A text already longer than the most can still be made shorter, as in a text area.
		EditorState.transactionFilter.of((transaction: { docChanged: boolean; newDoc: { length: number }; startState: { doc: { length: number } } }) =>
			transaction.docChanged && transaction.newDoc.length > Math.max(most, transaction.startState.doc.length) ? [] : transaction
		),
		EditorView.cspNonce.of(window.Bails?.nonce ?? ''),
		EditorView.scrollMargins.of(coveredByBars),
		EditorView.contentAttributes.of(name ? { 'aria-label': name } : {}),
		THEME,
		EditorView.darkTheme.of(getComputedStyle(host).getPropertyValue(COLOR_SCHEME).trim() === 'dark'),
		keymap.of([
			{ key: 'Mod-s', preventDefault: true, run: () => (save(host), true) },
			...closeBracketsKeymap,
			...defaultKeymap,
			...searchKeymap,
			...historyKeymap,
			...foldKeymap,
			indentWithTab
		]),
		EditorView.updateListener.of((update: Update) => {
			const editor = editors.get(host);
			if (update.docChanged) {
				area.value = update.state.doc.toString();
				if (editor) {
					editor.errors = editor.errors.map(({ at, message }) => ({
						at: at && { from: update.changes.mapPos(at.from, 1), to: update.changes.mapPos(at.to, -1) },
						message
					}));
					showModified(host, editor);
				}
				area.dispatchEvent(new Event('input', { bubbles: true }));
				announce(host, 'antilia-code-editor:text', { text: area.value });
			} else if (update.selectionSet) {
				const { anchor, head } = update.state.selection.main;
				announce(host, 'antilia-code-editor:select', { selection: { anchor, head } });
			}
			if (update.docChanged || update.selectionSet) {
				later(host, update.docChanged ? 'text' : 'selection');
				previewsFollow(host, update.docChanged);
			}
		})
	];
	if (options.lineNumbers) {
		extensions.push(lineNumbers(), highlightActiveLineGutter());
	}
	if (options.folding) {
		extensions.push(foldGutter());
	}
	if (options.wrap) {
		extensions.push(EditorView.lineWrapping);
	}
	if (!writable) {
		extensions.push(EditorState.readOnly.of(true));
	}
	if (!options.selectable || options.disabled) {
		extensions.push(EditorView.editable.of(false));
	} else {
		extensions.push(highlightActiveLine());
	}
	if (area.getAttribute('aria-required') === 'true') {
		extensions.push(EditorView.contentAttributes.of({ 'aria-required': 'true' }));
	}
	if (options.placeholder) {
		extensions.push(placeholder(options.placeholder));
	}
	const selection =
		shown.ranges.length > 0
			? EditorSelection.create(
					shown.ranges.map((range) => EditorSelection.range(range.anchor, range.head)),
					shown.main
				)
			: undefined;
	const state = EditorState.create({ doc: text, selection, extensions });
	const view = new EditorView({ state });
	view.scrollDOM.setAttribute('data-antilia-scrollbar', 'both');
	area.after(view.dom);
	// the module of the scroll bars hears only of what an update puts into the page
	const events = window.Bails?.Event;
	events?.publish(events.Topic.DOM_NODE_ADDED, view.scrollDOM);
	area.tabIndex = -1;
	area.setAttribute('aria-hidden', 'true');
	// a click on a label of the text area comes to it as one of its own
	area.addEventListener('click', () => view.focus());
	host.classList.add(DRAWN);
	const saved = host.getAttribute(SAVED_ATTRIBUTE) ?? (host.hasAttribute(MODIFIED_ATTRIBUTE) ? text : null);
	const scroll = keepScroll(view.scrollDOM, { top: shown.top, left: shown.left }, (restore) =>
		view.requestMeasure({ read: () => null, write: restore })
	);
	const editor: Editor = {
		view,
		area,
		scroll,
		language,
		invalid,
		options,
		text,
		sent: '',
		heard: text,
		left: '',
		saved,
		errors: [],
		refused: host.hasAttribute(REFUSED_ATTRIBUTE),
		timer: 0,
		focused: false,
		entered: null
	};
	editors.set(host, editor);
	onWritten(area, () => view.state.doc.toString(), () => takeText(editor));
	editor.sent = fieldsOf(editor).key;
	showModified(host, editor);
	const errors = problemsOf(jsonOf(host, ERRORS_ATTRIBUTE), text.length);
	if (errors.length > 0) {
		showErrors(host, editor, errors);
	}
	window.requestAnimationFrame(() => {
		scroll.restore();
		editor.sent = fieldsOf(editor).key;
	});
	view.scrollDOM.addEventListener(
		'scroll',
		() => {
			if (!scroll.shown()) {
				return;
			}
			later(host, 'scroll');
			announce(host, 'antilia-code-editor:scroll', { scroll: { ...scroll.at() } });
			previewsFollow(host, false);
		},
		{ passive: true }
	);
	previewsFollow(host, true);
	announce(host, 'antilia-code-editor:text', { text });
}

function forget(host: HTMLElement): void {
	const editor = editors.get(host);
	if (editor) {
		window.clearTimeout(editor.timer);
		editor.scroll.end();
		editor.view.destroy();
		editors.delete(host);
		held.delete(host);
	}
}

/** A preview's element, its options as JSON. */
const PREVIEW = '[data-antilia-markdown-preview]';

/** The class of a preview's parts. */
const PREVIEW_CLASS = 'antilia-markdown-preview';

/** The marks of Markdown's syntax and the comments, which a preview leaves out. */
const MARKS = new Set([
	'EmphasisMark',
	'CodeMark',
	'LinkMark',
	'StrikethroughMark',
	'HeaderMark',
	'QuoteMark',
	'ListMark',
	'TaskMarker',
	'SubscriptMark',
	'SuperscriptMark',
	'LinkLabel',
	'LinkTitle',
	'URL',
	'Comment',
	'ProcessingInstruction'
]);

/** The inline elements of Markdown, by the tag that shows them. */
const INLINE_TAGS: Record<string, string> = {
	Emphasis: 'em',
	StrongEmphasis: 'strong',
	Strikethrough: 'del',
	Subscript: 'sub',
	Superscript: 'sup'
};

/** What a preview writes elements and text into. */
type Parent = HTMLElement | DocumentFragment;

/** `element` without the spaces its text starts or ends with, which Markdown's marks leave around a heading or a task. */
function trimmed(element: Parent): void {
	const first = element.firstChild;
	if (first instanceof Text) {
		first.data = first.data.trimStart();
	}
	const last = element.lastChild;
	if (last instanceof Text) {
		last.data = last.data.trimEnd();
	}
}

interface PreviewOptions {
	/** The key of the editor whose text the preview shows; none for the text of the server. */
	editor: string | null;
	text: string;
	step: boolean;
	placeholder: string;
	/** Whether pictures of other sites show. */
	otherSites: boolean;
}

interface Preview {
	options: PreviewOptions;
	/** The blocks rendered, in the order of the text. */
	blocks: Block[];
	frame: number;
	/** Whether the text changed since it was rendered. */
	stale: boolean;
	/** Whether the preview is to come in step with its editor once rendered. */
	step: boolean;
	/** Steps the preview as its size changes; none for one not in step. */
	sizes: ResizeObserver | null;
}

const previews = new Map<HTMLElement, Preview>();

/** Where each preview was scrolled to, by its id, while an update writes it anew. */
const previewScrolls = new Map<string, number>();

function previewOptionsOf(element: HTMLElement): PreviewOptions | null {
	const raw = parsed(element, 'data-antilia-markdown-preview');
	if (!raw) {
		return null;
	}
	const editor = typeof raw.editor === 'string' && raw.editor !== '' && raw.editor.length <= MOST_KEY ? raw.editor : null;
	return {
		editor,
		text: typeof raw.text === 'string' ? raw.text : '',
		step: raw.step === true,
		placeholder: typeof raw.placeholder === 'string' ? raw.placeholder : '',
		otherSites: raw.otherSites === true
	};
}

/** The editor a preview follows, drawn or not yet. */
function followed(preview: Preview): HTMLElement | null {
	return preview.options.editor === null ? null : hostByKey(preview.options.editor);
}

/** The text a preview shows: its editor's, as the user left it, or the server's. */
function previewText(preview: Preview): string {
	const host = followed(preview);
	if (!host) {
		return preview.options.text;
	}
	const editor = editors.get(host);
	if (editor) {
		return editor.view.state.doc.toString();
	}
	return host.querySelector<HTMLTextAreaElement>(':scope > textarea.antilia-code-editor-field')?.value ?? '';
}

/** The references of links, `[label]: address`, by their labels. */
function referencesOf(node: SyntaxNode, text: string, found = new Map<string, { url: string; title: string }>()) {
	for (let child = node.firstChild; child; child = child.nextSibling) {
		if (child.name === 'LinkReference') {
			const label = child.getChild('LinkLabel');
			const url = child.getChild('URL');
			const title = child.getChild('LinkTitle');
			const key = label ? referenceKey(text.slice(label.from + 1, label.to - 1)) : '';
			if (key !== '' && url && !found.has(key)) {
				found.set(key, {
					url: addressIn(text.slice(url.from, url.to)),
					title: title ? titleIn(text.slice(title.from, title.to)) : ''
				});
			}
		} else if (['Blockquote', 'BulletList', 'OrderedList', 'ListItem'].includes(child.name)) {
			referencesOf(child, text, found);
		}
	}
	return found;
}

function referenceKey(label: string): string {
	return label.trim().replace(/\s+/g, ' ').toLowerCase();
}

/** The address a link's or a picture's is written as, `<address>` or not. */
function addressIn(written: string): string {
	return unescaped(written.startsWith('<') && written.endsWith('>') ? written.slice(1, -1) : written);
}

/** The title written between its quotes. */
function titleIn(written: string): string {
	return unescaped(written.length >= 2 ? written.slice(1, -1) : written);
}

/** The parser of a fenced block's language, none for plain text. */
function codeParser(info: string): Parser | null {
	const found = fenced(info) as { parser?: Parser } | null;
	return found && typeof found.parser?.parse === 'function' ? found.parser : null;
}

/** Writes `code` into `into`, highlighted by the grammar of `info` when it has one. */
function highlighted(into: HTMLElement, code: string, info: string): void {
	const parser = codeParser(info);
	if (!parser) {
		into.textContent = code;
		return;
	}
	let at = 0;
	highlightTree(parser.parse(code), classHighlighter, (from, to, classes) => {
		if (from > at) {
			into.append(code.slice(at, from));
		}
		const token = document.createElement('span');
		token.className = classes;
		token.textContent = code.slice(from, to);
		into.append(token);
		at = to;
	});
	if (at < code.length) {
		into.append(code.slice(at));
	}
}

/** Renders a text's Markdown into a preview, element by element. */
class Renderer {
	readonly blocks: Block[] = [];
	private readonly text: string;
	private readonly references: Map<string, { url: string; title: string }>;
	private readonly otherSites: boolean;
	/** The pictures shown before, by their addresses, which the text rendered anew takes again. */
	private readonly pictures: Map<string, HTMLImageElement[]>;

	constructor(text: string, root: SyntaxNode, otherSites: boolean, pictures: Map<string, HTMLImageElement[]>) {
		this.text = text;
		this.references = referencesOf(root, text);
		this.otherSites = otherSites;
		this.pictures = pictures;
	}

	/** Renders the blocks in `node` into `into`. */
	renderBlocks(into: Parent, node: SyntaxNode): void {
		for (let child = node.firstChild; child; child = child.nextSibling) {
			const element = this.block(child);
			if (element) {
				into.append(element);
			}
		}
	}

	/** The element of a block; for a paragraph of a tight list, what is in it alone. */
	private block(node: SyntaxNode, tight = false): Parent | null {
		const heading = /^(?:ATX|Setext)Heading(\d)$/.exec(node.name);
		let element: HTMLElement;
		if (heading) {
			element = document.createElement(`h${heading[1]}`);
			this.mark(node, element);
			this.inline(element, node, node.from, node.to);
			trimmed(element);
			return element;
		}
		switch (node.name) {
			case 'Paragraph': {
				const paragraph = this.paragraph(node, tight);
				this.inline(paragraph, node, node.from, node.to);
				return paragraph;
			}
			case 'Task':
				return this.task(node, tight);
			case 'Blockquote':
				element = document.createElement('blockquote');
				this.mark(node, element);
				this.renderBlocks(element, node);
				return element;
			case 'BulletList':
			case 'OrderedList':
				return this.list(node);
			case 'FencedCode':
			case 'CodeBlock':
				return this.code(node);
			case 'HorizontalRule':
				element = document.createElement('hr');
				this.mark(node, element);
				return element;
			case 'Table':
				return this.table(node);
			case 'HTMLBlock':
				return this.html(node, this.text.slice(node.from, node.to));
			case 'CommentBlock': {
				const beside = withoutComments(this.text.slice(node.from, node.to)).trim();
				return beside === '' ? null : this.html(node, beside);
			}
			default:
				return null;
		}
	}

	private mark(node: SyntaxNode, element: HTMLElement): void {
		this.blocks.push({ from: node.from, element });
	}

	private paragraph(node: SyntaxNode, tight: boolean): Parent {
		if (tight) {
			return document.createDocumentFragment();
		}
		const paragraph = document.createElement('p');
		this.mark(node, paragraph);
		return paragraph;
	}

	private html(node: SyntaxNode, written: string): HTMLElement {
		const element = document.createElement('div');
		element.className = `${PREVIEW_CLASS}-html`;
		this.mark(node, element);
		element.textContent = written.replace(/\n+$/, '');
		return element;
	}

	private task(node: SyntaxNode, tight: boolean): Parent {
		const box = document.createElement('input');
		box.type = 'checkbox';
		box.disabled = true;
		const marker = node.getChild('TaskMarker');
		box.checked = !!marker && /\[[xX]\]/.test(this.text.slice(marker.from, marker.to));
		const paragraph = this.paragraph(node, tight);
		this.inline(paragraph, node, marker ? marker.to : node.from, node.to);
		trimmed(paragraph);
		paragraph.prepend(box, ' ');
		return paragraph;
	}

	private list(node: SyntaxNode): HTMLElement {
		const ordered = node.name === 'OrderedList';
		const list = document.createElement(ordered ? 'ol' : 'ul');
		this.mark(node, list);
		const tight = !isLoose(node, this.text);
		for (let item = node.firstChild; item; item = item.nextSibling) {
			if (item.name !== 'ListItem') {
				continue;
			}
			const li = document.createElement('li');
			this.mark(item, li);
			const mark = item.getChild('ListMark');
			if (ordered && mark && list.childElementCount === 0) {
				const start = Number.parseInt(this.text.slice(mark.from, mark.to), 10);
				if (Number.isInteger(start) && start !== 1) {
					(list as HTMLOListElement).start = start;
				}
			}
			if (item.getChild('Task')) {
				li.className = `${PREVIEW_CLASS}-task`;
			}
			for (let child = item.firstChild; child; child = child.nextSibling) {
				const block = this.block(child, tight);
				if (block) {
					li.append(block);
				}
			}
			list.append(li);
		}
		return list;
	}

	/** A block of code, its lines as written without the indentation and the marks of the blocks around it. */
	private code(node: SyntaxNode): HTMLElement {
		const pre = document.createElement('pre');
		this.mark(node, pre);
		const code = document.createElement('code');
		const body = node.getChild('CodeText');
		const info = node.getChild('CodeInfo');
		const lineStart = this.text.lastIndexOf('\n', node.from - 1) + 1;
		const indent = node.from - lineStart + (node.name === 'CodeBlock' ? 4 : 0);
		let written = body ? this.withoutMarks(body, body.from, body.to) : '';
		written = written
			.split('\n')
			.map((line, at) => (at === 0 ? line : line.replace(new RegExp(`^ {0,${indent}}`), '')))
			.join('\n');
		const language = info ? this.text.slice(info.from, info.to).trim().split(/\s+/)[0] ?? '' : '';
		highlighted(code, written, language);
		pre.append(code);
		return pre;
	}

	/** The text from `from` to `to` in `node` without the marks of the quotes around it. */
	private withoutMarks(node: SyntaxNode, from: number, to: number): string {
		let written = '';
		let at = from;
		for (let child = node.firstChild; child; child = child.nextSibling) {
			if (child.name === 'QuoteMark' && child.from >= at && child.to <= to) {
				written += this.text.slice(at, child.from);
				at = this.text[child.to] === ' ' ? child.to + 1 : child.to;
			}
		}
		return written + this.text.slice(at, to);
	}

	private table(node: SyntaxNode): HTMLElement {
		const table = document.createElement('table');
		this.mark(node, table);
		const aligns: string[] = [];
		const delimiter = node.getChildren('TableDelimiter').find((each) => this.text.slice(each.from, each.to).includes('-'));
		if (delimiter) {
			const cells = this.text.slice(delimiter.from, delimiter.to).trim().replace(/^\|/, '').replace(/\|$/, '').split('|');
			for (const cell of cells) {
				const trimmed = cell.trim();
				const left = trimmed.startsWith(':');
				const right = trimmed.endsWith(':');
				aligns.push(left && right ? 'center' : right ? 'right' : left ? 'left' : '');
			}
		}
		const row = (from: SyntaxNode, tag: 'th' | 'td'): HTMLTableRowElement => {
			const tr = document.createElement('tr');
			this.mark(from, tr);
			const cells = from.getChildren('TableCell');
			const count = Math.max(aligns.length, cells.length);
			for (let at = 0; at < count; at++) {
				const cell = document.createElement(tag);
				if (aligns[at]) {
					cell.className = `${PREVIEW_CLASS}-${aligns[at]}`;
				}
				const source = cells[at];
				if (source) {
					this.inline(cell, source, source.from, source.to);
				}
				tr.append(cell);
			}
			return tr;
		};
		const header = node.getChild('TableHeader');
		if (header) {
			const head = document.createElement('thead');
			head.append(row(header, 'th'));
			table.append(head);
		}
		const rows = node.getChildren('TableRow');
		if (rows.length > 0) {
			const body = document.createElement('tbody');
			for (const each of rows) {
				body.append(row(each, 'td'));
			}
			table.append(body);
		}
		return table;
	}

	/** Renders what is between `from` and `to` in `node`, its text and its inline elements, into `into`. */
	private inline(into: Parent, node: SyntaxNode, from: number, to: number): void {
		let at = from;
		for (let child = node.firstChild; child; child = child.nextSibling) {
			if (child.to <= from || child.from >= to) {
				continue;
			}
			if (child.from > at) {
				into.append(this.text.slice(at, child.from));
			}
			at = this.inlineNode(into, child);
		}
		if (at < to) {
			into.append(this.text.slice(at, to));
		}
	}

	/** Renders an inline node into `into`, and says where the text goes on after it. */
	private inlineNode(into: Parent, node: SyntaxNode): number {
		const tag = INLINE_TAGS[node.name];
		if (tag) {
			const element = document.createElement(tag);
			this.inline(element, node, node.from, node.to);
			into.append(element);
			return node.to;
		}
		switch (node.name) {
			case 'QuoteMark':
				return this.text[node.to] === ' ' ? node.to + 1 : node.to;
			case 'InlineCode': {
				const code = document.createElement('code');
				const marks = node.getChildren('CodeMark');
				const inner = this.text.slice(marks[0]?.to ?? node.from, marks[1]?.from ?? node.to).replace(/\n/g, ' ');
				code.textContent = /^ .*[^ ].* $/.test(inner) ? inner.slice(1, -1) : inner;
				into.append(code);
				return node.to;
			}
			case 'Link':
			case 'Image':
				this.link(into, node);
				return node.to;
			case 'Autolink':
			case 'URL': {
				const url = node.name === 'URL' ? node : node.getChild('URL');
				const source = url ? this.text.slice(url.from, url.to) : '';
				const written = node.name === 'Autolink' ? withoutEntities(source) : source;
				const mail = written.includes('@') && !hasScheme(written);
				const address = /^www\./i.test(written) ? `https://${written}` : mail ? `mailto:${written}` : written;
				this.anchor(into, linkAddress(address), '', (element) => element.append(written));
				return node.to;
			}
			case 'HardBreak':
				into.append(document.createElement('br'));
				return node.to;
			case 'Escape':
				into.append(this.text.slice(node.from + 1, node.to));
				return node.to;
			case 'Entity':
				into.append(entity(this.text.slice(node.from, node.to)));
				return node.to;
			case 'HTMLTag': {
				const html = document.createElement('span');
				html.className = `${PREVIEW_CLASS}-html`;
				html.textContent = this.text.slice(node.from, node.to);
				into.append(html);
				return node.to;
			}
			default:
				if (MARKS.has(node.name)) {
					return node.to;
				}
				this.inline(into, node, node.from, node.to);
				return node.to;
		}
	}

	/** A link, or a picture: `[text](address "title")`, `[text][label]`, `[label]`. */
	private link(into: Parent, node: SyntaxNode): void {
		const marks = node.getChildren('LinkMark');
		const open = marks[0];
		const close = marks.find((mark) => this.text[mark.from] === ']');
		if (!open || !close) {
			into.append(this.text.slice(node.from, node.to));
			return;
		}
		const after = (child: SyntaxNode | null): SyntaxNode | null => (child && child.from >= close.to ? child : null);
		const url = after(node.getChild('URL'));
		const title = after(node.getChild('LinkTitle'));
		const label = after(node.getChild('LinkLabel'));
		let target: { url: string; title: string } | undefined;
		if (url) {
			target = {
				url: addressIn(this.text.slice(url.from, url.to)),
				title: title ? titleIn(this.text.slice(title.from, title.to)) : ''
			};
		} else {
			const written = referenceKey(this.text.slice(open.to, close.from));
			const key = label ? referenceKey(this.text.slice(label.from + 1, label.to - 1)) : written;
			target = this.references.get(key || written);
		}
		if (!target) {
			into.append(this.text.slice(node.from, node.to));
			return;
		}
		if (node.name === 'Image') {
			const address = imageAddress(target.url, document.baseURI, this.otherSites ? null : window.location.origin);
			const alt = unescaped(this.text.slice(open.to, close.from));
			into.append(address === null ? alt : this.picture(address, alt, target.title));
			return;
		}
		this.anchor(into, linkAddress(target.url), target.title, (element) => this.inline(element, node, open.to, close.from));
	}

	/** The picture at `address`, the element that showed it before when there is one, so that it does not load again. */
	private picture(address: string, alt: string, title: string): HTMLImageElement {
		let image = this.pictures.get(address)?.shift();
		if (!image) {
			image = document.createElement('img');
			image.loading = 'lazy';
			image.referrerPolicy = 'same-origin';
			image.src = address;
		}
		image.alt = alt;
		if (title) {
			image.title = title;
		} else {
			image.removeAttribute('title');
		}
		return image;
	}

	/** A link to `address`, or its text alone for none. */
	private anchor(into: Parent, address: string | null, title: string, content: (element: HTMLElement) => void): void {
		if (address === null) {
			const span = document.createElement('span');
			content(span);
			into.append(...Array.from(span.childNodes));
			return;
		}
		const link = document.createElement('a');
		link.href = address;
		if (title) {
			link.title = title;
		}
		if (!address.startsWith('#')) {
			link.target = '_blank';
			link.rel = 'noopener noreferrer';
		}
		content(link);
		into.append(link);
	}
}

/** The pictures in `element`, by their addresses. */
function picturesIn(element: HTMLElement): Map<string, HTMLImageElement[]> {
	const pictures = new Map<string, HTMLImageElement[]>();
	for (const image of element.querySelectorAll('img')) {
		const address = image.getAttribute('src') ?? '';
		pictures.set(address, [...(pictures.get(address) ?? []), image]);
	}
	return pictures;
}

/** Renders a preview's text anew, and steps it with its editor when it is to. */
function renderPreview(element: HTMLElement, preview: Preview): void {
	const text = previewText(preview);
	const content = document.createDocumentFragment();
	if (text.trim() === '') {
		preview.blocks = [];
		if (preview.options.placeholder) {
			const empty = document.createElement('p');
			empty.className = `${PREVIEW_CLASS}-empty`;
			empty.textContent = preview.options.placeholder;
			content.append(empty);
		}
	} else {
		const tree = markdownLanguage.parser.parse(text);
		const renderer = new Renderer(text, tree.topNode, preview.options.otherSites, picturesIn(element));
		renderer.renderBlocks(content, tree.topNode);
		preview.blocks = renderer.blocks;
	}
	element.replaceChildren(content);
}

/** Scrolls a preview to the part matching the place in its editor, unless either is hidden. */
function stepPreview(element: HTMLElement, preview: Preview): void {
	const host = followed(preview);
	const view = host && editors.get(host)?.view;
	if (!view || !hasRoom(element) || !hasRoom(view.scrollDOM)) {
		return;
	}
	const scroller = view.scrollDOM;
	const { doc, selection } = view.state;
	const editorTop = scroller.getBoundingClientRect().top + scroller.clientTop - scroller.scrollTop;
	const textTop = view.documentTop - editorTop;
	const previewTop = element.getBoundingClientRect().top + element.clientTop - element.scrollTop;
	const lineTop = (position: number): number => textTop + view.lineBlockAt(Math.min(position, doc.length)).top;
	const head = selection.main.head;
	const coords = view.coordsAtPos(head);
	const top = stepTop(
		preview.blocks,
		{
			lineEndAt: (height) => doc.lineAt(view.lineBlockAtHeight(height - textTop).from).to,
			lineTop,
			blockTop: (block) => block.getBoundingClientRect().top - previewTop,
			editorHeight: scroller.scrollHeight,
			previewHeight: element.scrollHeight
		},
		{
			scrollTop: scroller.scrollTop,
			height: scroller.clientHeight,
			cursor: coords ? coords.top - editorTop : lineTop(head)
		},
		element.clientHeight
	);
	if (Math.abs(top - element.scrollTop) >= 1) {
		element.scrollTop = top;
	}
}

function hasRoom(element: HTMLElement): boolean {
	return element.clientHeight > 0 && element.clientWidth > 0;
}

/** Renders a preview, or steps it, a frame later, once the editor has drawn what changed. */
function schedulePreview(element: HTMLElement, preview: Preview, render: boolean, step: boolean): void {
	preview.step ||= step && preview.options.step;
	preview.stale ||= render;
	if (preview.frame > 0 || (!preview.stale && !preview.step)) {
		return;
	}
	preview.frame = window.requestAnimationFrame(() => {
		preview.frame = 0;
		if (!previews.has(element)) {
			return;
		}
		if (preview.stale) {
			preview.stale = false;
			renderPreview(element, preview);
		}
		if (preview.step) {
			preview.step = false;
			stepPreview(element, preview);
		}
	});
}

/** The previews of the editor `host` follow what changed in it: its text, or where the user is. */
function previewsFollow(host: HTMLElement, changed: boolean): void {
	const key = host.getAttribute(KEY_ATTRIBUTE);
	if (!key) {
		return;
	}
	for (const [element, preview] of previews) {
		if (preview.options.editor === key || preview.options.editor === host.id) {
			schedulePreview(element, preview, changed, true);
		}
	}
}

function drawPreview(element: HTMLElement): void {
	if (previews.has(element)) {
		return;
	}
	const options = previewOptionsOf(element);
	if (!options) {
		return;
	}
	const preview: Preview = { options, blocks: [], frame: 0, stale: false, step: false, sizes: null };
	previews.set(element, preview);
	renderPreview(element, preview);
	const scrolled = element.id ? previewScrolls.get(element.id) : undefined;
	if (scrolled !== undefined) {
		previewScrolls.delete(element.id);
		element.scrollTop = scrolled;
	}
	schedulePreview(element, preview, false, true);
	if (options.step && options.editor !== null && typeof ResizeObserver === 'function') {
		preview.sizes = new ResizeObserver(() => schedulePreview(element, preview, false, true));
		preview.sizes.observe(element);
	}
}

function forgetPreview(element: HTMLElement): void {
	const preview = previews.get(element);
	if (preview) {
		if (preview.frame > 0) {
			window.cancelAnimationFrame(preview.frame);
		}
		preview.sizes?.disconnect();
		if (element.id) {
			previewScrolls.set(element.id, element.scrollTop);
		}
		previews.delete(element);
	}
}

function previewsIn(root: ParentNode | Element): HTMLElement[] {
	const found = Array.from(root.querySelectorAll<HTMLElement>(PREVIEW));
	if (root instanceof HTMLElement && root.matches(PREVIEW)) {
		found.unshift(root);
	}
	return found;
}

function hostsIn(root: ParentNode | Element): HTMLElement[] {
	const found = Array.from(root.querySelectorAll<HTMLElement>(HOST));
	if (root instanceof HTMLElement && root.matches(HOST)) {
		found.unshift(root);
	}
	return found;
}

function scan(root: ParentNode | Element): void {
	for (const host of hostsIn(root)) {
		draw(host);
	}
	for (const element of previewsIn(root)) {
		drawPreview(element);
	}
	for (const host of Array.from(editors.keys())) {
		if (!host.isConnected) {
			forget(host);
		}
	}
	for (const element of Array.from(previews.keys())) {
		if (!element.isConnected) {
			forgetPreview(element);
		}
	}
}

function hostOf(target: EventTarget | null): HTMLElement | null {
	return target instanceof Element ? target.closest<HTMLElement>(HOST) : null;
}

function focusin(event: FocusEvent): void {
	const host = hostOf(event.target);
	const editor = host && editors.get(host);
	if (host && editor && !editor.focused) {
		editor.focused = true;
		editor.entered = editor.area.value;
		announce(host, 'antilia-code-editor:focus');
		window.Bails?.fire(host, 'code-focus');
	}
}

function focusout(event: FocusEvent): void {
	const host = hostOf(event.target);
	const editor = host && editors.get(host);
	if (host && editor && !(event.relatedTarget instanceof Node && host.contains(event.relatedTarget))) {
		editor.focused = false;
		tellChange(editor.area, editor.entered);
		announce(host, 'antilia-code-editor:blur');
		if (host.hasAttribute('data-bails-on-code-blur')) {
			send(host, 'code-blur');
		}
		const writable = editor.options.selectable && !editor.options.readOnly && !editor.options.disabled;
		const modified = editor.saved !== null && editor.view.state.doc.toString() !== editor.saved;
		if (editor.options.saveOnBlur && writable && (modified || editor.errors.length > 0)) {
			save(host);
		}
	}
}

/** A click on a label of an editor's text area, which CodeMirror stands in for, focuses the editor. */
function click(event: MouseEvent): void {
	const label = event.target instanceof Element ? event.target.closest('label') : null;
	const area = label?.control;
	const host = area instanceof HTMLTextAreaElement ? hostOf(area) : null;
	const editor = host && editors.get(host);
	if (editor) {
		event.preventDefault();
		editor.view.focus();
	}
}

/** A grammar a page's script added, or one that loaded: the editors take it. */
function languagesAdded(): void {
	for (const editor of editors.values()) {
		if (editor.options.language !== '') {
			editor.view.dispatch({ effects: editor.language.reconfigure(grammar(editor.options.language)) });
		}
	}
	for (const [element, preview] of previews) {
		schedulePreview(element, preview, true, true);
	}
}

function start(): void {
	document.addEventListener('focusin', focusin);
	document.addEventListener('focusout', focusout);
	document.addEventListener('click', click);
	document.addEventListener('pointerdown', pressStarts, true);
	for (const end of ['pointerup', 'pointercancel', 'contextmenu', 'dragend']) {
		document.addEventListener(end, pressEnds, true);
	}
	window.addEventListener('blur', pressEnds);
	window.addEventListener('pagehide', () => editors.forEach((_, host) => announce(host, 'antilia-code-editor:leave')));
	document.addEventListener(KEPT_EVENT, kept);
	onDiscard(() => editors.keys(), restore);
	document.addEventListener(LANGUAGES_ADDED, languagesAdded);
	const bails = window.Bails;
	bails?.onNodeAdded((element) => scan(element));
	bails?.register(SAVED_CALL, savedCall as (...args: never[]) => unknown);
	bails?.register(ERRORS_CALL, errorsCall as (...args: never[]) => unknown);
	bails?.onNodeRemoving((element) => {
		for (const host of hostsIn(element)) {
			forget(host);
		}
		for (const preview of previewsIn(element)) {
			forgetPreview(preview);
		}
	});
	onTextHeard((element, text) => {
		const editor = editors.get(element as HTMLElement);
		if (editor) {
			editor.heard = text;
		}
	});
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE ?? '/ajax/call/done', () => scan(document));
	scan(document);
}

if (document.readyState === 'loading') {
	document.addEventListener('DOMContentLoaded', start, { once: true });
} else {
	start();
}
