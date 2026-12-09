/*
 * The code editors of antilia-widgets in the browser (#421): CodeMirror 6 in place of each editor's <textarea>, which
 * keeps the text for its form, and the text and the view sent to the server as the user works.
 */

import {
	bracketMatching,
	classHighlighter,
	closeBrackets,
	closeBracketsKeymap,
	Compartment,
	crosshairCursor,
	defaultKeymap,
	drawSelection,
	dropCursor,
	EditorSelection,
	EditorState,
	EditorView,
	foldGutter,
	foldKeymap,
	highlightActiveLine,
	highlightActiveLineGutter,
	highlightSelectionMatches,
	highlightSpecialChars,
	history,
	historyKeymap,
	indentOnInput,
	indentUnit,
	indentWithTab,
	java,
	javascript,
	json,
	keymap,
	lineNumbers,
	markdown,
	placeholder,
	rectangularSelection,
	search,
	searchKeymap,
	StreamLanguage,
	syntaxHighlighting
} from 'codemirror';

declare global {
	interface Window {
		/** The grammars of the page's own, by name, each a stream parser of CodeMirror's: `{ token(stream, state) }`. */
		antiliaCodeLanguages?: Map<string, unknown>;
	}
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

interface Options {
	language: string;
	lineNumbers: boolean;
	folding: boolean;
	readOnly: boolean;
	selectable: boolean;
	wrap: boolean;
	tabSize: number;
	disabled: boolean;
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

interface Editor {
	view: EditorView;
	area: HTMLTextAreaElement;
	language: Compartment;
	options: Options;
	/** The text the server last heard. */
	text: string;
	/** The view the server last heard, as its fields. */
	sent: string;
	timer: number;
	focused: boolean;
}

const editors = new Map<HTMLElement, Editor>();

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
		border: 'none'
	},
	'.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'var(--antilia-code-editor-active-line)' },
	'.cm-selectionBackground': { backgroundColor: 'var(--antilia-code-editor-selection-blurred)' },
	'&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
		backgroundColor: 'var(--antilia-code-editor-selection)'
	},
	'.cm-searchMatch, .cm-selectionMatch': { backgroundColor: 'var(--antilia-code-editor-match)' },
	'.cm-searchMatch.cm-searchMatch-selected': { backgroundColor: 'var(--antilia-code-editor-match-selected)' },
	'&.cm-focused .cm-matchingBracket': { backgroundColor: 'var(--antilia-code-editor-bracket)' },
	'&.cm-focused .cm-nonmatchingBracket': { color: 'var(--antilia-code-editor-invalid)' },
	'.cm-panels': { backgroundColor: 'var(--antilia-code-editor-panel-background)', color: 'inherit' },
	'.cm-button': { backgroundImage: 'none', backgroundColor: 'var(--antilia-code-editor-panel-button)' },
	'.cm-foldPlaceholder': {
		backgroundColor: 'var(--antilia-code-editor-panel-button)',
		border: 'none',
		color: 'inherit'
	}
});

function parsed(element: Element, attribute: string): Record<string, unknown> | null {
	try {
		const value: unknown = JSON.parse(element.getAttribute(attribute) ?? '');
		return typeof value === 'object' && value !== null && !Array.isArray(value)
			? (value as Record<string, unknown>)
			: null;
	} catch {
		return null;
	}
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

/** The grammar of `name`, the page's own once its script gave it, none for plain text. */
function grammar(name: string): unknown {
	switch (name) {
		case '':
			return [];
		case 'java':
			return java();
		case 'javascript':
			return javascript();
		case 'typescript':
			return javascript({ typescript: true });
		case 'json':
			return json();
		case 'markdown':
			return markdown({ codeLanguages: (info: string) => fenced(info) });
		default: {
			const parser = window.antiliaCodeLanguages?.get(name);
			return typeof parser === 'object' && parser !== null && typeof (parser as { token?: unknown }).token === 'function'
				? StreamLanguage.define(parser)
				: [];
		}
	}
}

/** The grammar of a fenced block of Markdown, by its info string. */
function fenced(info: string): unknown {
	const name = { js: 'javascript', ts: 'typescript', md: 'markdown' }[info.trim().toLowerCase()] ?? info.trim().toLowerCase();
	if (!LANGUAGE_PATTERN.test(name) || name === 'markdown') {
		return null;
	}
	const found = grammar(name) as { language?: unknown };
	return Array.isArray(found) ? null : (found.language ?? found);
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
	const scroller = editor.view.scrollDOM;
	const fields: Record<string, string | number> = {
		ranges: ranges.map((range) => `${range.anchor}:${range.head}`).join(','),
		main,
		top: Math.min(Math.round(scroller.scrollTop), MOST_SCROLL),
		left: Math.min(Math.round(scroller.scrollLeft), MOST_SCROLL)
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

function later(host: HTMLElement): void {
	const editor = editors.get(host);
	if (editor) {
		window.clearTimeout(editor.timer);
		editor.timer = window.setTimeout(() => send(host, 'code-change'), WAIT);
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
	const most = area.maxLength > 0 ? area.maxLength : Number.MAX_SAFE_INTEGER;
	const language = new Compartment();
	const name = nameOf(area, options);
	const extensions: unknown[] = [
		language.of(grammar(options.language)),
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
		highlightSelectionMatches(),
		search({ top: true }),
		syntaxHighlighting(classHighlighter),
		EditorState.tabSize.of(options.tabSize),
		indentUnit.of(' '.repeat(options.tabSize)),
		EditorState.phrases.of(options.phrases),
		EditorState.transactionFilter.of((transaction: { docChanged: boolean; newDoc: { length: number } }) =>
			transaction.docChanged && transaction.newDoc.length > most ? [] : transaction
		),
		EditorView.cspNonce.of(window.Bails?.nonce ?? ''),
		EditorView.contentAttributes.of(name ? { 'aria-label': name } : {}),
		THEME,
		keymap.of([
			{ key: 'Mod-s', preventDefault: true, run: () => (send(host, 'code-save'), true) },
			...closeBracketsKeymap,
			...defaultKeymap,
			...searchKeymap,
			...historyKeymap,
			...foldKeymap,
			indentWithTab
		]),
		EditorView.updateListener.of((update: { docChanged: boolean; selectionSet: boolean; state: EditorState }) => {
			if (update.docChanged) {
				area.value = update.state.doc.toString();
			}
			if (update.docChanged || update.selectionSet) {
				later(host);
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
	area.after(view.dom);
	area.tabIndex = -1;
	area.setAttribute('aria-hidden', 'true');
	host.classList.add(DRAWN);
	const editor: Editor = { view, area, language, options, text, sent: '', timer: 0, focused: false };
	editors.set(host, editor);
	editor.sent = fieldsOf(editor).key;
	window.requestAnimationFrame(() => {
		view.scrollDOM.scrollTop = shown.top;
		view.scrollDOM.scrollLeft = shown.left;
		editor.sent = fieldsOf(editor).key;
	});
	view.scrollDOM.addEventListener('scroll', () => later(host), { passive: true });
}

function forget(host: HTMLElement): void {
	const editor = editors.get(host);
	if (editor) {
		window.clearTimeout(editor.timer);
		editor.view.destroy();
		editors.delete(host);
	}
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
	for (const host of Array.from(editors.keys())) {
		if (!host.isConnected) {
			forget(host);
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
		window.Bails?.fire(host, 'code-focus');
	}
}

function focusout(event: FocusEvent): void {
	const host = hostOf(event.target);
	const editor = host && editors.get(host);
	if (host && editor && !(event.relatedTarget instanceof Node && host.contains(event.relatedTarget))) {
		editor.focused = false;
		send(host, 'code-blur');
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

/** A grammar a page's script added: the editors waiting for it take it. */
function languagesAdded(): void {
	for (const editor of editors.values()) {
		if (!['', 'java', 'javascript', 'typescript', 'json', 'markdown'].includes(editor.options.language)) {
			editor.view.dispatch({ effects: editor.language.reconfigure(grammar(editor.options.language)) });
		}
	}
}

function start(): void {
	document.addEventListener('focusin', focusin);
	document.addEventListener('focusout', focusout);
	document.addEventListener('click', click);
	document.addEventListener(LANGUAGES_ADDED, languagesAdded);
	const bails = window.Bails;
	bails?.onNodeAdded((element) => scan(element));
	bails?.onNodeRemoving((element) => {
		for (const host of hostsIn(element)) {
			forget(host);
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
