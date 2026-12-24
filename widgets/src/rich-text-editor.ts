/*
 * The rich text editors of antilia-widgets in the browser (#422): Tiptap 3 on ProseMirror in place of each editor's
 * <textarea>, which keeps the HTML for its form; the toolbars the server rendered, their menus and forms; and the text
 * and the state sent to the server as the user works.
 */

import {
	Blockquote,
	Bold,
	BulletList,
	CharacterCount,
	Code,
	CodeBlock,
	Decoration,
	DecorationSet,
	DocumentNode,
	Dropcursor,
	Editor,
	elementFromString,
	Extension,
	Gapcursor,
	HardBreak,
	Heading,
	HorizontalRule,
	ImageNode,
	Italic,
	Link,
	ListItem,
	ListKeymap,
	Mark,
	Markdown,
	mergeAttributes,
	OrderedList,
	Paragraph,
	Plugin,
	PluginKey,
	Placeholder,
	SchemaParser,
	Strike,
	Subscript,
	Superscript,
	Table,
	TableCell,
	TableHeader,
	TableRow,
	TaskItem,
	TaskList,
	TextNode,
	TextSelection,
	TiptapNode,
	Underline,
	UndoRedo,
	type Chain,
	type EditorState,
	type EditorView,
	type MarkdownHelpers,
	type MarkdownToken,
	type PmNode,
	type Transaction
} from 'tiptap';
import { highlight } from './shared/code-highlight.ts';
import { imageSize, imageType } from './shared/image-headers.ts';
import { announce, type Sends, sendsOf, tellChange } from './shared/editor-sends.ts';
import { type KeptScroll, keepScroll } from './shared/kept-scroll.ts';
import { onLeave, onTextHeard } from './shared/leaving.ts';
import { onDiscard, onWritten } from './shared/restored.ts';
import { countName, counted, countPasted, type Counted, LOSSES, lossesOf, lostOf, type Loss, stylesToElements, withoutInlineAttributes } from './shared/pasted-html.ts';
import { onlyPicture } from './shared/pasted-picture.ts';
import { boundTables } from './shared/table-bounds.ts';

/** An editor's element, its options as JSON. */
const HOST = '[data-antilia-rich-text-editor]';

/** The attribute of the text last saved, which the server writes while the text differs from it. */
const SAVED_ATTRIBUTE = 'data-antilia-rich-text-saved';

/** The attribute of the addresses of the files attached to a text in Markdown, which keeps them as plain links. */
const FILES_ATTRIBUTE = 'data-antilia-rich-text-files';

/** How many addresses of files the editor takes, those of the text and of the one last saved. */
const MOST_FILES = 1024;

/** The attribute of whether the text has changes not saved, which the tabs and the desktop read. */
const MODIFIED_ATTRIBUTE = 'data-modified';

/** The attribute of the editor's key, which the server names it by. */
const KEY_ATTRIBUTE = 'data-antilia-rich-text-key';

/** The most characters of a key. */
const MOST_KEY = 1000;

/** The function the server calls once it saved an editor's text: `(key, text)`. */
const SAVED_CALL = 'antilia-rich-text-editor-saved';

/** The class of an editor Tiptap draws. */
const DRAWN = 'antilia-rich-text-editor';

/** How long the editor waits for the user to stop before it sends what changed, in milliseconds. */
const WAIT = 500;

/** The most a position or a scroll the server takes. */
const MOST_POSITION = 10_000_000;

/** The most characters of the text selected the editor sends, as the server takes. */
const MOST_SELECTED = 1000;

/** The event telling the server what the editor's schema dropped of a paste. */
const PASTE_CLEANED = 'rich-text-paste-cleaned';

/** A class of a palette, as the server writes them: a built-in one or one of the application's own. */
const PALETTE_CLASS = /^[A-Za-z][\w-]{0,63}$/;

/** A tag of BCP 47. */
const LANGUAGE = /^[A-Za-z][A-Za-z0-9]{0,7}(?:-[A-Za-z0-9]{1,8}){0,4}$/;

/** The alignments the text takes, as their classes end. */
const ALIGNMENTS = ['center', 'right', 'justify'];

/** The class of a file attached, and of its format. */
const ATTACHMENT_CLASS = /^antilia-attachment(?: antilia-attachment-[a-z0-9]{1,10})?$/;

/** The size of a file attached, as the server writes it. */
const ATTACHMENT_SIZE = /^\d{1,4}(?:\.\d)? (?:B|KB|MB|GB)$/;

/** The language of a block of code, as its class ends. */
const CODE_LANGUAGE = /^[A-Za-z0-9_+#.-]{1,40}$/;

/** The event a script of the page dispatches on the document once it registered a feature of its own. */
const EXTENSIONS_ADDED = 'antilia-rich-text-extensions';

/** The event of a feature of the page's own, with the name of its event and its value as JSON. */
const EXTENSION_EVENT = 'rich-text-extension';

/** The most bytes of the JSON of the value of an event of the page's own, as the server takes them. */
const MOST_EXTENSION_VALUE = 16 * 1024;

/** The name of a feature of the page's own. */
const EXTENSION_NAME = /^[A-Za-z][A-Za-z0-9]{0,31}$/;

/** The name of an event of the page's own. */
const EXTENSION_EVENT_NAME = /^[A-Za-z][A-Za-z0-9:-]{0,39}$/;

declare global {
	interface Window {
		/**
		 * The features of the page's own, by name (#559): each a function of Tiptap's kit, of the editor's options and
		 * of `send(name, value)`, answering `{ extension, tools: { name: { run, active, enabled, items } } }`, its
		 * extensions of Tiptap's and its tools; or its extensions of Tiptap's as they are.
		 */
		antiliaRichTextExtensions?: Map<string, unknown>;
		/** What colors the blocks of code before the editor does: `(text, language)` to `{ from, to, classes }[]`, or null. */
		antiliaRichTextHighlighter?: unknown;
	}
}

/** A function of the page's own of an editor. */
type OwnCall = ((editor: Editor) => unknown) | null;

/** A tool of the page's own, `items` those of its menu. */
interface OwnTool {
	run: OwnCall;
	active: OwnCall;
	enabled: OwnCall;
	items: OwnCall;
}

/** A feature of the page's own, as its function answered for an editor. */
interface Own {
	extensions: unknown[];
	tools: Map<string, OwnTool>;
}

/** The most items of a menu of the page's own. */
const MOST_OWN_ITEMS = 200;

/** The classes a highlighter of the page's own gives a piece of code. */
const CODE_CLASSES = /^[A-Za-z0-9_-]+(?: [A-Za-z0-9_-]+){0,7}$/;

/** What browsers ignore in an address, which hides no scheme then. */
const IGNORED = /[\u0000-\u0020\u007f-\u00a0\u1680\u180e\u2000-\u2029\u205f\u3000\ufeff]/g;

type Attributes = Record<string, unknown>;

/** The texts of the count under the text, `{0}` in the place of the number, each for one and for more. */
interface CountTexts {
	characters: string;
	character: string;
	words: string;
	word: string;
}

interface Options {
	format: 'html' | 'markdown' | 'json';
	features: Set<string>;
	colors: string[];
	backgrounds: string[];
	otherSites: boolean;
	headingLevels: number[];
	/** Whether the blocks of code show in the colors of their language. */
	highlight: boolean;
	/** The names of the languages of code as the menu shows them, null when it offers none. */
	codeNames: Map<string, string> | null;
	/** The names of the features of the page's own. */
	extensions: string[];
	/** The options of the features of the page's own, by their names. */
	extensionOptions: Record<string, unknown>;
	limit: number | null;
	count: CountTexts | null;
	/** What the line of a paste's loss says, `null` for no line. */
	pasteNotice: Record<'line' | Loss, string> | null;
	task: string | null;
	readOnly: boolean;
	disabled: boolean;
	spellcheck: boolean | null;
	language: string | null;
	placeholder: string | null;
	label: string | null;
	images: ImageLimits | null;
	attachments: AttachmentLimits | null;
	/** The addresses of the files attached, which a link in Markdown to one of is a file again. */
	files: Set<string>;
	/** Whether the server's proofreader checks the text. */
	proofread: boolean;
	proofreadLimits: ProofreadLimits;
	suggesters: Suggester[];
	sends: Sends;
	/** The classes the look adds to those of the widgets, by the name of their part. */
	classes: Map<string, string[]>;
}

/** The limits of the images the user uploads, as the server gives them. */
interface ImageLimits {
	maxSize: number;
	maxSizeText: string;
	types: string[];
	/** The extensions of the types of the application's own, whose bytes the server alone tells. */
	own: string[];
	names: string;
	maxWidth: number | null;
	maxHeight: number | null;
	maxCount: number | null;
	dialog: boolean;
	scaling: boolean;
	permanent: boolean;
}

/** The limits of the files the user attaches. */
interface AttachmentLimits {
	maxSize: number;
	maxSizeText: string;
	formats: { extension: string; mime: string }[];
	names: string;
	maxCount: number | null;
	dialog: boolean;
}

interface Shown {
	anchor: number;
	head: number;
	top: number;
	left: number;
}

interface RichEditor {
	editor: Editor;
	host: HTMLElement;
	area: HTMLTextAreaElement;
	/** The text the editor last put into its text area, or found there. */
	written: string;
	/** The text last saved, or the one the page was written with, and its document as the schema reads it. */
	saved: string;
	savedDoc: PmNode;
	content: HTMLElement;
	scroll: KeptScroll;
	toolbar: HTMLElement | null;
	bubble: HTMLElement | null;
	status: HTMLElement | null;
	options: Options;
	/** The HTML the server last heard. */
	text: string | null;
	/** The state the server last heard, as its fields. */
	sent: string;
	/** The text the server answered it has. */
	heard: string | null;
	/** What was last sent as the page was left. */
	left: string;
	timer: number;
	focused: boolean;
	/** The text as the editor took the focus. */
	entered: string | null;
	/** The tool whose menu or form is open. */
	open: HTMLButtonElement | null;
	/** The uploads running, to cancel as the page takes the editor away. */
	uploads: Set<Upload>;
	messageTimer: number;
	/** The timer of the search of the images kept, and the number of the last search. */
	finding: number;
	found: number;
	/** The dialog of the uploads open. */
	dialog: UploadDialog | null;
	/** Ends the dialog scaling pictures down, which the user answered. */
	scaling: ((upload: boolean) => Promise<void>) | null;
	/** Takes the files the user chooses in the browser's dialog. */
	choosing: ((files: File[]) => void) | null;
	/** The writing aids, those of an editor the user writes in with a proofreader or suggesters. */
	aids: Aids | null;
	/** What the HTML being pasted holds. */
	pasted: Counted | null;
	/** Whether the change under way is the paste the line tells of. */
	pasting: boolean;
	/** The features of the page's own, by name. */
	own: Map<string, Own>;
}

const editors = new Map<HTMLElement, RichEditor>();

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

function strings(value: unknown, pattern: RegExp): string[] {
	return Array.isArray(value)
		? value.filter((each): each is string => typeof each === 'string' && pattern.test(each)).slice(0, 64)
		: [];
}

/** The texts of the count, `null` for none. */
function countTextsOf(value: unknown): CountTexts | null {
	const given = value as Partial<Record<keyof CountTexts, unknown>> | null | undefined;
	const { characters, character, words, word } = given ?? {};
	return typeof characters === 'string' && typeof character === 'string' && typeof words === 'string' && typeof word === 'string'
		? { characters, character, words, word }
		: null;
}

function codeNamesOf(value: unknown): Map<string, string> | null {
	const names = record(value);
	return names && new Map(Object.entries(names).filter((each): each is [string, string] => typeof each[1] === 'string'));
}

function optionsOf(host: HTMLElement): Options | null {
	const raw = parsed(host, 'data-antilia-rich-text-editor');
	if (!raw) {
		return null;
	}
	const flag = (name: string): boolean => raw[name] === true;
	const text = (name: string): string | null => (typeof raw[name] === 'string' ? (raw[name] as string) : null);
	const limit = raw.limit;
	const language = text('language');
	return {
		format: raw.format === 'markdown' || raw.format === 'json' ? raw.format : 'html',
		features: new Set(strings(raw.features, /^[a-zA-Z]{1,32}$/)),
		colors: strings(raw.colors, PALETTE_CLASS),
		backgrounds: strings(raw.backgrounds, PALETTE_CLASS),
		otherSites: flag('otherSites'),
		headingLevels: Array.isArray(raw.headingLevels)
			? raw.headingLevels.filter((level): level is number => Number.isInteger(level) && level >= 1 && level <= 6)
			: [],
		highlight: flag('highlight'),
		codeNames: codeNamesOf(raw.codeNames),
		extensions: strings(raw.extensions, EXTENSION_NAME),
		extensionOptions: record(raw.extensionOptions) ?? {},
		limit: typeof limit === 'number' && Number.isInteger(limit) && limit > 0 ? limit : null,
		count: countTextsOf(raw.count),
		pasteNotice: pasteNoticeOf(raw.pasteNotice),
		task: text('task'),
		readOnly: flag('readOnly'),
		disabled: flag('disabled'),
		spellcheck: typeof raw.spellcheck === 'boolean' ? raw.spellcheck : null,
		language: language !== null && LANGUAGE.test(language) ? language : null,
		placeholder: text('placeholder'),
		label: text('label'),
		images: imageLimits(raw.images),
		attachments: attachmentLimits(raw.attachments),
		files: filesAttached(host),
		proofread: flag('proofread'),
		proofreadLimits: proofreadLimitsOf(raw.proofreadLimits),
		suggesters: suggestersOf(raw.suggesters),
		sends: sendsOf(raw.sends, WAIT),
		classes: new Map(Object.entries(record(raw.classes) ?? {}).map(([part, classes]) =>
			[part, typeof classes === 'string' ? classes.split(/\s+/).filter(Boolean) : []]))
	};
}

/** The classes `own`, with those the look adds to the parts `parts`. */
function dressed(rich: RichEditor, own: string, ...parts: string[]): string {
	return [own, ...parts.flatMap((part) => rich.options.classes.get(part) ?? [])].join(' ');
}

/** Shows an element as in the state `part`, `rich-text-tool-active` or `rich-text-menu-item-active`, or not. */
function showState(rich: RichEditor, element: Element, part: string, on: boolean): void {
	element.classList[on ? 'add' : 'remove'](`antilia-${part}`, ...(rich.options.classes.get(part) ?? []));
}

/** Marks an item of a menu as the one in force, or not. */
function checkItem(rich: RichEditor, item: HTMLElement, on: boolean): void {
	item.setAttribute('aria-checked', String(on));
	showState(rich, item, 'rich-text-menu-item-active', on);
}

function record(value: unknown): Record<string, unknown> | null {
	return typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function positive(value: unknown): number | null {
	return typeof value === 'number' && Number.isInteger(value) && value > 0 ? value : null;
}

function pasteNoticeOf(value: unknown): Options['pasteNotice'] {
	const raw = record(value);
	return raw && ['line', ...LOSSES].every((name) => typeof raw[name] === 'string')
		? (raw as Record<'line' | Loss, string>)
		: null;
}

function imageLimits(value: unknown): ImageLimits | null {
	const raw = record(value);
	const maxSize = positive(raw?.maxSize);
	if (!raw || !maxSize) {
		return null;
	}
	return {
		maxSize,
		maxSizeText: typeof raw.maxSizeText === 'string' ? raw.maxSizeText : '',
		types: strings(raw.types, /^image\/[a-z0-9.+-]{1,40}$/),
		own: strings(raw.own, /^[a-z0-9]{1,10}$/),
		names: typeof raw.names === 'string' ? raw.names : '',
		maxWidth: positive(raw.maxWidth),
		maxHeight: positive(raw.maxHeight),
		maxCount: positive(raw.maxCount),
		dialog: raw.dialog === true,
		scaling: raw.scaling === true,
		permanent: raw.permanent === true
	};
}

function attachmentLimits(value: unknown): AttachmentLimits | null {
	const raw = record(value);
	const maxSize = positive(raw?.maxSize);
	if (!raw || !maxSize) {
		return null;
	}
	const formats = (Array.isArray(raw.formats) ? raw.formats : []).map(record)
		.filter((format): format is Record<string, unknown> => format !== null)
		.map((format) => ({ extension: String(format.extension ?? ''), mime: String(format.mime ?? '') }))
		.filter((format) => /^[a-z0-9]{1,10}$/.test(format.extension) && /^[a-z]+\/[a-z0-9.+-]{1,80}$/.test(format.mime));
	return {
		maxSize,
		maxSizeText: typeof raw.maxSizeText === 'string' ? raw.maxSizeText : '',
		formats,
		names: typeof raw.names === 'string' ? raw.names : '',
		maxCount: positive(raw.maxCount),
		dialog: raw.dialog === true
	};
}

/** The addresses of the files attached to the text, as the server knows them. */
function filesAttached(host: HTMLElement): Set<string> {
	let raw: unknown;
	try {
		raw = JSON.parse(host.getAttribute(FILES_ATTRIBUTE) ?? '[]');
	} catch {
		raw = null;
	}
	return new Set((Array.isArray(raw) ? raw : []).filter((url): url is string => typeof url === 'string' && safeUrl(url))
		.slice(0, MOST_FILES));
}

/** The state the server kept. */
function shownOf(host: HTMLElement): Shown {
	const raw = parsed(host, 'data-antilia-rich-text-state') ?? {};
	const number = (value: unknown): number =>
		typeof value === 'number' && Number.isFinite(value) ? Math.min(Math.max(Math.round(value), 0), MOST_POSITION) : 0;
	return { anchor: number(raw.anchor), head: number(raw.head), top: number(raw.top), left: number(raw.left) };
}

/** Whether a link may go to `url`: relative, `http`, `https` or `mailto`. */
function safeUrl(url: string): boolean {
	const bare = url.replace(IGNORED, '');
	const scheme = /^([A-Za-z][A-Za-z0-9+.-]*):/.exec(bare);
	return bare !== '' && (!scheme || ['http', 'https', 'mailto'].includes(scheme[1].toLowerCase()));
}

/** Whether `url` is the site's own: relative, with no scheme and no host. */
function siteUrl(url: string): boolean {
	const bare = url.replace(IGNORED, '').replaceAll('\\', '/');
	return bare !== '' && !/^[A-Za-z][A-Za-z0-9+.-]*:/.test(bare) && !bare.startsWith('//');
}

/** The columns of the grid of a palette. */
const PALETTE_COLUMNS = 6;

/** The recent colors a palette shows, at most. */
const RECENT_SHOWN = 4;

/** The recent colors kept, at most: more than shown, for the palettes that do not have them all. */
const RECENT_KEPT = 12;

/** Where the browser keeps the recent colors of the editors of the site. */
const RECENT_KEY = 'antilia-rich-text-recent-colors';

/** The name of a color, as the browser keeps it: that of a built-in one, or a dot and the class of one of the application's own. */
const COLOR_NAME = /^(?:[a-z]{1,16}|\.[A-Za-z][\w-]{0,63})$/;

type ColorTool = 'textColor' | 'textBackground';

/** The start of the built-in classes of each palette, before the name of the color. */
const COLOR_PREFIX: Record<ColorTool, string> = { textColor: 'antilia-color-', textBackground: 'antilia-background-' };

/** The name the browser keeps a color by, from its class. */
function colorName(tool: ColorTool, color: string): string {
	return color.startsWith(COLOR_PREFIX[tool]) ? color.slice(COLOR_PREFIX[tool].length) : `.${color}`;
}

/** The recent colors, while the browser keeps none. */
let recentInMemory: Record<ColorTool, string[]> = { textColor: [], textBackground: [] };

/** The names of the recent colors, the last first. */
function recentColors(): Record<ColorTool, string[]> {
	let kept: Record<string, unknown> | null;
	try {
		kept = JSON.parse(window.localStorage.getItem(RECENT_KEY) ?? 'null');
	} catch {
		return recentInMemory;
	}
	if (!kept || typeof kept !== 'object') {
		return recentInMemory;
	}
	return {
		textColor: strings(kept.textColor, COLOR_NAME).slice(0, RECENT_KEPT),
		textBackground: strings(kept.textBackground, COLOR_NAME).slice(0, RECENT_KEPT)
	};
}

/** Puts a color chosen, a class of its palette, first among the recent ones. */
function rememberColor(tool: ColorTool, color: string): void {
	const name = colorName(tool, color);
	const recent = recentColors();
	recentInMemory = { ...recent, [tool]: [name, ...recent[tool].filter((each) => each !== name)].slice(0, RECENT_KEPT) };
	try {
		window.localStorage.setItem(RECENT_KEY, JSON.stringify(recentInMemory));
	} catch {
		// The page keeps them in memory.
	}
}

/** Shows the recent colors a palette has below its grid, as copies of their squares. */
function fillRecent(popup: HTMLElement, tool: ColorTool): void {
	const box = popup.querySelector<HTMLElement>('.antilia-rich-text-palette-recent');
	const grid = box?.querySelector('.antilia-rich-text-palette-grid');
	if (!box || !grid) {
		return;
	}
	grid.replaceChildren();
	const squares = Array.from(popup.querySelectorAll<HTMLElement>('.antilia-rich-text-palette-color'));
	const shown = recentColors()[tool]
		.map((name) => squares.find((square) => colorName(tool, square.dataset.color ?? '') === name))
		.filter((square) => square !== undefined)
		.slice(0, RECENT_SHOWN);
	grid.append(...shown.map((square) => square.cloneNode(true)));
	box.hidden = shown.length === 0;
}

/** The class of the palette `classes` an element has, if any. */
function paletteClass(element: HTMLElement, classes: string[]): string | null {
	return classes.find((each) => element.classList.contains(each)) ?? null;
}

/** The color of the text, a class of its palette on a <span>. */
function textColor(classes: string[]) {
	return Mark.create({
		name: 'textColor',
		addAttributes() {
			return {
				color: {
					default: null,
					parseHTML: (element: HTMLElement) => paletteClass(element, classes),
					renderHTML: (attributes: Attributes) =>
						classes.includes(attributes.color as string) ? { class: attributes.color } : {}
				}
			};
		},
		parseHTML() {
			return [{ tag: 'span', getAttrs: (element: HTMLElement) => (paletteClass(element, classes) ? null : false) }];
		},
		renderHTML({ HTMLAttributes }: { HTMLAttributes: Attributes }) {
			return ['span', HTMLAttributes, 0];
		}
	});
}

/** The color behind the text, a class of its palette on a <mark>; yellow, if the palette has it, for a <mark> of none. */
function textBackground(classes: string[]) {
	const untold = classes.find((each) => each === 'antilia-background-yellow') ?? null;
	return Mark.create({
		name: 'textBackground',
		addAttributes() {
			return {
				color: {
					default: null,
					parseHTML: (element: HTMLElement) => paletteClass(element, classes) ?? untold,
					renderHTML: (attributes: Attributes) =>
						classes.includes(attributes.color as string) ? { class: attributes.color } : {}
				}
			};
		},
		parseHTML() {
			const told = { tag: 'mark', getAttrs: (element: HTMLElement) => (paletteClass(element, classes) ? null : false) };
			// after the rules of the page's own features
			return untold ? [told, { tag: 'mark', priority: 40 }] : [told];
		},
		renderHTML({ HTMLAttributes }: { HTMLAttributes: Attributes }) {
			return ['mark', HTMLAttributes, 0];
		}
	});
}

/** Paragraphs and headings centered, to the right or justified, by the classes the server's policy takes. */
function textAlign(types: string[]) {
	return Extension.create({
		name: 'antiliaTextAlign',
		addGlobalAttributes() {
			return [
				{
					types,
					attributes: {
						align: {
							default: null,
							parseHTML: (element: HTMLElement) =>
								ALIGNMENTS.find((each) => element.classList.contains(`antilia-text-${each}`)) ?? null,
							renderHTML: (attributes: Attributes) =>
								ALIGNMENTS.includes(attributes.align as string) ? { class: `antilia-text-${attributes.align}` } : {}
						}
					}
				}
			];
		}
	});
}

/** A mention, kept as it is: `<span class="antilia-mention" data-mention data-id>`. */
const MENTION = TiptapNode.create({
	name: 'mention',
	group: 'inline',
	inline: true,
	atom: true,
	selectable: false,
	addAttributes() {
		return {
			mention: {
				default: null,
				parseHTML: (element: HTMLElement) => element.getAttribute('data-mention'),
				renderHTML: (attributes: Attributes) => (attributes.mention ? { 'data-mention': attributes.mention } : {})
			},
			id: {
				default: null,
				parseHTML: (element: HTMLElement) => element.getAttribute('data-id'),
				renderHTML: (attributes: Attributes) => (attributes.id ? { 'data-id': attributes.id } : {})
			},
			label: {
				default: '',
				parseHTML: (element: HTMLElement) => element.textContent ?? '',
				renderHTML: () => ({})
			}
		};
	},
	parseHTML() {
		return [{ tag: 'span.antilia-mention' }];
	},
	renderHTML({ node, HTMLAttributes }: { node: { attrs: Attributes }; HTMLAttributes: Attributes }) {
		return ['span', mergeAttributes({ class: 'antilia-mention' }, HTMLAttributes), String(node.attrs.label ?? '')];
	},
	renderText({ node }: { node: { attrs: Attributes } }) {
		return String(node.attrs.label ?? '');
	}
});

/** The class of a file attached, with that of its format when `kind` is one. */
function attachmentClass(kind: string): string {
	return 'antilia-attachment' + (/^[a-z0-9]{1,10}$/.test(kind) ? ' antilia-attachment-' + kind : '');
}

/** The format of a file attached, as its address ends, or else its name. */
function kindOfLink(url: string, name: string): string {
	const path = url.replace(/[?#].*$/s, '').replace(/^[a-z]+:\/\/[^/]*/i, '');
	return (/\.([a-z0-9]{1,10})$/i.exec(path) ?? /\.([a-z0-9]{1,10})$/i.exec(name.trim()))?.[1].toLowerCase() ?? '';
}

/**
 * Links to safe addresses, with the class and the size of a file attached when the editor takes them; in Markdown, a
 * link to one of `files` is a file attached, its size unknown.
 */
function link(attachments: boolean, files: Set<string>) {
	return Link.extend({
		parseMarkdown: (token: MarkdownToken, helpers: MarkdownHelpers) => {
			const href = token.href ?? '';
			const file = attachments && files.has(href);
			return helpers.applyMark('link', helpers.parseInline(token.tokens ?? []), {
				href,
				title: token.title || null,
				...(file ? { target: '_blank', class: attachmentClass(kindOfLink(href, token.text ?? '')) } : {})
			});
		},
		addAttributes(this: { parent?: () => Attributes }) {
			return {
				...this.parent?.(),
				class: {
					default: null,
					parseHTML: (element: HTMLElement) => {
						const value = element.getAttribute('class') ?? '';
						return attachments && ATTACHMENT_CLASS.test(value) ? value : null;
					}
				},
				'data-size': {
					default: null,
					parseHTML: (element: HTMLElement) => {
						const value = element.getAttribute('data-size') ?? '';
						return attachments && ATTACHMENT_SIZE.test(value) ? value : null;
					}
				},
				title: { default: null, parseHTML: () => null, renderHTML: () => ({}) }
			};
		}
	}).configure({
		openOnClick: false,
		autolink: true,
		linkOnPaste: true,
		defaultProtocol: 'https',
		HTMLAttributes: { target: null, rel: 'noopener noreferrer nofollow', class: null },
		isAllowedUri: (url: string) => safeUrl(url),
		shouldAutoLink: (url: string) => safeUrl(url)
	});
}

/** The cells of a table, without the alignment Tiptap writes as a style: the text's alignment gives them a class. */
function cell(base: typeof TableCell) {
	return base.extend({
		addAttributes(this: { parent?: () => Attributes }) {
			const { align: _align, ...rest } = this.parent?.() ?? {};
			return rest;
		}
	});
}

/** What holds the tables of the text of `state` to a size the browser can edit, null when they are (#1668). */
function tablesBounded(state: EditorState): Transaction | null {
	const doc = boundTables<PmNode>(state.doc);
	return doc === state.doc ? null : state.tr.replaceWith(0, state.doc.content.size, doc.content);
}

/** The types of the nodes the text's alignment aligns, those of the features of `has`. */
function alignedTypes(has: (feature: string) => boolean): string[] {
	return [
		'paragraph',
		...(has('heading') ? ['heading'] : []),
		...(has('table') ? ['tableCell', 'tableHeader'] : [])
	];
}

/** The extensions of an editor of `options`, those of its features none of `own` replaces. */
function extensionsOf(options: Options, own: Map<string, Own>): unknown[] {
	const has = (feature: string): boolean => options.features.has(feature) && !own.has(feature);
	const extensions: unknown[] = [
		DocumentNode,
		Paragraph,
		TextNode,
		HardBreak,
		UndoRedo,
		Dropcursor.configure({ class: 'antilia-rich-text-drop-cursor', color: false }),
		Gapcursor
	];
	const optional: Array<[string, unknown]> = [
		['bold', Bold],
		['italic', Italic],
		['underline', Underline],
		['strike', Strike],
		['code', Code],
		// Their keys are the editor's own, KEYS: Mod-. is the proofreader's.
		['superscript', Superscript.extend({ addKeyboardShortcuts: () => ({}) })],
		['subscript', Subscript.extend({ addKeyboardShortcuts: () => ({}) })],
		['blockquote', Blockquote],
		['horizontalRule', HorizontalRule],
		['bulletList', BulletList],
		['orderedList', OrderedList],
		['taskList', TaskList],
		[
			'taskList',
			TaskItem.configure({
				nested: true,
				HTMLAttributes: { 'data-type': 'taskItem' },
				a11y: { checkboxLabel: (node: { textContent: string }) => (options.task ?? '{0}').replace('{0}', node.textContent) }
			})
		],
		['mention', MENTION]
	];
	for (const [feature, extension] of optional) {
		if (has(feature)) {
			extensions.push(extension);
		}
	}
	if (has('bulletList') || has('orderedList')) {
		extensions.push(ListItem);
	}
	if (has('bulletList') || has('orderedList') || has('taskList')) {
		extensions.push(ListKeymap);
	}
	if (has('heading') && options.headingLevels.length > 0) {
		extensions.push(Heading.configure({ levels: options.headingLevels }));
	}
	if (has('textColor') && options.colors.length > 0) {
		extensions.push(textColor(options.colors));
	}
	if (has('textBackground')) {
		extensions.push(textBackground(options.backgrounds));
	}
	if (has('link') || (has('attachment') && !own.has('link'))) {
		extensions.push(link(has('attachment'), options.files));
	}
	if (has('codeBlock')) {
		extensions.push(
			CodeBlock.extend({
				addAttributes() {
					return {
						language: {
							default: null,
							parseHTML: (element: HTMLElement) => {
								const found = /(?:^|\s)language-(\S+)/.exec(element.firstElementChild?.getAttribute('class') ?? '');
								return found && CODE_LANGUAGE.test(found[1]) ? found[1] : null;
							},
							rendered: false
						}
					};
				},
				addProseMirrorPlugins() {
					return [codeColors(options.highlight, options.codeNames)];
				}
			}).configure({ languageClassPrefix: 'language-' })
		);
	}
	if (has('table')) {
		extensions.push(
			Table.extend({
				renderHTML({ HTMLAttributes }: { HTMLAttributes: Attributes }) {
					const { style: _style, ...rest } = HTMLAttributes;
					return ['table', rest, ['tbody', 0]];
				},
				addProseMirrorPlugins(this: { parent?: () => Plugin[] }) {
					// first, as the table's own then writes the cells the rows lack
					return [
						new Plugin({
							appendTransaction: (transactions: readonly Transaction[], _before: EditorState, state: EditorState) =>
								transactions.some((transaction) => transaction.docChanged) ? tablesBounded(state) : null
						}),
						...(this.parent?.() ?? [])
					];
				}
			}).configure({ resizable: false, renderWrapper: false }),
			TableRow,
			cell(TableHeader),
			cell(TableCell)
		);
	}
	if (has('image')) {
		extensions.push(ImageNode.configure({ inline: false, allowBase64: false }));
	}
	if (has('textAlign')) {
		extensions.push(textAlign(alignedTypes((feature) => options.features.has(feature))));
	}
	if (options.placeholder) {
		extensions.push(Placeholder.configure({ placeholder: options.placeholder, emptyEditorClass: 'is-editor-empty' }));
	}
	if (options.count !== null || options.limit !== null) {
		extensions.push(CharacterCount.configure({ limit: options.limit }));
	}
	if (options.images || options.attachments) {
		extensions.push(uploadMarks());
	}
	if (options.format === 'markdown') {
		extensions.push(Markdown);
	}
	return extensions;
}

/** The text in its format, HTML, Markdown or JSON, empty for none. */
function textOf(editor: Editor, options: Options): string {
	if (editor.isEmpty) {
		return '';
	}
	if (options.format === 'json') {
		return JSON.stringify(editor.getJSON());
	}
	return options.format === 'markdown' ? editor.getMarkdown() : editor.getHTML();
}

/** An empty document of the editor's schema. */
const EMPTY_DOCUMENT = { type: 'doc', content: [{ type: 'paragraph' }] };

/** The document `text` holds as JSON, an empty one for a text that holds none. */
function jsonOf(text: string): object {
	try {
		const parsed: unknown = JSON.parse(text);
		if (parsed !== null && typeof parsed === 'object' && (parsed as { type?: unknown }).type === 'doc') {
			return parsed;
		}
	} catch {
		// no document: an empty one
	}
	return EMPTY_DOCUMENT;
}

/** What the editor shows of `text`, and how it reads it. */
function contentOf(options: Options, text: string): { content: string | object; contentType: 'html' | 'markdown' | 'json' } {
	if (options.format === 'json') {
		return { content: jsonOf(text), contentType: 'json' };
	}
	return { content: text, contentType: options.format };
}

/** The fields of what the editor shows, the text among them when the server has not heard it. */
function fieldsOf(rich: RichEditor): { fields: Record<string, string | number>; key: string; text: string } {
	const selection = rich.editor.state.selection;
	const scroll = rich.scroll.at();
	const fields: Record<string, string | number> = {
		anchor: Math.min(selection.anchor, MOST_POSITION),
		head: Math.min(selection.head, MOST_POSITION),
		top: Math.min(Math.round(scroll.top), MOST_POSITION),
		left: Math.min(Math.round(scroll.left), MOST_POSITION)
	};
	if (!selection.empty) {
		const selected = rich.editor.state.doc.textBetween(selection.from, selection.to, ' ', ' ');
		fields.selected = Array.from(selected.replace(/\p{Cc}/gu, ' ')).slice(0, MOST_SELECTED).join('');
	}
	const key = JSON.stringify(fields);
	const text = textOf(rich.editor, rich.options);
	if (text !== rich.text) {
		fields.text = text;
	}
	return { fields, key, text };
}

/** Sends `event` with what the editor shows; a change only when there is something the server has not heard. */
function send(host: HTMLElement, event: string): void {
	const rich = editors.get(host);
	if (!rich || rich.options.disabled) {
		return;
	}
	window.clearTimeout(rich.timer);
	const { fields, key, text } = fieldsOf(rich);
	if (event === 'rich-text-change' && fields.text === undefined && key === rich.sent) {
		return;
	}
	if (window.Bails?.fire(host, event, fields)) {
		rich.text = text;
		rich.sent = key;
	}
}

/** Sends what the server has not answered it has, as the page is left. */
function leave(): void {
	for (const [host, rich] of editors) {
		const { fields, key, text } = fieldsOf(rich);
		const left = JSON.stringify([key, text]);
		if ((text === rich.heard && key === rich.sent) || left === rich.left || rich.options.disabled || !rich.options.sends.leave) {
			continue;
		}
		if (text !== rich.heard) {
			fields.text = text;
		}
		if (window.Bails?.leave(host, 'rich-text-change', fields)) {
			rich.left = left;
			// Should the page stay, its version holds this text: the next change tells its own, whatever it is.
			rich.text = null;
			rich.heard = null;
		}
	}
}

const leaving = onLeave(leave);

/** Sends the state once the user pauses, as the options say for `what` they did. */
function later(host: HTMLElement, what: 'text' | 'selection' | 'scroll'): void {
	const rich = editors.get(host);
	if (!rich) {
		return;
	}
	const sends = rich.options.sends;
	if (sends.leave) {
		leaving.armed();
	}
	const wait = sends[what];
	if (wait !== null) {
		window.clearTimeout(rich.timer);
		rich.timer = window.setTimeout(() => send(host, 'rich-text-change'), wait);
	}
}

/** The pieces of the slice a paste puts into the text this module reads. */
interface PastedNode {
	type: { spec: { toDOM?: (node: never) => unknown } };
	marks: readonly { type: { spec: { toDOM?: (mark: never, inline: boolean) => unknown } } }[];
}

interface PastedSlice {
	content: { descendants(f: (node: PastedNode) => boolean | void): void };
}

/** Counts into `written` the elements of a node or a mark as the schema writes it, the code of a code block apart. */
function countWritten(spec: unknown, written: Map<string, number>): void {
	if (Array.isArray(spec)) {
		const [tag, ...rest] = spec as unknown[];
		const name = typeof tag === 'string' ? tag.slice(tag.lastIndexOf(' ') + 1).toLowerCase() : '';
		if (name) {
			countName(written, name);
		}
		if (name !== 'pre') {
			for (const child of rest) {
				countWritten(child, written);
			}
		}
	} else if (spec instanceof Element) {
		countName(written, spec.localName);
	} else if (spec !== null && typeof spec === 'object' && 'dom' in spec) {
		countWritten((spec as { dom: unknown }).dom, written);
	}
}

/** Fires the event `name` of the page's own with `value`, as JSON within its cap, for an editor that hears it. */
function sendOwn(host: HTMLElement, name: unknown, value: unknown): void {
	if (typeof name !== 'string' || !EXTENSION_EVENT_NAME.test(name) || editors.get(host)?.options.disabled !== false
		|| !host.hasAttribute(`data-bails-on-${EXTENSION_EVENT}`)) {
		return;
	}
	let json: string | undefined;
	try {
		json = JSON.stringify(value);
	} catch {
		return;
	}
	if (json !== undefined && new TextEncoder().encode(json).length <= MOST_EXTENSION_VALUE) {
		window.Bails?.fire(host, EXTENSION_EVENT, { name, value: json });
	}
}

/** Whether `value` is an extension of Tiptap's, not what a feature's function answers. */
function isExtension(value: unknown): boolean {
	const type = record(value)?.type;
	return (type === 'extension' || type === 'mark' || type === 'node') && 'config' in (value as object);
}

/** The extensions of Tiptap's of `value`, one or a list. */
function extensionList(value: unknown): unknown[] {
	return (Array.isArray(value) ? value : [value]).filter(isExtension);
}

/** The tool of the page's own `value` tells. */
function ownToolOf(value: Record<string, unknown>): OwnTool {
	const call = (name: string): OwnCall =>
		typeof value[name] === 'function' ? (editor) => (value[name] as (editor: Editor) => unknown)(editor) : null;
	return { run: call('run'), active: call('active'), enabled: call('enabled'), items: call('items') };
}

/** The feature of the page's own `name` that its function answered, or the extensions registered as they are. */
function ownFrom(name: string, made: unknown): Own {
	const told = isExtension(made) ? null : record(made);
	if (!told) {
		return { extensions: extensionList(made), tools: new Map() };
	}
	const tools = new Map<string, OwnTool>();
	if (typeof told.run === 'function') {
		tools.set(name, ownToolOf(told));
	}
	for (const [each, tool] of Object.entries(record(told.tools) ?? {})) {
		const given = record(tool);
		if (given && EXTENSION_NAME.test(each)) {
			tools.set(each, ownToolOf(given));
		}
	}
	return { extensions: [...extensionList(told.extension), ...extensionList(told.extensions)], tools };
}

/** The features of the page's own of an editor, each as the page registered it; null while one is not. */
function ownOf(host: HTMLElement, options: Options): Map<string, Own> | null {
	const own = new Map<string, Own>();
	for (const name of options.extensions) {
		const registered = window.antiliaRichTextExtensions?.get(name);
		if (typeof registered !== 'function' && extensionList(registered).length === 0) {
			return null;
		}
		const kit = Object.freeze({
			Mark,
			Node: TiptapNode,
			Extension,
			mergeAttributes,
			Plugin,
			PluginKey,
			Decoration,
			DecorationSet,
			format: options.format,
			features: Object.freeze([...options.features]),
			headingLevels: Object.freeze([...options.headingLevels]),
			options: record(options.extensionOptions[name]) ?? options.extensionOptions[name] ?? {},
			send: (event: unknown, value: unknown) => sendOwn(host, event, value)
		});
		let made: unknown = registered;
		if (typeof registered === 'function') {
			try {
				made = registered(kit);
			} catch (error) {
				console.error(`The feature ${name} of the page's own failed`, error);
				made = null;
			}
		}
		own.set(name, ownFrom(name, made));
	}
	return own;
}

/** The tool `name` of the page's own, of the first feature that has it. */
function ownTool(rich: RichEditor, name: string): OwnTool | undefined {
	for (const own of rich.own.values()) {
		const tool = own.tools.get(name);
		if (tool) {
			return tool;
		}
	}
	return undefined;
}

/** What the page's own `call` answers of the editor, `undefined` when it has none or it fails. */
function ask(rich: RichEditor, call: OwnCall | undefined): unknown {
	try {
		return call?.(rich.editor);
	} catch (error) {
		console.error("A tool of the page's own failed", error);
		return undefined;
	}
}

/** Fills the menu of a tool of the page's own with its items; whether it has any. */
function fillOwn(rich: RichEditor, tool: string, menu: HTMLElement): boolean {
	const given = ask(rich, ownTool(rich, tool)?.items);
	const items: HTMLElement[] = [];
	for (const each of Array.isArray(given) ? given.slice(0, MOST_OWN_ITEMS) : []) {
		const told = record(each);
		if (!told || typeof told.label !== 'string') {
			continue;
		}
		const { run, enabled } = ownToolOf(told);
		const checked = typeof told.checked === 'function' ? (told.checked as OwnCall) : null;
		const item = element('button', dressed(rich, 'antilia-rich-text-menu-item', 'rich-text-menu-item'), told.label);
		item.type = 'button';
		item.tabIndex = -1;
		item.setAttribute('role', checked ? 'menuitemradio' : 'menuitem');
		if (checked) {
			checkItem(rich, item, ask(rich, checked) === true);
		}
		enable(item, run !== null && (enabled === null || ask(rich, enabled) === true));
		ownRuns.set(item, run);
		items.push(item);
	}
	menu.replaceChildren(...items);
	return items.length > 0;
}

/** What the items of the menus of the page's own run. */
const ownRuns = new WeakMap<HTMLElement, OwnCall>();

/** Runs an item of a menu of the page's own, the focus back in the text. */
function chooseOwn(rich: RichEditor, item: HTMLElement): void {
	if (item.getAttribute('aria-disabled') === 'true') {
		return;
	}
	close(rich);
	rich.editor.chain().focus().run();
	ask(rich, ownRuns.get(item));
}

/** Says `said` in the line of a paste's loss, if the editor has one; nothing for an empty text. */
function notice(rich: RichEditor, said: string): void {
	const line = rich.host.querySelector<HTMLElement>(':scope > .antilia-rich-text-notice');
	if (line && line.textContent !== said) {
		line.textContent = said;
	}
}

/** Tells the server and the user what the editor left out of the HTML pasted, `pasted`, if anything. */
function tellPasteLost(rich: RichEditor, pasted: Counted, slice: PastedSlice): void {
	const texts = rich.options.pasteNotice;
	const heard = rich.host.closest(`[data-bails-on-${PASTE_CLEANED}]`) !== null;
	if (rich.options.disabled || (!heard && !texts)) {
		return;
	}
	const written = new Map<string, number>();
	slice.content.descendants((node) => {
		countWritten(node.type.spec.toDOM?.(node as never), written);
		for (const mark of node.marks) {
			countWritten(mark.type.spec.toDOM?.(mark as never, true), written);
		}
	});
	const lost = lostOf(pasted, written);
	if (texts) {
		const losses = lossesOf(lost);
		notice(rich, losses.length ? texts.line.replace('{0}', () => losses.map((loss) => texts[loss]).join(', ')) : '');
		rich.pasting = true;
		queueMicrotask(() => {
			rich.pasting = false;
		});
	}
	if (lost && heard) {
		window.Bails?.fire(rich.host, PASTE_CLEANED, { lost: JSON.stringify(lost) });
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

function tools(bar: Element | null): HTMLButtonElement[] {
	return bar ? Array.from(bar.querySelectorAll<HTMLButtonElement>('button.antilia-rich-text-tool')) : [];
}

/** The alignment of the block at the cursor, `left` for none. */
function alignment(editor: Editor): string {
	return ALIGNMENTS.find((each) => editor.isActive({ align: each })) ?? 'left';
}

/**
 * Aligns the paragraphs and the headings selected, or the cells of a table the selection is in, or tells whether it can
 * with `check`: any may be none.
 */
function align(editor: Editor, value: string | null, check: boolean): boolean {
	const on = (type: string): boolean =>
		(check ? editor.can().chain() : editor.chain().focus()).updateAttributes(type, { align: value }).run();
	if (editor.isActive('tableCell') || editor.isActive('tableHeader')) {
		const headers = on('tableHeader');
		return on('tableCell') || headers;
	}
	const paragraphs = on('paragraph');
	return on('heading') || paragraphs;
}

/** The keys of the tools, as their titles show them. */
const SHORTCUTS: Record<string, string> = {
	bold: 'Mod-B',
	italic: 'Mod-I',
	underline: 'Mod-U',
	strike: 'Mod-Shift-S',
	code: 'Mod-E',
	superscript: 'Mod-Shift-.',
	subscript: 'Mod-Shift-,',
	link: 'Mod-K',
	bulletList: 'Mod-Shift-8',
	orderedList: 'Mod-Shift-7',
	taskList: 'Mod-Shift-9',
	blockquote: 'Mod-Shift-B',
	codeBlock: 'Mod-Alt-C',
	alignLeft: 'Mod-Shift-L',
	alignCenter: 'Mod-Shift-E',
	alignRight: 'Mod-Shift-R',
	alignJustify: 'Mod-Shift-J',
	undo: 'Mod-Z',
	redo: 'Mod-Shift-Z'
};

/** The tools the editor runs by their keys itself, with Ctrl and Shift: the code of the key, and the tool's feature. */
const KEYS: Record<string, { tool: string; feature: string }> = {
	Period: { tool: 'superscript', feature: 'superscript' },
	Comma: { tool: 'subscript', feature: 'subscript' },
	l: { tool: 'alignLeft', feature: 'textAlign' },
	e: { tool: 'alignCenter', feature: 'textAlign' },
	r: { tool: 'alignRight', feature: 'textAlign' },
	j: { tool: 'alignJustify', feature: 'textAlign' }
};

/** The keys of a tool as a page shows them: Ctrl+Shift+8, or ⌘⇧8 on a Mac. */
function shownKeys(shortcut: string): string {
	const mac = /Mac|iPhone|iPad/.test(navigator.platform);
	const names: Record<string, string> = mac ? { Mod: '⌘', Shift: '⇧', Alt: '⌥' } : { Mod: 'Ctrl' };
	return shortcut.split('-').map((key) => names[key] ?? key).join(mac ? '' : '+');
}

/** Adds to the titles of the tools their keys. */
function nameKeys(rich: RichEditor): void {
	for (const button of [...tools(rich.toolbar), ...tools(rich.bubble)]) {
		const shortcut = button.hasAttribute('data-extension') ? button.dataset.shortcut : SHORTCUTS[button.dataset.tool ?? ''];
		if (shortcut) {
			button.title = `${button.getAttribute('aria-label') ?? ''} (${shownKeys(shortcut)})`;
		}
	}
}

/** The tool opening the form of the link: the toolbar's, or the bubble menu's when the toolbar has none. */
function linkTool(rich: RichEditor): HTMLButtonElement | null {
	const selector = 'button[data-tool="link"][aria-haspopup]';
	return rich.toolbar?.querySelector<HTMLButtonElement>(selector) ?? rich.bubble?.querySelector<HTMLButtonElement>(selector) ?? null;
}

/** Runs the tool of the key pressed, one of KEYS, or opens the form of the link; whether it was one. */
function toolKey(rich: RichEditor, event: KeyboardEvent): boolean {
	if (!(event.ctrlKey || event.metaKey) || event.altKey || rich.options.disabled) {
		return false;
	}
	if (!event.shiftKey) {
		const button = event.key.toLowerCase() === 'k' ? linkTool(rich) : null;
		if (!button || button.getAttribute('aria-disabled') === 'true') {
			return false;
		}
		event.preventDefault();
		openPopup(rich, button);
		return true;
	}
	const found = KEYS[event.code] ?? KEYS[event.key.toLowerCase()];
	// a feature of the page's own that replaces the built-in one has keys of its own
	if (!found || !rich.options.features.has(found.feature) || rich.own.has(found.feature)) {
		return false;
	}
	event.preventDefault();
	command(rich.editor, found.tool, false);
	return true;
}

/** The tools putting something into the text, which can go wherever the cursor is. */
const INSERTING_TOOLS = new Set(['image', 'storedImage', 'attachment']);

/** `chain`, taking the mark `name` away first if the editor has it. */
function without(editor: Editor, chain: Chain, name: string): Chain {
	return editor.schema.marks[name] ? chain.unsetMark(name) : chain;
}

/** Runs the command of a tool without a menu, or tells whether it can run with `check`. */
function command(editor: Editor, tool: string, check: boolean): boolean {
	const alignments: Record<string, string | null> = {
		alignLeft: null,
		alignCenter: 'center',
		alignRight: 'right',
		alignJustify: 'justify'
	};
	if (tool in alignments) {
		return align(editor, alignments[tool], check);
	}
	const chain = check ? editor.can().chain() : editor.chain().focus();
	const run: Record<string, () => Chain> = {
		bold: () => chain.toggleBold(),
		italic: () => chain.toggleItalic(),
		underline: () => chain.toggleUnderline(),
		strike: () => chain.toggleStrike(),
		code: () => chain.toggleCode(),
		superscript: () => without(editor, chain, 'subscript').toggleSuperscript(),
		subscript: () => without(editor, chain, 'superscript').toggleSubscript(),
		bulletList: () => chain.toggleBulletList(),
		orderedList: () => chain.toggleOrderedList(),
		taskList: () => chain.toggleTaskList(),
		blockquote: () => chain.toggleBlockquote(),
		codeBlock: () => chain.toggleCodeBlock(),
		horizontalRule: () => chain.setHorizontalRule(),
		clearFormatting: () => chain.unsetAllMarks().clearNodes(),
		undo: () => chain.undo(),
		redo: () => chain.redo()
	};
	const found = run[tool];
	return found ? found().run() : false;
}

/** A command of the menu of the table, by its name, on `chain`. */
function tableCommand(chain: Chain, name: string): Chain | null {
	switch (name) {
		case 'insertTable':
			return chain.insertTable({ rows: 3, cols: 3, withHeaderRow: true });
		case 'addRowBefore':
			return chain.addRowBefore();
		case 'addRowAfter':
			return chain.addRowAfter();
		case 'deleteRow':
			return chain.deleteRow();
		case 'addColumnBefore':
			return chain.addColumnBefore();
		case 'addColumnAfter':
			return chain.addColumnAfter();
		case 'deleteColumn':
			return chain.deleteColumn();
		case 'toggleHeaderRow':
			return chain.toggleHeaderRow();
		case 'deleteTable':
			return chain.deleteTable();
		default:
			return null;
	}
}

/** Whether the tool shows pressed where the cursor is. */
function pressed(editor: Editor, tool: string): boolean {
	if (tool.startsWith('align')) {
		return alignment(editor) === tool.slice('align'.length).toLowerCase();
	}
	return editor.isActive(tool);
}

/** The color of the text, or behind it, where the cursor is: a class of its palette, or none. */
function colorAt(rich: RichEditor, tool: string): string {
	const mark = tool === 'textColor' ? 'textColor' : 'textBackground';
	const palette = tool === 'textColor' ? rich.options.colors : rich.options.backgrounds;
	const color = rich.editor.getAttributes(mark).color;
	return typeof color === 'string' && palette.includes(color) ? color : '';
}

/** Shows whether a tool, or an item of a menu, can act where the cursor is. */
function enable(element: HTMLElement, can: boolean): void {
	element.setAttribute('aria-disabled', String(!can));
}

/** Shows which items of the menu of a tool can act, and the tool as one that can while any of them can. */
function enableItems(button: HTMLButtonElement, items: HTMLElement[], can: (item: HTMLElement) => boolean): void {
	for (const item of items) {
		enable(item, can(item));
	}
	enable(button, items.some((item) => item.getAttribute('aria-disabled') !== 'true'));
}

/** Shows the tools as the text is where the cursor is: pressed, or not, and whether they can run. */
function refresh(rich: RichEditor): void {
	const editor = rich.editor;
	for (const button of [...tools(rich.toolbar), ...tools(rich.bubble)]) {
		const tool = button.dataset.tool ?? '';
		if (button.hasAttribute('data-extension')) {
			const own = ownTool(rich, tool);
			const active = ask(rich, own?.active) === true;
			if (button.hasAttribute('aria-pressed')) {
				button.setAttribute('aria-pressed', String(active));
			}
			showState(rich, button, 'rich-text-tool-active', active);
			enable(button, own !== undefined && (own.enabled === null || ask(rich, own.enabled) === true));
			continue;
		}
		if (button.hasAttribute('aria-pressed')) {
			const active = pressed(editor, tool);
			button.setAttribute('aria-pressed', String(active));
			showState(rich, button, 'rich-text-tool-active', active);
		}
		if (tool === 'heading') {
			const level = [1, 2, 3, 4, 5, 6].find((each) => editor.isActive('heading', { level: each })) ?? 0;
			const items = Array.from(button.parentElement?.querySelectorAll<HTMLElement>('[data-level]') ?? []);
			for (const item of items) {
				checkItem(rich, item, item.dataset.level === String(level));
			}
			const label = button.querySelector('.antilia-rich-text-tool-label');
			const current = items.find((item) => item.dataset.level === String(level));
			if (label && current) {
				label.textContent = current.textContent;
			}
			enableItems(button, items, (item) => {
				const each = Number(item.dataset.level);
				return each === 0
					? editor.isActive('paragraph') || editor.can().chain().setParagraph().run()
					: each === level || editor.can().chain().setHeading({ level: each }).run();
			});
		} else if (tool === 'codeBlock' && button.hasAttribute('aria-haspopup')) {
			const inBlock = editor.isActive('codeBlock');
			const language = inBlock ? String(editor.getAttributes('codeBlock').language ?? '') : null;
			const items = Array.from(button.parentElement?.querySelectorAll<HTMLElement>('.antilia-rich-text-menu-item') ?? []);
			for (const item of items) {
				checkItem(rich, item, 'language' in item.dataset ? item.dataset.language === language : !inBlock);
			}
			showState(rich, button, 'rich-text-tool-active', inBlock);
			const block = inBlock || editor.can().chain().setCodeBlock().run();
			const paragraph = !inBlock || editor.can().chain().setParagraph().run();
			enableItems(button, items, (item) => ('language' in item.dataset ? block : paragraph));
		} else if (tool === 'textColor' || tool === 'textBackground') {
			const color = colorAt(rich, tool);
			const bar = button.querySelector('.antilia-rich-text-tool-bar');
			if (bar) {
				bar.className = color ? `antilia-rich-text-tool-bar ${color}` : 'antilia-rich-text-tool-bar';
			}
			if (color) {
				button.dataset.color = color;
			} else {
				delete button.dataset.color;
			}
			for (const item of button.parentElement?.querySelectorAll<HTMLElement>('[data-color]') ?? []) {
				if (item !== button) {
					checkItem(rich, item, item.dataset.color === color);
				}
			}
			enable(button, color !== '' || editor.can().chain().setMark(tool, {}).run());
		} else if (tool === 'link') {
			const linked = editor.isActive('link');
			showState(rich, button, 'rich-text-tool-active', linked);
			enable(button, linked || editor.can().chain().setMark('link', {}).run());
		} else if (tool === 'table') {
			const items = Array.from(button.parentElement?.querySelectorAll<HTMLElement>('[data-command]') ?? []);
			enableItems(button, items, (item) => {
				const name = item.dataset.command ?? '';
				return !(name === 'insertTable' && editor.isActive('table'))
					&& tableCommand(editor.can().chain(), name)?.run() === true;
			});
		} else if (tool === 'image') {
			showState(rich, button, 'rich-text-tool-active', editor.isActive('image'));
		} else if (tool === 'images' || tool === 'attachments') {
			const listed = tool === 'images' ? imagesOf(rich) : attachmentsOf(rich);
			enable(button, listed.length > 0);
		} else if (!INSERTING_TOOLS.has(tool)) {
			enable(button, command(editor, tool, true));
		}
	}
	count(rich);
}

/** Shows the characters and the words below the text. */
function count(rich: RichEditor): void {
	const status = rich.status;
	const counter = rich.editor.storage.characterCount;
	if (!status || rich.options.count === null || !counter?.characters || !counter.words) {
		return;
	}
	const characters = counter.characters();
	const words = counter.words();
	const texts = rich.options.count;
	const said = (characters === 1 ? texts.character : texts.characters).replace('{0}', String(characters));
	status.textContent = `${said} · ${(words === 1 ? texts.word : texts.words).replace('{0}', String(words))}`;
	status.classList.toggle('antilia-rich-text-status-full', rich.options.limit !== null && characters >= rich.options.limit);
	status.hidden = false;
}

/** The menu or the form of a tool that opens one. */
function popupOf(button: HTMLButtonElement): HTMLElement | null {
	const next = button.nextElementSibling;
	return next instanceof HTMLElement && next.classList.contains('antilia-rich-text-menu') ? next : null;
}

/** The items of a menu the keys move through. */
function itemsOf(popup: HTMLElement): HTMLElement[] {
	return Array.from(
		popup.querySelectorAll<HTMLElement>('.antilia-rich-text-menu-item, .antilia-rich-text-palette-color')
	).filter((item) => item.getAttribute('aria-disabled') !== 'true');
}

function close(rich: RichEditor, focusTool = false): void {
	const button = rich.open;
	if (!button) {
		return;
	}
	const popup = popupOf(button);
	if (popup) {
		popup.hidden = true;
	}
	button.setAttribute('aria-expanded', 'false');
	rich.open = null;
	const inBubble = rich.bubble?.contains(button) === true;
	if (inBubble) {
		placeBubble(rich);
	}
	if (focusTool && inBubble) {
		rich.editor.chain().focus().run();
	} else if (focusTool) {
		button.focus();
	}
}

/** Fills the form of a link or of an image with what is at the cursor. */
function fill(rich: RichEditor, tool: string, form: HTMLElement): void {
	const editor = rich.editor;
	const input = (field: string): HTMLInputElement | null =>
		form.querySelector<HTMLInputElement>(`input[data-field="${field}"]`);
	const error = form.querySelector<HTMLElement>('.antilia-rich-text-form-error');
	if (error) {
		error.hidden = true;
	}
	const remove = form.querySelector<HTMLButtonElement>('[data-action="remove"]');
	if (tool === 'link') {
		const attributes = editor.isActive('link') ? editor.getAttributes('link') : {};
		const href = input('href');
		const blank = input('blank');
		if (href) {
			href.value = typeof attributes.href === 'string' ? attributes.href : '';
			href.removeAttribute('aria-invalid');
		}
		if (blank) {
			blank.checked = attributes.target === '_blank';
		}
		if (remove) {
			remove.hidden = !editor.isActive('link');
		}
	} else {
		const selected = editor.isActive('image');
		const attributes = selected ? editor.getAttributes('image') : {};
		const src = input('src');
		const alt = input('alt');
		if (src) {
			src.value = typeof attributes.src === 'string' ? attributes.src : '';
			src.removeAttribute('aria-invalid');
		}
		if (alt) {
			alt.value = typeof attributes.alt === 'string' ? attributes.alt : '';
		}
		if (remove) {
			remove.hidden = !selected;
		}
	}
}

/** Opens the menu or the form of a tool; a menu at its item in force, or at its last one. */
function openPopup(rich: RichEditor, button: HTMLButtonElement, last = false): void {
	const popup = popupOf(button);
	if (!popup) {
		return;
	}
	close(rich);
	const tool = button.dataset.tool ?? '';
	if ('own' in popup.dataset) {
		if (!fillOwn(rich, tool, popup)) {
			return;
		}
	} else if (tool === 'link' || tool === 'image') {
		fill(rich, tool, popup);
	} else if (popup.dataset.list) {
		fillList(rich, popup);
	} else if (tool === 'storedImage') {
		const query = popup.querySelector<HTMLInputElement>('input[data-field="query"]');
		if (query) {
			query.value = '';
		}
		findStored(rich, popup);
	} else if (tool === 'textColor' || tool === 'textBackground') {
		fillRecent(popup, tool);
	}
	for (const status of popup.querySelectorAll<HTMLElement>('.antilia-rich-text-form-status')) {
		status.hidden = true;
	}
	popup.hidden = false;
	button.setAttribute('aria-expanded', 'true');
	rich.open = button;
	placeBubble(rich);
	within(rich, popup);
	const items = itemsOf(popup);
	const target =
		popup.querySelector<HTMLElement>('input') ??
		(last ? items.at(-1) : items.find((item) => item.getAttribute('aria-checked') === 'true')) ??
		items[0];
	target?.focus();
}

/** Moves a menu opened left as far as it passes the editor's right edge, never past its left one. */
function within(rich: RichEditor, popup: HTMLElement): void {
	popup.style.removeProperty('left');
	const edge = rich.host.getBoundingClientRect();
	const box = popup.getBoundingClientRect();
	const shift = Math.min(Math.max(box.right - edge.right, 0), Math.max(box.left - edge.left, 0));
	if (Number.isFinite(shift) && shift > 0) {
		popup.style.setProperty('left', `${-Math.round(shift)}px`);
	}
}

/** Applies the form of a link: the link at the cursor, or one inserted, to an address the server takes. */
function applyLink(rich: RichEditor, form: HTMLElement): boolean {
	const input = form.querySelector<HTMLInputElement>('input[data-field="href"]');
	const blank = form.querySelector<HTMLInputElement>('input[data-field="blank"]')?.checked ?? false;
	let href = input?.value.trim() ?? '';
	const chain = rich.editor.chain().focus().extendMarkRange('link');
	if (href === '') {
		return chain.unsetLink().run();
	}
	if (!/^[A-Za-z][A-Za-z0-9+.-]*:/.test(href) && /^[^/?#.\s]+\.[^/\s]+/.test(href) && !href.startsWith('.')) {
		href = `https://${href}`;
	}
	if (!safeUrl(href)) {
		return false;
	}
	const attributes = { href, target: blank ? '_blank' : null };
	if (rich.editor.state.selection.empty && !rich.editor.isActive('link')) {
		return rich.editor
			.chain()
			.focus()
			.insertContent({ type: 'text', text: href, marks: [{ type: 'link', attrs: attributes }] })
			.run();
	}
	return chain.setLink(attributes).run();
}

/** Applies the form of an image: the image selected, or one inserted, from an address the server takes. */
function applyImage(rich: RichEditor, form: HTMLElement): boolean {
	const src = form.querySelector<HTMLInputElement>('input[data-field="src"]')?.value.trim() ?? '';
	const alt = form.querySelector<HTMLInputElement>('input[data-field="alt"]')?.value.trim() ?? '';
	const allowed = rich.options.otherSites ? safeUrl(src) && !/^mailto:/i.test(src) : siteUrl(src);
	if (!allowed) {
		return false;
	}
	const attributes = { src, alt: alt === '' ? null : alt };
	const chain = rich.editor.chain().focus();
	return rich.editor.isActive('image') ? chain.updateAttributes('image', attributes).run() : chain.setImage(attributes).run();
}

/** A button of a form of a link or of an image, or Enter in one of its fields. */
function formAction(rich: RichEditor, form: HTMLElement, action: string): void {
	const tool = rich.open?.dataset.tool ?? '';
	if (action === 'dialog') {
		openUploads(rich, form.querySelector<HTMLElement>('[data-upload]')?.dataset.upload === 'attachment' ? 'attachment' : 'image');
		return;
	}
	if (action === 'cancel') {
		close(rich);
		rich.editor.chain().focus().run();
		return;
	}
	if (action === 'remove') {
		close(rich);
		const chain = rich.editor.chain().focus();
		(tool === 'link' ? chain.extendMarkRange('link').unsetLink() : chain.deleteSelection()).run();
		return;
	}
	const applied = tool === 'link' ? applyLink(rich, form) : applyImage(rich, form);
	if (applied) {
		close(rich);
		rich.editor.chain().focus().run();
		return;
	}
	const field = form.querySelector<HTMLInputElement>('input.antilia-rich-text-form-input');
	field?.setAttribute('aria-invalid', 'true');
	const error = form.querySelector<HTMLElement>('.antilia-rich-text-form-error');
	if (error) {
		error.hidden = false;
	}
	field?.focus();
}

/** An item of a menu: a text style, a color, or a command of the table. */
function choose(rich: RichEditor, item: HTMLElement): void {
	if (item.getAttribute('aria-disabled') === 'true') {
		return;
	}
	const tool = rich.open?.dataset.tool ?? '';
	const chain = rich.editor.chain().focus();
	if (tool === 'heading') {
		const level = Number(item.dataset.level);
		(level >= 1 && level <= 6 ? chain.setHeading({ level }) : chain.setParagraph()).run();
	} else if (tool === 'textColor' || tool === 'textBackground') {
		const color = item.dataset.color ?? '';
		const palette = tool === 'textColor' ? rich.options.colors : rich.options.backgrounds;
		if (palette.includes(color)) {
			rememberColor(tool, color);
			chain.setMark(tool, { color }).run();
		} else {
			chain.unsetMark(tool).run();
		}
	} else if (tool === 'codeBlock') {
		const language = item.dataset.language ?? '';
		const attributes = { language: CODE_LANGUAGE.test(language) ? language : null };
		if (!('language' in item.dataset)) {
			chain.setParagraph().run();
		} else if (rich.editor.isActive('codeBlock')) {
			chain.updateAttributes('codeBlock', attributes).run();
		} else {
			chain.setCodeBlock(attributes).run();
		}
	} else if (tool === 'table') {
		tableCommand(chain, item.dataset.command ?? '')?.run();
	}
	close(rich);
}

/** A tool clicked: its command, or its menu or form opened or closed. */
function useTool(rich: RichEditor, button: HTMLButtonElement): void {
	if (button.getAttribute('aria-disabled') === 'true' && rich.open !== button) {
		return;
	}
	const tool = button.dataset.tool ?? '';
	if (button.hasAttribute('aria-haspopup')) {
		if (rich.open === button) {
			close(rich);
			rich.editor.chain().focus().run();
		} else {
			openPopup(rich, button);
		}
		return;
	}
	if (button.hasAttribute('data-extension')) {
		close(rich);
		ask(rich, ownTool(rich, tool)?.run);
		return;
	}
	if (tool === 'link') {
		const own = linkTool(rich);
		if (own) {
			openPopup(rich, own);
		}
		return;
	}
	close(rich);
	command(rich.editor, tool, false);
}

/** Places the bubble menu over the text selected, or at the cursor while its form is open; hides it where no format applies. */
function placeBubble(rich: RichEditor): void {
	const bubble = rich.bubble;
	if (!bubble) {
		return;
	}
	const selection = rich.editor.state.selection;
	const inside = rich.host.contains(document.activeElement);
	const form = rich.open !== null && bubble.contains(rich.open);
	const formats = selection instanceof TextSelection && !selection.empty && !rich.editor.isActive('codeBlock')
		&& rich.editor.state.doc.textBetween(selection.from, selection.to).length > 0;
	if (!form && (!formats || !inside || rich.open)) {
		bubble.hidden = true;
		return;
	}
	const view = rich.editor.view;
	const start = view.coordsAtPos(selection.from);
	const end = view.coordsAtPos(selection.to);
	const box = rich.host.getBoundingClientRect();
	const scroller = rich.content.getBoundingClientRect();
	if (!form && (end.bottom < scroller.top || start.top > scroller.bottom)) {
		bubble.hidden = true;
		return;
	}
	bubble.hidden = false;
	const width = bubble.offsetWidth;
	const height = bubble.offsetHeight;
	const middle = (Math.min(start.left, end.left) + Math.max(start.right, end.right)) / 2 - box.left;
	const left = Math.min(Math.max(middle - width / 2, 4), Math.max(box.width - width - 4, 4));
	let top = Math.min(start.top, end.top) - box.top - height - 6;
	if (top < scroller.top - box.top) {
		top = Math.max(start.bottom, end.bottom) - box.top + 6;
	}
	bubble.style.left = `${Math.round(left)}px`;
	bubble.style.top = `${Math.round(top)}px`;
}

/** The keys of a toolbar: the arrows, Home and End move along its tools. */
function toolbarKey(rich: RichEditor, bar: HTMLElement, event: KeyboardEvent): void {
	const all = tools(bar).filter((button) => button.offsetParent !== null);
	const at = all.indexOf(event.target as HTMLButtonElement);
	if (at < 0) {
		return;
	}
	const to = { ArrowRight: at + 1, ArrowLeft: at - 1, Home: 0, End: all.length - 1 }[event.key];
	if (to !== undefined) {
		event.preventDefault();
		const next = all[(to + all.length) % all.length];
		for (const button of all) {
			button.tabIndex = button === next ? 0 : -1;
		}
		next.focus();
	} else if ((event.key === 'ArrowDown' || event.key === 'ArrowUp') && all[at].hasAttribute('aria-haspopup')) {
		event.preventDefault();
		if (all[at].getAttribute('aria-disabled') !== 'true') {
			openPopup(rich, all[at], event.key === 'ArrowUp');
		}
	} else if (event.key === 'Escape') {
		event.preventDefault();
		rich.editor.chain().focus().run();
	}
}

/** The rows of a palette: its default, those of its grid, and the recent colors. */
function paletteRows(popup: HTMLElement): HTMLElement[][] {
	const rows = [Array.from(popup.querySelectorAll<HTMLElement>('.antilia-rich-text-palette-default'))];
	for (const grid of popup.querySelectorAll('.antilia-rich-text-palette-grid')) {
		const squares = Array.from(grid.querySelectorAll<HTMLElement>('.antilia-rich-text-palette-color'));
		for (let at = 0; at < squares.length; at += PALETTE_COLUMNS) {
			rows.push(squares.slice(at, at + PALETTE_COLUMNS));
		}
	}
	return rows;
}

/** The item of a menu a key moves to from `current`, if any. */
function itemByKey(popup: HTMLElement, current: HTMLElement, event: KeyboardEvent): HTMLElement | undefined {
	const items = itemsOf(popup);
	const at = items.indexOf(current);
	const palette = popup.classList.contains('antilia-rich-text-palette');
	const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
	if (event.key === 'Home') {
		return items[0];
	}
	if (event.key === 'End') {
		return items.at(-1);
	}
	if (step !== undefined) {
		const across = event.key === 'ArrowRight' || event.key === 'ArrowLeft';
		if (across && !palette) {
			return undefined;
		}
		if (palette && !across) {
			const rows = paletteRows(popup);
			const row = rows.findIndex((each) => each.includes(current));
			if (row >= 0) {
				const next = rows[(row + step + rows.length) % rows.length];
				return next[Math.min(rows[row].indexOf(current), next.length - 1)];
			}
		}
		return items[(at + step + items.length) % items.length];
	}
	if (event.key.length !== 1 || event.key === ' ' || event.ctrlKey || event.metaKey || event.altKey) {
		return undefined;
	}
	const letter = event.key.toLowerCase();
	return [...items.slice(at + 1), ...items.slice(0, at + 1)].find((item) =>
		(item.getAttribute('aria-label') ?? item.textContent ?? '').trim().toLowerCase().startsWith(letter)
	);
}

/** The keys of an open menu or form. */
function popupKey(rich: RichEditor, popup: HTMLElement, event: KeyboardEvent): void {
	if (event.key === 'Escape') {
		event.preventDefault();
		event.stopPropagation();
		close(rich, true);
		return;
	}
	if (popup.classList.contains('antilia-rich-text-picker') && storedKey(rich, popup, event)) {
		return;
	}
	if (popup.classList.contains('antilia-rich-text-form')) {
		if (event.key === 'Enter' && event.target instanceof HTMLInputElement && event.target.type !== 'checkbox') {
			event.preventDefault();
			formAction(rich, popup, 'apply');
		}
		return;
	}
	const next = itemByKey(popup, event.target as HTMLElement, event);
	if (next) {
		event.preventDefault();
		next.focus();
	} else if (event.key === 'Tab') {
		close(rich);
	}
}

function wire(rich: RichEditor): void {
	const host = rich.host;
	for (const bar of [rich.toolbar, rich.bubble]) {
		if (!bar) {
			continue;
		}
		const first = tools(bar)[0];
		if (first) {
			first.tabIndex = 0;
		}
		bar.addEventListener('mousedown', (event) => {
			// The selection stays in the text while a tool is pressed; a field of a form takes the focus.
			if (!(event.target instanceof HTMLInputElement)) {
				event.preventDefault();
			}
		});
		bar.addEventListener('click', (event) => {
			const target = event.target instanceof Element ? event.target : null;
			const action = target?.closest<HTMLElement>('[data-action]');
			const form = action?.closest<HTMLElement>('.antilia-rich-text-form');
			if (action && form) {
				formAction(rich, form, action.dataset.action ?? '');
				return;
			}
			const option = target?.closest<HTMLElement>('.antilia-rich-text-picker-option');
			if (option) {
				insertStored(rich, option);
				return;
			}
			const item = target?.closest<HTMLElement>('.antilia-rich-text-menu-item, .antilia-rich-text-palette-color');
			if (item?.closest('[data-list]')) {
				chooseListed(rich, item);
				return;
			}
			if (item?.closest('[data-own]')) {
				chooseOwn(rich, item);
				return;
			}
			if (item) {
				choose(rich, item);
				return;
			}
			const button = target?.closest<HTMLButtonElement>('button.antilia-rich-text-tool');
			if (button) {
				useTool(rich, button);
			}
		});
		bar.addEventListener('input', (event) => {
			const form = event.target instanceof HTMLInputElement && event.target.dataset.field === 'query'
				? event.target.closest<HTMLElement>('.antilia-rich-text-picker') : null;
			if (form) {
				findStored(rich, form);
			}
		});
		bar.addEventListener('keydown', (event) => {
			const popup = event.target instanceof Element ? event.target.closest<HTMLElement>('.antilia-rich-text-menu') : null;
			if (popup) {
				popupKey(rich, popup, event);
			} else {
				toolbarKey(rich, bar, event);
			}
		});
	}
	rich.content.addEventListener(
		'scroll',
		() => {
			if (!rich.scroll.shown()) {
				return;
			}
			placeBubble(rich);
			later(host, 'scroll');
			announce(host, 'antilia-rich-text-editor:scroll', { scroll: { ...rich.scroll.at() } });
		},
		{ passive: true }
	);
	// a press beside the text, below its last line, puts the cursor at its end
	rich.content.addEventListener('mousedown', (event) => {
		if (event.button === 0 && event.target === rich.content && rich.editor.isEditable) {
			event.preventDefault();
			rich.editor.chain().focus('end').run();
		}
	});
	// Escape, then Tab, leaves the editor, also where Tab indents a list or goes to a cell.
	let escaped = false;
	rich.content.addEventListener(
		'keydown',
		(event) => {
			if (event.key === 'Tab' && escaped) {
				event.stopPropagation();
			}
			if (event.key !== 'Shift') {
				escaped = event.key === 'Escape';
			}
		},
		true
	);
}

/** Shows the text of the text area in the editor, as its schema reads it. */
function takeText(rich: RichEditor): void {
	const { content, contentType } = contentOf(rich.options, rich.area.value);
	rich.editor.chain().setContent(content, { contentType }).run();
}

/** The document of `text`, as the editor shows it. */
function documentOf(editor: Editor, options: Options, text: string): PmNode {
	return options.features.has('table') ? boundTables(readDocument(editor, options, text)) : readDocument(editor, options, text);
}

/** The document of `text`, as the editor's schema reads it. */
function readDocument(editor: Editor, options: Options, text: string): PmNode {
	if (options.format === 'json') {
		try {
			return editor.schema.nodeFromJSON(jsonOf(text));
		} catch {
			return editor.schema.nodeFromJSON(EMPTY_DOCUMENT);
		}
	}
	if (options.format === 'markdown' && editor.markdown && text.trim()) {
		return editor.schema.nodeFromJSON(editor.markdown.parse(text));
	}
	return SchemaParser.fromSchema(editor.schema).parse(elementFromString(text));
}

/** Whether the text differs from the one last saved. */
function isModified(rich: RichEditor): boolean {
	return !rich.editor.state.doc.eq(rich.savedDoc) && textOf(rich.editor, rich.options) !== rich.saved;
}

/** Tells whether the text has changes not saved, as data-modified on the editor's element. */
function showModified(rich: RichEditor): void {
	const modified = isModified(rich);
	const told = rich.host.getAttribute(MODIFIED_ATTRIBUTE) === 'true';
	rich.host.setAttribute(MODIFIED_ATTRIBUTE, String(modified));
	if (told !== modified) {
		// The tabs count the changes of their panels again.
		rich.area.dispatchEvent(new Event('input', { bubbles: true }));
		announce(rich.host, 'antilia-rich-text-editor:modified', { modified });
	}
}

/** The server saved the text of the editor `key`, which it gives. */
function savedCall(key: unknown, text: unknown): void {
	if (typeof key !== 'string' || key === '' || key.length > MOST_KEY || typeof text !== 'string') {
		return;
	}
	const escaped = CSS.escape(key);
	const host = document.querySelector<HTMLElement>(`${HOST}[${KEY_ATTRIBUTE}="${escaped}"], ${HOST}[id="${escaped}"]`);
	const rich = host && editors.get(host);
	if (rich) {
		rich.saved = text;
		rich.savedDoc = documentOf(rich.editor, rich.options, text);
		showModified(rich);
	}
}

/** Shows the text last saved again, or the one the page was written with, as the user dropped the changes. */
function restore(host: HTMLElement): void {
	const rich = editors.get(host);
	if (!rich) {
		return;
	}
	const { area } = rich;
	area.value = rich.saved;
	const text = area.value;
	if (text !== rich.written) {
		takeText(rich);
		// As it was saved, not as the editor writes it.
		area.value = text;
		rich.written = text;
		announce(host, 'antilia-rich-text-editor:discard');
	}
}

function draw(host: HTMLElement): void {
	if (editors.has(host)) {
		return;
	}
	const area = host.querySelector<HTMLTextAreaElement>(':scope > textarea.antilia-rich-text-editor-loading');
	const content = host.querySelector<HTMLElement>(':scope > .antilia-rich-text-scroller > .antilia-rich-text-content');
	const options = optionsOf(host);
	const own = options && ownOf(host, options);
	if (!area || !content || !options || !own) {
		return;
	}
	const extensions = [...extensionsOf(options, own), ...Array.from(own.values(), (each) => each.extensions).flat()];
	const text = area.value;
	const shown = shownOf(host);
	const writable = !options.readOnly && !options.disabled;
	const name = nameOf(area, options);
	const textId = host.id ? `${host.id}-written` : '';
	const attributes: Record<string, string> = {
		...(textId ? { id: textId } : {}),
		class: 'antilia-rich-text-text',
		role: 'textbox',
		'aria-multiline': 'true'
	};
	if (name) {
		attributes['aria-label'] = name;
	}
	if (!writable) {
		attributes['aria-readonly'] = 'true';
	}
	if (options.spellcheck !== null) {
		attributes.spellcheck = String(options.spellcheck);
	}
	if (options.language) {
		attributes.lang = options.language;
	}
	let rich: RichEditor | null = null;
	const editor = new Editor({
		// put on the page below, its tables bounded: the view of a table makes an element for each column asked for
		element: null,
		extensions: (writable && aidsOf(options) ? [...extensions, writingAids(() => rich)] : extensions) as never[],
		...contentOf(options, text),
		editable: writable,
		injectCSS: false,
		editorProps: {
			attributes,
			handleKeyDown: (_view: unknown, event: KeyboardEvent) => {
				if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === 's') {
					event.preventDefault();
					announce(host, 'antilia-rich-text-editor:save');
					send(host, 'rich-text-save');
					return true;
				}
				return writable && rich !== null && toolKey(rich, event);
			},
			handleDrop: (_view: unknown, event: DragEvent, _slice: unknown, moved: boolean) => {
				const files = filesOf(event.dataTransfer);
				if (moved || !rich || !files.length || !(rich.options.images || rich.options.attachments)) {
					return false;
				}
				event.preventDefault();
				const at = rich.editor.view.posAtCoords({ left: event.clientX, top: event.clientY });
				void intoText(rich, files, at?.pos ?? rich.editor.state.selection.from);
				return true;
			},
			handlePaste: (_view: unknown, event: ClipboardEvent) => {
				const files = filesOf(event.clipboardData);
				if (!rich || !files.length || !(rich.options.images || rich.options.attachments)) {
					return false;
				}
				// a program of documents puts a picture of what was copied beside its HTML
				const html = event.clipboardData?.getData('text/html');
				if (html && !onlyPicture(html)) {
					return false;
				}
				event.preventDefault();
				void intoText(rich, files, rich.editor.state.selection.from);
				return true;
			},
			transformPastedHTML: (html: string) => {
				const seen = counted();
				if (rich) {
					rich.pasted = seen;
				}
				return withoutInlineAttributes(html, seen.handlers);
			},
			clipboardParser: {
				parseSlice: (pasted: ParentNode, how: unknown) => {
					stylesToElements(pasted);
					if (rich?.pasted) {
						countPasted(pasted, safeUrl, rich.pasted);
					}
					return SchemaParser.fromSchema(editor.schema).parseSlice(pasted, how);
				}
			},
			transformPasted: (slice: PastedSlice) => {
				if (rich?.pasted) {
					tellPasteLost(rich, rich.pasted, slice);
					rich.pasted = null;
				}
				return slice;
			}
		},
		onUpdate: () => {
			if (rich) {
				area.value = textOf(rich.editor, rich.options);
				rich.written = area.value;
				showModified(rich);
				if (!rich.pasting) {
					notice(rich, '');
				}
				later(host, 'text');
				announce(host, 'antilia-rich-text-editor:text', { text: area.value });
			}
		},
		onSelectionUpdate: ({ transaction }: { transaction: { docChanged: boolean } }) => {
			if (rich && !transaction.docChanged) {
				later(host, 'selection');
				const { anchor, head } = rich.editor.state.selection;
				announce(host, 'antilia-rich-text-editor:select', { selection: { anchor, head } });
			}
		},
		onTransaction: () => {
			if (rich) {
				refresh(rich);
				placeBubble(rich);
			}
		}
	});
	const bounded = options.features.has('table') ? tablesBounded(editor.state) : null;
	if (bounded) {
		editor.view.updateState(editor.state.apply(bounded));
	}
	editor.mount(content);
	area.classList.replace('antilia-rich-text-editor-loading', 'antilia-rich-text-editor-field');
	area.classList.add(...(options.classes.get('rich-text-editor-field') ?? []));
	area.tabIndex = -1;
	area.setAttribute('aria-hidden', 'true');
	// a click on a label of the text area comes to it as one of its own
	area.addEventListener('click', () => editor.view.focus());
	host.classList.add(DRAWN, ...(options.classes.get('rich-text-editor') ?? []));
	const saved = host.getAttribute(SAVED_ATTRIBUTE) ?? area.defaultValue;
	const toolbar = host.querySelector<HTMLElement>(':scope > .antilia-rich-text-toolbar');
	const bubble = host.querySelector<HTMLElement>(':scope > .antilia-rich-text-bubble');
	if (toolbar) {
		toolbar.hidden = false;
		if (textId) {
			toolbar.setAttribute('aria-controls', textId);
		}
	}
	rich = {
		own,
		editor,
		host,
		area,
		written: text,
		saved,
		savedDoc: saved === text ? editor.state.doc : documentOf(editor, options, saved),
		content,
		scroll: keepScroll(content, { top: shown.top, left: shown.left }, (restore) => window.requestAnimationFrame(restore)),
		toolbar,
		bubble,
		status: host.querySelector<HTMLElement>(':scope > .antilia-rich-text-status'),
		options,
		text: textOf(editor, options),
		sent: '',
		heard: textOf(editor, options),
		left: '',
		timer: 0,
		focused: false,
		entered: null,
		open: null,
		uploads: new Set(),
		messageTimer: 0,
		finding: 0,
		found: 0,
		dialog: null,
		scaling: null,
		choosing: null,
		pasted: null,
		pasting: false,
		aids: writable && aidsOf(options)
			? {
				checked: new Map(),
				ignored: new Set(),
				timer: 0,
				asking: false,
				again: false,
				popover: null,
				suggesting: null,
				dismissed: -1,
				listId: `${host.id || 'antilia-rich-text'}-suggestions`
			}
			: null
	};
	editors.set(host, rich);
	showModified(rich);
	const taking = rich;
	onWritten(area, () => taking.written, () => takeText(taking));
	scheduleCheck(rich, 0);
	if (shown.anchor > 0 || shown.head > 0) {
		const doc = editor.state.doc;
		const size = doc.content.size;
		const selection = TextSelection.between(
			doc.resolve(Math.min(shown.anchor, size)),
			doc.resolve(Math.min(shown.head, size))
		);
		editor.view.dispatch(editor.state.tr.setSelection(selection));
	}
	wire(rich);
	wireUploads(rich);
	nameKeys(rich);
	refresh(rich);
	const drawn = rich;
	drawn.sent = fieldsOf(drawn).key;
	window.requestAnimationFrame(() => {
		drawn.scroll.restore();
		drawn.sent = fieldsOf(drawn).key;
	});
	announce(host, 'antilia-rich-text-editor:text', { text: textOf(editor, options) });
}

/** Where an image or a file goes while it uploads: the marks drawn in the text, by the upload's id. */
const UPLOADING = new PluginKey('antiliaUploading');

/** How long a message of the uploads stays above the text, in milliseconds. */
const MESSAGE_MILLIS = 8000;

/** How long the search of the images kept waits for the user to stop typing, in milliseconds. */
const FIND_WAIT = 250;

/** How many of a picture's first bytes its type and its size are read from. */
const HEAD_BYTES = 1024 * 1024;

/** The types a picture scaled down is written in, else PNG. */
const SCALED_TYPES = ['image/png', 'image/jpeg', 'image/webp'];

type Kind = 'image' | 'attachment';

/** What the server answered for an upload it kept. */
interface Answered {
	url: string;
	grant: string;
	kind: string;
	size: string;
}

/** An image or a file uploading, uploaded, or refused. */
interface Upload {
	id: number;
	kind: Kind;
	file: File;
	xhr: XMLHttpRequest | null;
	answered: Answered | null;
	/** Why it was refused, or failed; null while it uploads or once uploaded. */
	refused: string | null;
	permanent: boolean;
	/** Its line in the dialog of the uploads. */
	row: HTMLElement | null;
	/** The picture it takes the place of, else null. */
	replaces: Replaced | null;
}

/** A picture an upload takes the place of: its address, and the text the new one takes. */
interface Replaced {
	src: string;
	alt: string | null;
}

/** A batch of uploads going into the text in their order, each where its mark stands. */
interface Batch {
	uploads: Upload[];
}

/** The dialog of the uploads open, and what it uploaded. */
interface UploadDialog {
	kind: Kind;
	element: HTMLElement;
	uploads: Upload[];
}

let uploadIds = 0;

/** The text `name` of the editor's template of texts, `{0}`, `{1}` replaced by `values`. */
function say(rich: RichEditor, name: string, ...values: unknown[]): string {
	const template = rich.host.querySelector<HTMLTemplateElement>(':scope > template.antilia-rich-text-texts');
	const item = template?.content.querySelector(`li[data-text="${name}"]`);
	return (item?.textContent ?? '').replace(/\{(\d+)\}/g, (match, index: string) =>
		Number(index) < values.length ? String(values[Number(index)]) : match);
}

function meta(name: string): string | null {
	return document.querySelector(`meta[name="${name}"]`)?.getAttribute('content') || null;
}

function sameOrigin(url: string | null): URL | null {
	if (!url) {
		return null;
	}
	try {
		const resolved = new URL(url, document.baseURI);
		return resolved.origin === window.location.origin ? resolved : null;
	} catch {
		return null;
	}
}

/** The URL of a resource of the editor, with the page's state. */
function resourceOf(rich: RichEditor, name: string): URL | null {
	const address = sameOrigin(rich.host.getAttribute(`data-antilia-rich-text-${name}`));
	const state = meta('bails-state');
	if (address && state) {
		address.searchParams.set('s', state);
	}
	return address;
}

function element<K extends keyof HTMLElementTagNameMap>(tag: K, className?: string, text?: string): HTMLElementTagNameMap[K] {
	const made = document.createElement(tag);
	if (className) {
		made.className = className;
	}
	if (text !== undefined) {
		made.textContent = text;
	}
	return made;
}

/** A cross of 24 by 24, hidden from assistive technology. */
function cross(): SVGSVGElement {
	const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
	for (const [name, value] of Object.entries({ viewBox: '0 0 24 24', width: '1em', height: '1em', fill: 'none',
		stroke: 'currentColor', 'stroke-width': '2', 'stroke-linecap': 'round', 'aria-hidden': 'true', focusable: 'false' })) {
		svg.setAttribute(name, value);
	}
	const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
	path.setAttribute('d', 'M6 6l12 12M18 6 6 18');
	svg.append(path);
	return svg;
}

/** A bar of the share of a file sent, and the function setting it, from 0 to 1. */
function progressBar(): { bar: HTMLElement; set: (share: number) => void } {
	const bar = element('span', 'antilia-rich-text-progress');
	bar.setAttribute('role', 'progressbar');
	bar.setAttribute('aria-valuemin', '0');
	bar.setAttribute('aria-valuemax', '100');
	bar.append(element('span', 'antilia-rich-text-progress-fill'));
	return {
		bar,
		set: (share: number) => {
			const clamped = Math.min(1, Math.max(0, Number.isFinite(share) ? share : 0));
			bar.setAttribute('aria-valuenow', String(Math.round(clamped * 100)));
			bar.style.setProperty('--antilia-rich-text-progress', clamped.toFixed(3));
		}
	};
}

/** Shows `lines` above the text for a while; none hides it. */
function message(rich: RichEditor, lines: string[]): void {
	const line = rich.host.querySelector<HTMLElement>(':scope > .antilia-rich-text-message');
	if (!line) {
		return;
	}
	window.clearTimeout(rich.messageTimer);
	line.textContent = lines.join(' ');
	line.hidden = lines.length === 0;
	if (lines.length) {
		rich.messageTimer = window.setTimeout(() => {
			line.hidden = true;
			line.textContent = '';
		}, MESSAGE_MILLIS);
	}
}

/** Tells the server of uploads, each by what its answer granted. */
function tell(rich: RichEditor, told: { grant: string; permanent?: boolean; dropped?: boolean }[]): void {
	if (told.length) {
		window.Bails?.fire(rich.host, 'rich-text-uploaded', { uploads: JSON.stringify(told) });
	}
}

/** Posts a file to the editor's resource of its kind, telling the share sent; resolves to what the server answered. */
function post(rich: RichEditor, upload: Upload, progress: (share: number) => void): Promise<Answered> {
	return new Promise((resolve, reject) => {
		const address = resourceOf(rich, upload.kind);
		if (!address) {
			reject(new Error(''));
			return;
		}
		const body = new FormData();
		body.append('file', upload.file, upload.file.name);
		const xhr = new XMLHttpRequest();
		upload.xhr = xhr;
		xhr.upload.addEventListener('progress', (event) => {
			if (event.lengthComputable && event.total > 0) {
				progress(event.loaded / event.total);
			}
		});
		xhr.addEventListener('load', () => {
			upload.xhr = null;
			let answer: Record<string, unknown> = {};
			try {
				answer = JSON.parse(xhr.responseText) as Record<string, unknown>;
			} catch {
				answer = {};
			}
			const text = (name: string) => (typeof answer[name] === 'string' ? answer[name] as string : '');
			if (xhr.status >= 200 && xhr.status < 300 && text('url') && text('grant')) {
				resolve({ url: text('url'), grant: text('grant'), kind: text('kind'), size: text('size') });
			} else {
				reject(new Error(text('error')));
			}
		});
		const lost = () => {
			upload.xhr = null;
			reject(new Error(''));
		};
		xhr.addEventListener('error', lost);
		xhr.addEventListener('timeout', lost);
		xhr.addEventListener('abort', () => {
			upload.xhr = null;
			reject(new DOMException('canceled', 'AbortError'));
		});
		xhr.open('POST', address.href);
		xhr.setRequestHeader('Accept', 'application/json');
		const token = meta('bails-token');
		if (token) {
			xhr.setRequestHeader('Bails-Token', token);
		}
		xhr.send(body);
	});
}

function canceled(error: unknown): boolean {
	return error instanceof DOMException && error.name === 'AbortError';
}

/** The files to upload, those too large to scale down, and why the others are left out. */
interface Checked {
	files: File[];
	big: { file: File; type: string; width: number; height: number }[];
	problems: string[];
}

/** The extension of a file's name, in lowercase. */
function extensionOf(file: File): string {
	return (/\.([^.]+)$/.exec(file.name)?.[1] ?? '').toLowerCase();
}

/** Checks files against the limits of their kind, as the server checks them again. */
async function check(rich: RichEditor, kind: Kind, files: File[]): Promise<Checked> {
	const checked: Checked = { files: [], big: [], problems: [] };
	const images = rich.options.images;
	const attachments = rich.options.attachments;
	const most = kind === 'image' ? images?.maxCount : attachments?.maxCount;
	if (most && files.length > most) {
		checked.problems.push(say(rich, kind === 'image' ? 'upload-too-many' : 'attach-too-many', most, files.length - most));
		files = files.slice(0, most);
	}
	for (const file of files) {
		const name = file.name || say(rich, kind === 'image' ? 'the-image' : 'the-file');
		if (kind === 'attachment' && attachments) {
			const extension = extensionOf(file);
			const known = attachments.formats.some((format) =>
				format.extension === extension || (file.type !== '' && format.mime === file.type));
			if (!known) {
				checked.problems.push(say(rich, 'attachment-type', name, attachments.names));
			} else if (file.size > attachments.maxSize) {
				checked.problems.push(say(rich, 'upload-too-large', name, attachments.maxSizeText));
			} else {
				checked.files.push(file);
			}
			continue;
		}
		if (!images) {
			continue;
		}
		const head = new Uint8Array(await file.slice(0, HEAD_BYTES).arrayBuffer());
		const type = imageType(head);
		if (!type || !images.types.includes(type)) {
			if (images.own.length === 0) {
				checked.problems.push(say(rich, 'upload-type', name, images.names));
			} else if (file.size > images.maxSize) {
				checked.problems.push(say(rich, 'upload-too-large', name, images.maxSizeText));
			} else {
				checked.files.push(file); // perhaps of a type of the application's own: the server tells
			}
			continue;
		}
		const size = images.maxWidth && images.maxHeight ? imageSize(head, type) : null;
		const tooBig = size && images.maxWidth && images.maxHeight &&
			(size.width > images.maxWidth || size.height > images.maxHeight);
		if (size && tooBig && images.scaling) {
			checked.big.push({ file, type, width: size.width, height: size.height });
		} else if (images.maxWidth && images.maxHeight && (!size || tooBig)) {
			checked.problems.push(say(rich, 'upload-too-big', name, size ? `${size.width} × ${size.height}` : '?',
				`${images.maxWidth} × ${images.maxHeight}`));
		} else if (file.size > images.maxSize) {
			checked.problems.push(say(rich, 'upload-too-large', name, images.maxSizeText));
		} else {
			checked.files.push(file);
		}
	}
	return checked;
}

/** The size a picture of `width` by `height` is scaled down to, within the limits. */
function scaledSize(rich: RichEditor, width: number, height: number): { width: number; height: number } {
	const images = rich.options.images;
	const factor = Math.min(1, (images?.maxWidth ?? width) / width, (images?.maxHeight ?? height) / height);
	return { width: Math.max(1, Math.floor(width * factor)), height: Math.max(1, Math.floor(height * factor)) };
}

/** A picture scaled down by the browser, in its type when the browser writes it, else in PNG; null when it fails. */
async function scaleDown(rich: RichEditor, big: Checked['big'][number]): Promise<File | null> {
	const size = scaledSize(rich, big.width, big.height);
	try {
		const bitmap = await createImageBitmap(big.file);
		const canvas = document.createElement('canvas');
		canvas.width = size.width;
		canvas.height = size.height;
		canvas.getContext('2d')?.drawImage(bitmap, 0, 0, size.width, size.height);
		bitmap.close();
		const wanted = SCALED_TYPES.includes(big.type) ? big.type : 'image/png';
		const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, wanted, 0.92));
		if (!blob) {
			return null;
		}
		const extension = { 'image/png': 'png', 'image/jpeg': 'jpg', 'image/webp': 'webp' }[blob.type] ?? 'png';
		return new File([blob], big.file.name.replace(/\.[^.]*$/, '') + '.' + extension, { type: blob.type });
	} catch {
		return null;
	}
}

function dialogOf(rich: RichEditor, name: string): HTMLElement | null {
	return rich.host.querySelector<HTMLElement>(`:scope > [data-dialog="${name}"]`);
}

function openDialog(dialog: HTMLElement): void {
	const overlay = dialog.querySelector<HTMLElement>('.modal-dialog-overlay');
	if (overlay && !overlay.matches(':popover-open')) {
		overlay.hidden = false;
		overlay.showPopover();
	}
	(dialog.querySelector<HTMLElement>('[data-action="choose"], [data-action="upload"]') ??
		dialog.querySelector<HTMLElement>('.modal-dialog'))?.focus();
}

function closeDialog(rich: RichEditor, dialog: HTMLElement): void {
	const overlay = dialog.querySelector<HTMLElement>('.modal-dialog-overlay');
	if (overlay?.matches(':popover-open')) {
		overlay.hidePopover();
	}
	if (overlay) {
		overlay.hidden = true;
	}
	rich.editor.chain().focus().run();
}

/** Asks which pictures too large to scale down: resolves to those scaled, none when the user cancels. */
function askScale(rich: RichEditor, big: Checked['big']): Promise<File[]> {
	const dialog = dialogOf(rich, 'scale');
	const list = dialog?.querySelector<HTMLElement>('.antilia-rich-text-scale-list');
	if (!dialog || !list) {
		return Promise.resolve([]);
	}
	const boxes = big.map((each) => {
		const item = element('li');
		const label = element('label', list.dataset['checkClass']);
		const box = element('input', list.dataset['checkboxClass']);
		box.type = 'checkbox';
		box.checked = true;
		const size = scaledSize(rich, each.width, each.height);
		label.append(box, document.createTextNode(say(rich, 'scale-down', each.file.name, `${size.width} × ${size.height}`)),
			document.createTextNode(' '), element('span', 'antilia-rich-text-scale-size', `${each.width} × ${each.height}`));
		item.append(label);
		return { item, box, each };
	});
	list.replaceChildren(...boxes.map((box) => box.item));
	return new Promise((resolve) => {
		rich.scaling = async (upload: boolean) => {
			rich.scaling = null;
			closeDialog(rich, dialog);
			if (!upload) {
				resolve([]);
				return;
			}
			const files: File[] = [];
			for (const { box, each } of boxes) {
				const file = box.checked ? await scaleDown(rich, each) : null;
				if (file) {
					files.push(file);
				}
			}
			resolve(files);
		};
		openDialog(dialog);
	});
}

/** Checks files, has those too large scaled down as the user says, and answers those to upload and the problems. */
async function checked(rich: RichEditor, kind: Kind, files: File[]): Promise<{ files: File[]; problems: string[] }> {
	const found = await check(rich, kind, files);
	if (found.big.length) {
		found.files.push(...await askScale(rich, found.big));
	}
	return found;
}

/** The mark of an upload in the text: its bar, its share, and the button canceling it. */
function markOf(rich: RichEditor, upload: Upload): { mark: HTMLElement; set: (share: number) => void } {
	const mark = element('span', 'antilia-rich-text-uploading');
	mark.contentEditable = 'false';
	mark.setAttribute('role', 'status');
	mark.setAttribute('aria-label', say(rich, upload.kind === 'image' ? 'uploading' : 'attaching', upload.file.name));
	const { bar, set } = progressBar();
	const percent = element('span', 'antilia-rich-text-uploading-percent');
	const cancel = element('button', 'antilia-rich-text-uploading-cancel');
	cancel.type = 'button';
	cancel.setAttribute('aria-label', say(rich, 'cancel-upload', upload.file.name));
	cancel.append(cross());
	cancel.addEventListener('click', () => upload.xhr?.abort());
	mark.append(bar, percent, cancel);
	return {
		mark,
		set: (share: number) => {
			set(share);
			percent.textContent = `${Math.round(Math.min(1, Math.max(0, share)) * 100)} %`;
		}
	};
}

function marksOf(rich: RichEditor): DecorationSet {
	return (UPLOADING.getState(rich.editor.state) as DecorationSet | undefined) ?? DecorationSet.empty;
}

/** The picture selected, else null. */
function selectedPicture(rich: RichEditor) {
	const { from, to } = rich.editor.state.selection;
	const node = rich.editor.state.doc.nodeAt(from);
	return node?.type.name === 'image' && to === from + node.nodeSize ? node : null;
}

/** Inserts the uploads of a batch done, in their order, each where its mark stands; takes the marks of the others away. */
function flush(rich: RichEditor, batch: Batch): void {
	let inserted = false;
	while (batch.uploads.length) {
		const upload = batch.uploads[0];
		if (!upload.answered && !upload.refused) {
			break;
		}
		batch.uploads.shift();
		const found = marksOf(rich).find(undefined, undefined, (spec) => spec.id === upload.id)[0];
		const view = rich.editor.view;
		view.dispatch(view.state.tr.setMeta(UPLOADING, { remove: upload.id }));
		if (!found || !upload.answered) {
			continue;
		}
		const answered = upload.answered;
		const chain = rich.editor.chain();
		const old = upload.replaces ? view.state.doc.nodeAt(found.from) : null;
		if (upload.replaces && old?.type.name === 'image' && old.attrs.src === upload.replaces.src) {
			const attrs = { ...old.attrs, src: answered.url, alt: upload.replaces.alt };
			const selected = selectedPicture(rich) === old;
			chain.command(({ tr }) => {
				tr.setNodeMarkup(found.from, undefined, attrs);
				return true;
			});
			(selected ? chain.setNodeSelection(found.from) : chain).run();
		} else if (upload.kind === 'image') {
			chain.insertContentAt(found.from, { type: 'image', attrs: { src: answered.url, alt: null } }).run();
		} else {
			rich.options.files.add(answered.url);
			const size = ATTACHMENT_SIZE.test(answered.size) ? answered.size : null;
			chain.insertContentAt(found.from, [{ type: 'text', text: upload.file.name || answered.url, marks: [{ type: 'link',
				attrs: { href: answered.url, target: '_blank', class: attachmentClass(answered.kind), 'data-size': size } }] },
			{ type: 'text', text: ' ' }]).run();
		}
		inserted = true;
	}
	if (inserted) {
		send(rich.host, 'rich-text-change');
	}
}

/** Uploads files into the text at `position`, each marked there until it is in, or in the place of the picture there. */
function uploadInto(rich: RichEditor, kind: Kind, files: File[], position: number, permanent: boolean,
	replaces: Replaced | null = null): void {
	const batch: Batch = { uploads: [] };
	files.forEach((file, index) => {
		const upload: Upload = { id: ++uploadIds, kind, file, xhr: null, answered: null, refused: null, permanent, row: null, replaces };
		batch.uploads.push(upload);
		const { mark, set } = markOf(rich, upload);
		const view = rich.editor.view;
		const at = Math.min(position, view.state.doc.content.size);
		view.dispatch(view.state.tr.setMeta(UPLOADING, { add: { id: upload.id, position: at, element: mark, side: replaces ? -1 : index } }));
		rich.uploads.add(upload);
		post(rich, upload, set).then((answered) => {
			upload.answered = answered;
			tell(rich, [{ grant: answered.grant, permanent: upload.permanent }]);
		}, (error: unknown) => {
			upload.refused = canceled(error) ? '' : (error as Error).message || say(rich, 'upload-failed', file.name);
			if (upload.refused) {
				message(rich, [upload.refused]);
			}
		}).finally(() => {
			rich.uploads.delete(upload);
			if (editors.get(rich.host) === rich) {
				flush(rich, batch);
			}
		});
	});
}

const CODE_COLORS = new PluginKey('antiliaCodeColors');

/** The pieces of `text` the page's own highlighter colors, null for a language it leaves to the editor. */
function ownColors(language: string, text: string): { from: number; to: number; classes: string }[] | null {
	const highlighter = window.antiliaRichTextHighlighter;
	if (typeof highlighter !== 'function') {
		return null;
	}
	let given: unknown;
	try {
		given = highlighter(text, language);
	} catch (error) {
		console.error("The highlighter of the page's own failed", error);
	}
	return Array.isArray(given)
		? given.filter((each) => Number.isInteger(each?.from) && Number.isInteger(each.to) && each.from >= 0
			&& each.from < each.to && each.to <= text.length && typeof each.classes === 'string' && CODE_CLASSES.test(each.classes))
		: null;
}

/** Colors the blocks of code of the editors again, as the page's own highlighter now does. */
function recolor(): void {
	for (const rich of editors.values()) {
		if (rich.options.highlight && rich.options.features.has('codeBlock') && !rich.own.has('codeBlock')) {
			const { view } = rich.editor;
			view.dispatch(view.state.tr.setMeta(CODE_COLORS, true).setMeta('addToHistory', false));
		}
	}
}

/** The decorations of the blocks of code: the name of the language in a corner, when there are `names`, and the colors of its pieces when `colored`. */
function codeDecorations(doc: EditorState['doc'], colored: boolean, names: Map<string, string> | null): DecorationSet {
	const decorations: Decoration[] = [];
	doc.descendants((node, position) => {
		if (node.type.name !== 'codeBlock') {
			return true;
		}
		const language = typeof node.attrs.language === 'string' ? node.attrs.language : '';
		if (names && language) {
			const name = names.get(language) ?? language;
			decorations.push(Decoration.node(position, position + node.nodeSize, { 'data-antilia-language': name }));
		}
		if (colored && language) {
			let at = position + 1;
			const own = ownColors(language, node.textContent);
			for (const { from, to, classes } of own ?? []) {
				decorations.push(Decoration.inline(at + from, at + to, { class: classes }));
			}
			for (const [kind, text] of own ? [] : highlight(language, node.textContent)) {
				if (kind) {
					decorations.push(Decoration.inline(at, at + text.length, { class: kind }));
				}
				at += text.length;
			}
		}
		return false;
	});
	return DecorationSet.create(doc, decorations);
}

/** The plugin decorating the blocks of code, again as the text changes. */
function codeColors(colored: boolean, names: Map<string, string> | null): Plugin {
	return new Plugin({
		key: CODE_COLORS,
		state: {
			init: (_config: unknown, state: EditorState) => codeDecorations(state.doc, colored, names),
			apply: (tr: Transaction, set: DecorationSet, _old: EditorState, state: EditorState) =>
				tr.docChanged || tr.getMeta(CODE_COLORS) ? codeDecorations(state.doc, colored, names) : set
		},
		props: {
			decorations: (state: EditorState) => CODE_COLORS.getState(state)
		}
	});
}

/** The plugin drawing the marks of the uploads, mapped through the changes of the text. */
function uploadMarks() {
	return Extension.create({
		name: 'antiliaUploading',
		addProseMirrorPlugins() {
			return [new Plugin({
				key: UPLOADING,
				state: {
					init: () => DecorationSet.empty,
					apply: (tr: Transaction, set: DecorationSet) => {
						let next = set.map(tr.mapping, tr.doc);
						const told = tr.getMeta(UPLOADING) as
							{ add?: { id: number; position: number; element: HTMLElement; side: number }; remove?: number } | undefined;
						if (told?.add) {
							const { id, position, element: mark, side } = told.add;
							next = next.add(tr.doc, [Decoration.widget(position, mark, { id, side, ignoreSelection: true,
								stopEvent: () => true })]);
						}
						if (told?.remove !== undefined) {
							next = next.remove(next.find(undefined, undefined, (spec) => spec.id === told.remove));
						}
						return next;
					}
				},
				props: {
					decorations: (state: EditorState) => UPLOADING.getState(state)
				}
			})];
		}
	});
}

/** Takes files dropped or chosen into the form of a tool: refused, said in the form; else uploading into the text. */
async function intoForm(rich: RichEditor, kind: Kind, form: HTMLElement, files: File[]): Promise<void> {
	const status = form.querySelector<HTMLElement>('.antilia-rich-text-form-status');
	const permanent = form.querySelector<HTMLInputElement>('input[data-field="permanent"]')?.checked === true;
	const position = rich.editor.state.selection.from;
	const picture = kind === 'image' && files.length === 1 ? selectedPicture(rich) : null;
	const alt = form.querySelector<HTMLInputElement>('input[data-field="alt"]')?.value.trim() || null;
	const { files: taken, problems } = await checked(rich, kind, files);
	if (!taken.length) {
		if (status) {
			status.textContent = problems.join(' ');
			status.hidden = problems.length === 0;
		}
		return;
	}
	if (status) {
		status.hidden = true;
	}
	close(rich);
	message(rich, problems);
	uploadInto(rich, kind, taken, position, permanent, picture && { src: String(picture.attrs.src), alt });
}

/** Takes files dropped into the text or pasted: the images as images, the others as files attached. */
async function intoText(rich: RichEditor, files: File[], position: number): Promise<void> {
	const isImage = (file: File) =>
		file.type.startsWith('image/') || (rich.options.images?.own.includes(extensionOf(file)) ?? false);
	const images = files.filter(isImage);
	const others = files.filter((file) => !isImage(file));
	const problems: string[] = [];
	const take = async (kind: Kind, these: File[]) => {
		if (!these.length) {
			return;
		}
		const found = await checked(rich, kind, these);
		problems.push(...found.problems);
		if (found.files.length) {
			uploadInto(rich, kind, found.files, position, false);
		}
	};
	if (rich.options.images) {
		await take('image', images);
	}
	if (rich.options.attachments) {
		await take('attachment', rich.options.images ? others : files);
	}
	message(rich, problems);
}

/** Opens the dialog of the uploads of a kind, empty. */
function openUploads(rich: RichEditor, kind: Kind): void {
	const dialog = dialogOf(rich, kind);
	if (!dialog) {
		return;
	}
	close(rich);
	dialog.querySelector('.antilia-rich-text-upload-list')?.replaceChildren();
	rich.dialog = { kind, element: dialog, uploads: [] };
	refreshDialog(rich);
	openDialog(dialog);
}

/** Enables the button inserting the uploads once some are uploaded and none uploads. */
function refreshDialog(rich: RichEditor): void {
	const open = rich.dialog;
	const insert = open?.element.querySelector<HTMLButtonElement>('[data-action="insert"]');
	if (open && insert) {
		insert.disabled = !open.uploads.some((upload) => upload.answered) || open.uploads.some((upload) => upload.xhr);
	}
}

/** The line of an upload in the dialog: its name, what became of it, its bar, its box and the button taking it out. */
function rowOf(rich: RichEditor, upload: Upload, list: HTMLElement): { row: HTMLElement; status: HTMLElement; set: (share: number) => void } {
	const row = element('li', 'antilia-rich-text-upload-file');
	const status = element('span', 'antilia-rich-text-upload-status', say(rich, upload.kind === 'image' ? 'uploading' : 'attaching', upload.file.name));
	const { bar, set } = progressBar();
	row.append(element('span', 'antilia-rich-text-upload-name', upload.file.name), status, bar);
	if (upload.kind === 'image' && rich.options.images?.permanent) {
		const label = element('label', `${list.dataset['checkClass'] ?? ''} antilia-rich-text-upload-permanent`);
		const box = element('input', list.dataset['checkboxClass']);
		box.type = 'checkbox';
		box.addEventListener('change', () => {
			upload.permanent = box.checked;
		});
		label.append(box, document.createTextNode(say(rich, 'store-permanently')));
		row.append(label);
	}
	const remove = element('button', `${list.dataset['removeClass'] ?? ''} antilia-rich-text-upload-remove`);
	remove.type = 'button';
	remove.setAttribute('aria-label', say(rich, 'remove-file', upload.file.name));
	remove.append(cross());
	remove.addEventListener('click', () => dropUpload(rich, upload));
	row.append(remove);
	return { row, status, set };
}

/** Takes an upload out of the dialog: cancels it, or tells the server the user dropped it. */
function dropUpload(rich: RichEditor, upload: Upload): void {
	const open = rich.dialog;
	if (!open) {
		return;
	}
	open.uploads = open.uploads.filter((each) => each !== upload);
	upload.xhr?.abort();
	if (upload.answered) {
		tell(rich, [{ grant: upload.answered.grant, dropped: true }]);
	}
	upload.row?.remove();
	refreshDialog(rich);
}

/** Uploads files into the dialog, each a line of its own. */
async function intoDialog(rich: RichEditor, files: File[]): Promise<void> {
	const open = rich.dialog;
	const list = open?.element.querySelector<HTMLElement>('.antilia-rich-text-upload-list');
	if (!open || !list) {
		return;
	}
	const { files: taken, problems } = await checked(rich, open.kind, files);
	if (open.kind === 'image') {
		openDialog(open.element);
	}
	for (const problem of problems) {
		const row = element('li', 'antilia-rich-text-upload-file antilia-rich-text-upload-refused');
		row.append(element('span', 'antilia-rich-text-upload-name'), element('span', 'antilia-rich-text-upload-status', problem));
		list.append(row);
	}
	for (const file of taken) {
		const upload: Upload = { id: ++uploadIds, kind: open.kind, file, xhr: null, answered: null, refused: null, permanent: false, row: null, replaces: null };
		const { row, status, set } = rowOf(rich, upload, list);
		upload.row = row;
		list.append(row);
		open.uploads.push(upload);
		rich.uploads.add(upload);
		post(rich, upload, set).then((answered) => {
			upload.answered = answered;
			row.classList.add('antilia-rich-text-upload-done');
			status.textContent = say(rich, 'upload-done');
			set(1);
			tell(rich, [{ grant: answered.grant }]);
		}, (error: unknown) => {
			if (canceled(error)) {
				return;
			}
			upload.refused = (error as Error).message || say(rich, 'upload-failed', file.name);
			row.classList.add('antilia-rich-text-upload-refused');
			status.textContent = upload.refused;
		}).finally(() => {
			rich.uploads.delete(upload);
			refreshDialog(rich);
		});
		refreshDialog(rich);
	}
}

/** Ends the dialog of the uploads: inserts those uploaded, or drops them all. */
function endUploads(rich: RichEditor, insert: boolean): void {
	const open = rich.dialog;
	if (!open) {
		return;
	}
	rich.dialog = null;
	for (const upload of open.uploads) {
		upload.xhr?.abort();
	}
	const done = open.uploads.filter((upload) => upload.answered);
	closeDialog(rich, open.element);
	if (!insert) {
		tell(rich, done.map((upload) => ({ grant: upload.answered?.grant ?? '', dropped: true })));
		return;
	}
	tell(rich, done.filter((upload) => upload.permanent).map((upload) => ({ grant: upload.answered?.grant ?? '', permanent: true })));
	const position = rich.editor.state.selection.from;
	const batch: Batch = { uploads: [] };
	const view = rich.editor.view;
	const picture = open.kind === 'image' && done.length === 1 ? selectedPicture(rich) : null;
	done.forEach((upload, index) => {
		upload.replaces = picture && { src: String(picture.attrs.src), alt: typeof picture.attrs.alt === 'string' ? picture.attrs.alt : null };
		view.dispatch(view.state.tr.setMeta(UPLOADING, { add: { id: upload.id, position, element: element('span'), side: index } }));
		batch.uploads.push(upload);
	});
	flush(rich, batch);
}

/** The images of the text, each with its position. */
function imagesOf(rich: RichEditor): { position: number; src: string; alt: string }[] {
	const found: { position: number; src: string; alt: string }[] = [];
	rich.editor.state.doc.descendants((node, position) => {
		if (node.type.name === 'image') {
			found.push({ position, src: String(node.attrs.src ?? ''), alt: String(node.attrs.alt ?? '') });
		}
	});
	return found;
}

/** The files attached to the text, each with its range. */
function attachmentsOf(rich: RichEditor): { from: number; to: number; href: string; name: string; size: string; kind: string }[] {
	const found: { from: number; to: number; href: string; name: string; size: string; kind: string }[] = [];
	rich.editor.state.doc.descendants((node, position) => {
		const link = node.isText ? node.marks.find((mark) => mark.type.name === 'link' &&
			ATTACHMENT_CLASS.test(String(mark.attrs.class ?? ''))) : undefined;
		if (!link) {
			return;
		}
		const href = String(link.attrs.href ?? '');
		const last = found[found.length - 1];
		if (last && last.href === href && last.to === position) {
			last.to += node.nodeSize;
			last.name += node.textContent;
			return;
		}
		found.push({ from: position, to: position + node.nodeSize, href, name: node.textContent,
			size: String(link.attrs['data-size'] ?? ''), kind: /antilia-attachment-([a-z0-9]+)/.exec(String(link.attrs.class))?.[1] ?? '' });
	});
	return found;
}

/** The first of the items at each address. */
function once<T>(items: T[], address: (item: T) => string): T[] {
	const seen = new Set<string>();
	return items.filter((item) => !seen.has(address(item)) && seen.add(address(item)));
}

/** Where the image, or the file, of an item of a list is in the text, every place. */
function placesOf(rich: RichEditor, item: HTMLElement): { from: number; to: number }[] {
	if (item.dataset.position !== undefined) {
		const images = imagesOf(rich);
		const src = images.find((image) => image.position === Number(item.dataset.position))?.src;
		return images.filter((image) => image.src === src).map(({ position }) => ({ from: position, to: position + 1 }));
	}
	const files = attachmentsOf(rich);
	const href = files.find((file) => file.from === Number(item.dataset.from))?.href;
	return files.filter((file) => file.href === href);
}

/** The name of an image, its text or the last part of its address. */
function imageName(rich: RichEditor, image: { src: string; alt: string }): string {
	const tail = image.src.split(/[?#]/)[0].split('/').pop() ?? '';
	let decoded = tail;
	try {
		decoded = decodeURIComponent(tail);
	} catch {
		decoded = tail;
	}
	return image.alt || decoded || say(rich, 'the-image');
}

/** Fills the menu listing the images, or the files, of the text. */
function fillList(rich: RichEditor, menu: HTMLElement): void {
	const images = menu.dataset.list === 'images';
	const items: HTMLElement[] = [];
	if (images) {
		for (const image of once(imagesOf(rich), (each) => each.src)) {
			const name = imageName(rich, image);
			const item = element('div', 'antilia-rich-text-images-item');
			const select = element('button', dressed(rich, 'antilia-rich-text-menu-item antilia-rich-text-images-select', 'rich-text-menu-item'));
			select.type = 'button';
			select.setAttribute('role', 'menuitem');
			select.tabIndex = -1;
			select.dataset.position = String(image.position);
			const thumbnail = element('img', 'antilia-rich-text-images-thumbnail');
			thumbnail.alt = '';
			if (rich.options.otherSites ? safeUrl(image.src) : siteUrl(image.src)) {
				thumbnail.src = image.src;
			}
			select.append(thumbnail, element('span', 'antilia-rich-text-images-name', name));
			const remove = element('button', dressed(rich, 'antilia-rich-text-menu-item antilia-rich-text-images-delete', 'rich-text-menu-item'));
			remove.type = 'button';
			remove.setAttribute('role', 'menuitem');
			remove.tabIndex = -1;
			remove.dataset.position = String(image.position);
			remove.dataset.delete = '';
			remove.setAttribute('aria-label', say(rich, 'delete-file', name));
			remove.append(cross());
			item.append(select, remove);
			items.push(item);
		}
	} else {
		for (const file of once(attachmentsOf(rich), (each) => each.href)) {
			const item = element('div', 'antilia-rich-text-attachments-item');
			const select = element('button', dressed(rich, 'antilia-rich-text-menu-item antilia-rich-text-attachments-select', 'rich-text-menu-item'));
			select.type = 'button';
			select.setAttribute('role', 'menuitem');
			select.tabIndex = -1;
			select.dataset.from = String(file.from);
			select.dataset.to = String(file.to);
			const kind = element('span', 'antilia-rich-text-attachments-kind' + (file.kind ? ' antilia-attachment-' + file.kind : ''));
			kind.setAttribute('aria-hidden', 'true');
			select.append(kind, element('span', 'antilia-rich-text-attachments-name', file.name),
				element('span', 'antilia-rich-text-attachments-size', file.size));
			const remove = element('button', dressed(rich, 'antilia-rich-text-menu-item antilia-rich-text-attachments-delete', 'rich-text-menu-item'));
			remove.type = 'button';
			remove.setAttribute('role', 'menuitem');
			remove.tabIndex = -1;
			remove.dataset.from = String(file.from);
			remove.dataset.to = String(file.to);
			remove.dataset.delete = '';
			remove.setAttribute('aria-label', say(rich, 'delete-file', file.name));
			remove.append(cross());
			item.append(select, remove);
			items.push(item);
		}
	}
	if (!items.length) {
		items.push(element('p', images ? 'antilia-rich-text-images-none' : 'antilia-rich-text-attachments-none',
			say(rich, images ? 'no-images' : 'no-attachments')));
	}
	menu.replaceChildren(...items);
}

/** Selects the image or the file of an item of a list, or deletes it, every place it is in. */
function chooseListed(rich: RichEditor, item: HTMLElement): void {
	const position = Number(item.dataset.position);
	const range = { from: Number(item.dataset.from), to: Number(item.dataset.to) };
	const chain = rich.editor.chain().focus();
	const remove = item.dataset.delete !== undefined;
	if (remove) {
		const places = placesOf(rich, item).reverse();
		chain.command(({ tr }) => {
			places.forEach(({ from, to }) => tr.delete(from, to));
			return places.length > 0;
		}).run();
	} else if (Number.isInteger(position) && item.dataset.position !== undefined) {
		chain.setNodeSelection(position).scrollIntoView().run();
	} else if (Number.isInteger(range.from) && Number.isInteger(range.to)) {
		chain.setTextSelection(range).scrollIntoView().run();
	}
	if (remove && rich.open) {
		const menu = popupOf(rich.open);
		if (menu) {
			fillList(rich, menu);
			itemsOf(menu)[0]?.focus();
		}
		return;
	}
	close(rich);
}

/** Searches the images kept permanently whose names hold the field's text, and lists them. */
function findStored(rich: RichEditor, form: HTMLElement): void {
	window.clearTimeout(rich.finding);
	rich.finding = window.setTimeout(async () => {
		const input = form.querySelector<HTMLInputElement>('input[data-field="query"]');
		const status = form.querySelector<HTMLElement>('.antilia-rich-text-picker-status');
		const list = form.querySelector<HTMLElement>('.antilia-rich-text-picker-list');
		const address = resourceOf(rich, 'stored');
		if (!input || !status || !list || !address) {
			return;
		}
		address.searchParams.set('q', input.value.trim().slice(0, 100));
		status.textContent = say(rich, 'finding-images');
		status.hidden = false;
		const asked = ++rich.found;
		let images: { url: string; name: string }[] = [];
		try {
			const response = await fetch(address.href, { credentials: 'same-origin', headers: { Accept: 'application/json' } });
			const answer = await response.json() as { images?: unknown };
			images = (Array.isArray(answer.images) ? answer.images : []).filter((image): image is { url: string; name: string } =>
				typeof image?.url === 'string' && typeof image?.name === 'string' &&
				(rich.options.otherSites ? safeUrl(image.url) : siteUrl(image.url)));
		} catch {
			images = [];
		}
		if (asked !== rich.found) {
			return;
		}
		const options = images.map((image, index) => {
			const option = element('li', 'antilia-rich-text-picker-option');
			option.setAttribute('role', 'option');
			option.id = `${rich.host.id}-stored-${index}`;
			option.dataset.url = image.url;
			const thumbnail = element('img', 'antilia-rich-text-images-thumbnail');
			thumbnail.alt = '';
			thumbnail.src = image.url;
			option.append(thumbnail, element('span', 'antilia-rich-text-images-name', image.name));
			return option;
		});
		list.replaceChildren(...options);
		list.hidden = options.length === 0;
		input.setAttribute('aria-expanded', String(options.length > 0));
		status.textContent = options.length ? '' : say(rich, 'no-stored-images');
		status.hidden = options.length > 0;
		activate(form, options.length ? 0 : -1);
	}, FIND_WAIT);
}

/** Makes the option at `index` of the list of the images kept the active one. */
function activate(form: HTMLElement, index: number): void {
	const options = Array.from(form.querySelectorAll<HTMLElement>('.antilia-rich-text-picker-option'));
	options.forEach((option, at) => {
		option.classList.toggle('antilia-rich-text-picker-active', at === index);
		option.setAttribute('aria-selected', String(at === index));
	});
	const input = form.querySelector<HTMLInputElement>('input[data-field="query"]');
	if (options[index]) {
		input?.setAttribute('aria-activedescendant', options[index].id);
		options[index].scrollIntoView({ block: 'nearest' });
	} else {
		input?.removeAttribute('aria-activedescendant');
	}
}

/** Inserts the image kept of an option of the list. */
function insertStored(rich: RichEditor, option: HTMLElement | null): void {
	const src = option?.dataset.url ?? '';
	if (!(rich.options.otherSites ? safeUrl(src) : siteUrl(src))) {
		return;
	}
	close(rich);
	rich.editor.chain().focus().setImage({ src, alt: null }).run();
}

/** The keys of the form of the images kept: the arrows move through the list, Enter inserts the one active. */
function storedKey(rich: RichEditor, form: HTMLElement, event: KeyboardEvent): boolean {
	const options = Array.from(form.querySelectorAll<HTMLElement>('.antilia-rich-text-picker-option'));
	const at = options.findIndex((option) => option.classList.contains('antilia-rich-text-picker-active'));
	if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
		event.preventDefault();
		if (options.length) {
			activate(form, (at + (event.key === 'ArrowDown' ? 1 : -1) + options.length) % options.length);
		}
		return true;
	}
	if (event.key === 'Enter') {
		event.preventDefault();
		insertStored(rich, options[at] ?? null);
		return true;
	}
	return false;
}

/** The files of a drag or a paste. */
function filesOf(transfer: DataTransfer | null): File[] {
	return Array.from(transfer?.files ?? []);
}

/** Lets a zone take files dropped on it, tinted while they are dragged over it. */
function dropzone(zone: HTMLElement, take: (files: File[]) => void): void {
	zone.addEventListener('dragover', (event) => {
		if (event.dataTransfer?.types.includes('Files')) {
			event.preventDefault();
			zone.classList.add('antilia-rich-text-dropzone-over');
		}
	});
	zone.addEventListener('dragleave', () => zone.classList.remove('antilia-rich-text-dropzone-over'));
	zone.addEventListener('drop', (event) => {
		zone.classList.remove('antilia-rich-text-dropzone-over');
		const files = filesOf(event.dataTransfer);
		if (files.length) {
			event.preventDefault();
			take(files);
		}
	});
}

/** Wires the zones, the dialogs and the inputs of files of the uploads of an editor. */
function wireUploads(rich: RichEditor): void {
	const host = rich.host;
	const into = (kind: Kind, zone: HTMLElement) => (files: File[]) => {
		if (zone.closest('[data-dialog]')) {
			void intoDialog(rich, files);
		} else {
			const form = zone.closest<HTMLElement>('.antilia-rich-text-form');
			if (form) {
				void intoForm(rich, kind, form, files);
			}
		}
	};
	for (const zone of host.querySelectorAll<HTMLElement>('[data-dropzone]')) {
		const kind: Kind = zone.dataset.dropzone === 'attachment' ? 'attachment' : 'image';
		const take = into(kind, zone);
		dropzone(zone, take);
		zone.querySelector('[data-action="choose"]')?.addEventListener('click', (event) => {
			event.stopPropagation();
			const input = host.querySelector<HTMLInputElement>(`:scope > input[data-files="${kind}"]`);
			if (input) {
				rich.choosing = take;
				input.value = '';
				input.click();
			}
		});
	}
	for (const input of host.querySelectorAll<HTMLInputElement>(':scope > input[data-files]')) {
		input.addEventListener('change', () => {
			const take = rich.choosing;
			rich.choosing = null;
			const files = Array.from(input.files ?? []);
			if (take && files.length) {
				take(files);
			}
		});
	}
	for (const dialog of host.querySelectorAll<HTMLElement>(':scope > [data-dialog]')) {
		const name = dialog.dataset.dialog;
		dialog.addEventListener('click', (event) => {
			const action = event.target instanceof Element ? event.target.closest<HTMLElement>('[data-action]')?.dataset.action : undefined;
			if (name === 'scale' && (action === 'upload' || action === 'cancel')) {
				void rich.scaling?.(action === 'upload');
			} else if (action === 'insert' || action === 'cancel') {
				endUploads(rich, action === 'insert');
			}
		});
		dialog.addEventListener('keydown', (event) => {
			if (event.key === 'Escape') {
				event.preventDefault();
				event.stopPropagation();
				if (name === 'scale') {
					void rich.scaling?.(false);
				} else {
					endUploads(rich, false);
				}
			}
		});
	}
}

/** Cancels the uploads of an editor the page takes away. */
function cancelUploads(rich: RichEditor): void {
	for (const upload of rich.uploads) {
		upload.xhr?.abort();
	}
	rich.uploads.clear();
	window.clearTimeout(rich.messageTimer);
	window.clearTimeout(rich.finding);
}

/*
 * The writing aids: the proofreader of the server, which finds what is spelled wrong and the mistakes of grammar and of
 * style in the text's blocks, a while after the user stopped typing, those it has not checked yet, several in a
 * request and one request at a time; its issues underlined by decorations, never written into the text, a click on
 * one, or Mod-. for the one at the cursor or the next, opening a popover of what the proofreader says, its
 * replacements and ignoring it. And the suggesters of the server: those of a character, `@` or `#`, offering what to
 * mention as the user types after it at the start of a word, and those completing the word before the cursor on
 * Ctrl+Space, in a list the arrows move in and Enter or Tab chooses from.
 */

const AIDS = new PluginKey('antiliaWritingAids');

/** What stands for an image, a line break or a mention in the text of a block, one character as in the document. */
const LEAF = '￼';

/** The texts checked kept, at least, as long as the text has fewer blocks. */
const CHECKED = 500;

/** The characters asked about in a request, at most, but for a block longer alone. */
const BATCH = 6000;

/** How long after the user stopped typing the text is checked, and a query asked, in milliseconds. */
const PROOFREAD_DELAY = 700;
const SUGGEST_DELAY = 150;

const ISSUE_KINDS = ['spelling', 'grammar', 'style'] as const;
type IssueKind = (typeof ISSUE_KINDS)[number];

/** What the proofreader found in the text of a block, where in its code units. */
interface Issue {
	from: number;
	to: number;
	kind: IssueKind;
	message: string;
	replacements: string[];
	rule: string;
}

/** The most texts, and the most characters of them in all, the server checks in a request. */
interface ProofreadLimits {
	texts: number;
	characters: number;
}

/** A suggester of the server: a character starting its queries, or none for completions on Ctrl+Space. */
interface Suggester {
	name: string;
	char: string | null;
	insert: 'mention' | 'text';
}

/** An item a suggester found. */
interface Item {
	id: string;
	label: string;
	detail: string;
	text: string;
	suggester: Suggester;
}

/** The list of the items for what the user types. */
interface Suggesting {
	suggesters: Suggester[];
	/** Whether the user asked for completions, whose list follows the word. */
	completing: boolean;
	from: number;
	to: number;
	query: string | null;
	items: Item[];
	active: number;
	finding: boolean;
	list: HTMLElement;
	timer: number;
	asked: number;
}

/** The writing aids of an editor. */
interface Aids {
	checked: Map<string, Issue[]>;
	ignored: Set<string>;
	timer: number;
	asking: boolean;
	again: boolean;
	popover: { element: HTMLElement; close: (refocus: boolean) => void } | null;
	suggesting: Suggesting | null;
	/** Where the list the user closed started, not opened again for the same character. */
	dismissed: number;
	listId: string;
}

/** A block of text as it is checked: where its text starts, its text, and the parts in code, not checked. */
interface Block {
	start: number;
	text: string;
	code: Array<[number, number]>;
}

const NAME = /^[A-Za-z0-9_-]{1,40}$/;

function proofreadLimitsOf(value: unknown): ProofreadLimits {
	const raw = record(value);
	const most = (limit: unknown, otherwise: number): number =>
		(Number.isInteger(limit) && (limit as number) > 0 ? limit as number : otherwise);
	return { texts: most(raw?.texts, 100), characters: most(raw?.characters, 20000) };
}

function suggestersOf(value: unknown): Suggester[] {
	if (!Array.isArray(value)) {
		return [];
	}
	return value.flatMap((each): Suggester[] => {
		const raw = record(each);
		const name = raw?.name;
		const char = raw?.char;
		if (!raw || typeof name !== 'string' || !NAME.test(name)) {
			return [];
		}
		const trigger = typeof char === 'string' && Array.from(char).length === 1 && !/[\p{L}\p{N}\s]/u.test(char)
			? char
			: null;
		return [{ name, char: trigger, insert: raw.insert === 'mention' && trigger ? 'mention' : 'text' }];
	});
}

function aidsOf(options: Options): boolean {
	return options.proofread || options.suggesters.length > 0;
}

/** The plugin of the writing aids of the editor `richOf` answers once it is made. */
function writingAids(richOf: () => RichEditor | null): unknown {
	return Extension.create({
		name: 'antiliaWritingAids',
		addProseMirrorPlugins() {
			return [new Plugin({
				key: AIDS,
				state: {
					init: () => DecorationSet.empty,
					apply: (tr: Transaction, set: DecorationSet) => {
						const drawn = tr.getMeta(AIDS);
						if (drawn) {
							return drawn as DecorationSet;
						}
						if (!tr.docChanged) {
							return set;
						}
						const doc = tr.doc as Doc;
						const mapped = set.map(tr.mapping, doc);
						// an issue whose words changed goes until its block is checked again
						return mapped.remove(mapped.find().filter((each) =>
							each.to <= each.from || doc.textBetween(each.from, each.to, LEAF, LEAF) !== each.spec.text));
					}
				},
				props: {
					decorations: (state: EditorState) => AIDS.getState(state),
					handleKeyDown: (_view: EditorView, event: KeyboardEvent) => {
						const rich = richOf();
						return rich ? aidsKey(rich, event) : false;
					},
					handleClick: (view: EditorView, position: number) => {
						const rich = richOf();
						const found = issuesAt(view.state, position, position);
						if (rich && found.length) {
							openIssue(rich, found[0], false);
						}
						return false;
					}
				},
				view: () => ({
					update: (view: EditorView, previous: EditorState) => {
						const rich = richOf();
						if (rich) {
							followAids(rich, view.state.doc !== previous.doc);
						}
					}
				})
			})];
		}
	});
}

type Doc = EditorState['doc'];

function issuesAt(state: EditorState, from: number, to: number): Decoration[] {
	const set = AIDS.getState(state) as DecorationSet | undefined;
	return set ? set.find(from, to) : [];
}

/** The blocks of a document as they are checked, in their order: all but code blocks. */
function blocksOf(doc: Doc): Block[] {
	const blocks: Block[] = [];
	doc.descendants((node, position) => {
		if (!node.isTextblock) {
			return true;
		}
		if (node.type.name !== 'codeBlock') {
			let text = '';
			const code: Array<[number, number]> = [];
			node.forEach((child) => {
				const piece = child.isText ? child.text ?? '' : LEAF.repeat(child.nodeSize);
				if (child.isText && child.marks.some((mark) => mark.type.name === 'code')) {
					code.push([text.length, text.length + piece.length]);
				}
				text += piece;
			});
			blocks.push({ start: position + 1, text, code });
		}
		return false;
	});
	return blocks;
}

/** The issues of a text as the server answered them: within the text, of a kind known; in their order. */
function issuesOf(found: unknown, length: number): Issue[] {
	if (!Array.isArray(found)) {
		return [];
	}
	return found.flatMap((each): Issue[] => {
		const raw = record(each);
		const from = raw?.from;
		const to = raw?.to;
		const kind = raw?.kind;
		if (!raw || !Number.isInteger(from) || !Number.isInteger(to) || (from as number) < 0
			|| (to as number) <= (from as number) || (to as number) > length
			|| !ISSUE_KINDS.includes(kind as IssueKind)) {
			return [];
		}
		const said = (value: unknown): string => (typeof value === 'string' ? value.slice(0, 500) : '');
		return [{
			from: from as number,
			to: to as number,
			kind: kind as IssueKind,
			message: said(raw.message),
			replacements: Array.isArray(raw.replacements)
				? raw.replacements.filter((each): each is string => typeof each === 'string')
					.slice(0, 6).map(said)
				: [],
			rule: said(raw.rule)
		}];
	}).sort((one, other) => one.from - other.from);
}

function ignoredKey(rule: string, text: string): string {
	return `${rule}\u0000${text}`;
}

/** Posts JSON to a resource of the editor; resolves to what it answered, rejects on a refusal. */
async function postJson(rich: RichEditor, name: string, body: unknown): Promise<Record<string, unknown>> {
	const address = resourceOf(rich, name);
	if (!address) {
		throw new Error('');
	}
	const headers: Record<string, string> = { 'Content-Type': 'application/json', Accept: 'application/json' };
	const token = meta('bails-token');
	if (token) {
		headers['Bails-Token'] = token;
	}
	const response = await fetch(address.href, {
		method: 'POST',
		credentials: 'same-origin',
		headers,
		body: JSON.stringify(body)
	});
	const answer = record(await response.json().catch(() => null));
	if (!response.ok || !answer) {
		throw new Error(typeof answer?.error === 'string' ? answer.error : '');
	}
	return answer;
}

/** The language of the text: the editor's, or the page's around it. */
function languageOf(rich: RichEditor): string | null {
	const tag = rich.options.language ?? rich.host.closest('[lang]')?.getAttribute('lang') ?? '';
	return LANGUAGE.test(tag) ? tag : null;
}

function scheduleCheck(rich: RichEditor, delay: number): void {
	const aids = rich.aids;
	if (!aids || !rich.options.proofread) {
		return;
	}
	window.clearTimeout(aids.timer);
	aids.timer = window.setTimeout(() => void proofread(rich), delay);
}

/** Checks the blocks whose text was not checked yet, some at a time, drawing the issues of those checked. */
async function proofread(rich: RichEditor): Promise<void> {
	const aids = rich.aids;
	if (!aids) {
		return;
	}
	if (aids.asking) {
		aids.again = true;
		return;
	}
	const blocks = blocksOf(rich.editor.state.doc);
	drawIssues(rich, blocks);
	const limits = rich.options.proofreadLimits;
	const pending = Array.from(new Set(blocks.map((block) => block.text)))
		.filter((text) => text.trim() !== '' && !aids.checked.has(text)
			// a block longer than the server checks is not asked about
			&& (text.length <= limits.characters || Array.from(text).length <= limits.characters));
	if (!pending.length) {
		return;
	}
	const batch: string[] = [];
	let size = 0;
	for (const text of pending) {
		if (batch.length >= limits.texts
			|| (batch.length && size + text.length > Math.min(BATCH, limits.characters))) {
			break;
		}
		batch.push(text);
		size += text.length;
	}
	aids.asking = true;
	try {
		const answer = await postJson(rich, 'proofread', { texts: batch, language: languageOf(rich) });
		const issues = answer.issues;
		if (!Array.isArray(issues) || issues.length !== batch.length) {
			return;
		}
		batch.forEach((text, index) => {
			if (aids.checked.size >= Math.max(CHECKED, blocks.length * 2)) {
				const oldest = aids.checked.keys().next();
				if (!oldest.done) {
					aids.checked.delete(oldest.value);
				}
			}
			aids.checked.set(text, issuesOf(issues[index], text.length));
		});
	} catch {
		// checked again as the text changes
		return;
	} finally {
		aids.asking = false;
	}
	if (editors.get(rich.host) !== rich) {
		return;
	}
	drawIssues(rich, blocksOf(rich.editor.state.doc));
	if (aids.again || pending.length > batch.length) {
		aids.again = false;
		scheduleCheck(rich, 0);
	}
}

/** Draws the issues of the blocks checked; those of the others stay as they were. */
function drawIssues(rich: RichEditor, blocks: Block[]): void {
	const aids = rich.aids;
	if (!aids) {
		return;
	}
	const state = rich.editor.state;
	const decorations: Decoration[] = [];
	for (const block of blocks) {
		const issues = aids.checked.get(block.text);
		if (!issues) {
			decorations.push(...issuesAt(state, block.start, block.start + block.text.length));
			continue;
		}
		for (const issue of issues) {
			const text = block.text.slice(issue.from, issue.to);
			if (aids.ignored.has(ignoredKey(issue.rule, text))
				|| block.code.some(([from, to]) => issue.from < to && issue.to > from)) {
				continue;
			}
			const attributes: Record<string, string> = { class: `antilia-rich-text-issue antilia-rich-text-issue-${issue.kind}` };
			if (issue.kind !== 'style') {
				attributes['aria-invalid'] = issue.kind;
			}
			decorations.push(Decoration.inline(block.start + issue.from, block.start + issue.to, attributes, { issue, text }));
		}
	}
	rich.editor.view.dispatch(state.tr.setMeta(AIDS, DecorationSet.create(state.doc, decorations))
		.setMeta('addToHistory', false));
}

/** Follows the text: checks it again a while after it changed, and the list of the suggestions with the cursor. */
function followAids(rich: RichEditor, changed: boolean): void {
	const aids = rich.aids;
	if (!aids) {
		return;
	}
	if (changed) {
		aids.popover?.close(false);
		scheduleCheck(rich, PROOFREAD_DELAY);
	}
	followSuggestions(rich);
}

/** The keys of the writing aids: Mod-. opens the issue at the cursor, Ctrl+Space suggests, the list's own. */
function aidsKey(rich: RichEditor, event: KeyboardEvent): boolean {
	const aids = rich.aids;
	if (!aids) {
		return false;
	}
	const mod = event.ctrlKey || event.metaKey;
	const suggesting = aids.suggesting;
	if (suggesting) {
		const count = suggesting.items.length;
		if (event.key === 'Escape') {
			aids.dismissed = suggesting.from;
			closeSuggestions(rich);
			return true;
		}
		if (count && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
			suggesting.active = (suggesting.active + (event.key === 'ArrowDown' ? 1 : count - 1)) % count;
			showSuggestions(rich);
			return true;
		}
		if (count && (event.key === 'Enter' || event.key === 'Tab') && !mod && !event.shiftKey && !event.altKey) {
			chooseSuggestion(rich, suggesting.items[suggesting.active]);
			return true;
		}
	}
	if (event.key === 'Escape' && aids.popover) {
		aids.popover.close(true);
		return true;
	}
	if (mod && !event.altKey && !event.shiftKey && event.key === '.' && rich.options.proofread) {
		const state = rich.editor.state;
		const all = issuesAt(state, 0, state.doc.content.size).sort((one, other) => one.from - other.from);
		const at = state.selection.from;
		const found = all.find((each) => each.from <= at && at <= each.to) ?? all.find((each) => each.from > at) ?? all[0];
		if (found) {
			rich.editor.view.dispatch(state.tr
				.setSelection(TextSelection.create(state.doc, found.from, found.to)).scrollIntoView());
			openIssue(rich, found, true);
		}
		return true;
	}
	if (event.ctrlKey && !event.metaKey && !event.altKey && (event.code === 'Space' || event.key === ' ')) {
		const before = textBefore(rich);
		const typed = before === null ? null : typedQuery(rich, before);
		if (typed) {
			aids.dismissed = -1;
			suggest(rich, typed.suggesters, false, typed.from, typed.to, typed.query);
			return true;
		}
		const completions = rich.options.suggesters.filter((suggester) => !suggester.char);
		if (!completions.length) {
			return false;
		}
		const word = wordBefore(rich);
		if (word) {
			suggest(rich, completions, true, word.from, word.to, word.query);
		}
		return true;
	}
	return false;
}

/** Opens the popover of an issue: what the proofreader says, its replacements, and ignoring it. */
function openIssue(rich: RichEditor, decoration: Decoration, byKey: boolean): void {
	const aids = rich.aids;
	if (!aids) {
		return;
	}
	aids.popover?.close(false);
	const issue = decoration.spec.issue as Issue;
	const text = decoration.spec.text as string;
	const view = rich.editor.view;
	const titleId = `${rich.host.id}-issue-title`;
	const popover = element('div', dressed(rich, 'antilia-popover antilia-rich-text-popover antilia-rich-text-issue-popover', 'popover'));
	popover.setAttribute('popover', 'manual');
	popover.setAttribute('role', 'dialog');
	popover.setAttribute('aria-labelledby', titleId);
	const header = element('div', dressed(rich, 'antilia-popover-header', 'popover-header'));
	const title = element('span', dressed(rich, 'antilia-popover-title', 'popover-title'), say(rich, `issue-${issue.kind}`));
	title.id = titleId;
	const close = element('button', dressed(rich, 'antilia-popover-close', 'popover-close'), '×');
	close.type = 'button';
	close.setAttribute('aria-label', say(rich, 'issue-close'));
	header.append(title, close);
	const body = element('div', dressed(rich, 'antilia-popover-body', 'popover-body'));
	const content = element('div', 'antilia-rich-text-issue-body');
	if (issue.message) {
		content.append(element('p', 'antilia-rich-text-issue-message', issue.message));
	}
	const replace = (replacement: string) => {
		const now = issuesAt(view.state, 0, view.state.doc.content.size).find((each) => each.spec.issue === issue);
		shut(false);
		if (now) {
			const tr = view.state.tr;
			view.dispatch((replacement ? tr.insertText(replacement, now.from, now.to) : tr.delete(now.from, now.to))
				.scrollIntoView());
		}
		view.focus();
	};
	if (issue.replacements.length) {
		const group = element('div', 'antilia-rich-text-issue-replacements');
		group.setAttribute('role', 'group');
		group.setAttribute('aria-label', say(rich, 'issue-replacements'));
		for (const replacement of issue.replacements) {
			const button = element('button', dressed(rich, 'ant-button ant-button--secondary ant-button--small', 'button', 'button-secondary', 'button-small'),
				replacement === '' ? say(rich, 'issue-delete') : replacement.trim() === '' ? '␣' : replacement);
			button.type = 'button';
			if (replacement) {
				button.setAttribute('aria-label', say(rich, 'issue-replace', replacement));
			}
			button.addEventListener('click', () => replace(replacement));
			group.append(button);
		}
		content.append(group);
	} else {
		content.append(element('p', 'antilia-rich-text-issue-none', say(rich, 'issue-none')));
	}
	const buttons = element('div', dressed(rich, 'antilia-rich-text-form-buttons', 'rich-text-form-buttons'));
	const ignore = element('button', dressed(rich, 'ant-button ant-button--ghost ant-button--small', 'button', 'button-ghost', 'button-small'),
		say(rich, 'issue-ignore'));
	ignore.type = 'button';
	ignore.addEventListener('click', () => {
		aids.ignored.add(ignoredKey(issue.rule, text));
		shut(true);
		drawIssues(rich, blocksOf(view.state.doc));
	});
	buttons.append(ignore);
	content.append(buttons);
	body.append(content);
	popover.append(header, body);
	const outside = (event: PointerEvent) => {
		if (!(event.target instanceof Node) || !popover.contains(event.target)) {
			shut(false);
		}
	};
	function shut(refocus: boolean): void {
		document.removeEventListener('pointerdown', outside, true);
		popover.remove();
		if (aids?.popover?.element === popover) {
			aids.popover = null;
		}
		if (refocus) {
			view.focus();
		}
	}
	close.addEventListener('click', () => shut(true));
	popover.addEventListener('keydown', (event) => {
		if (event.key === 'Escape') {
			event.preventDefault();
			shut(true);
		}
	});
	rich.host.append(popover);
	popover.showPopover?.();
	aids.popover = { element: popover, close: shut };
	document.addEventListener('pointerdown', outside, true);
	placePopover(view, popover, decoration);
	if (byKey) {
		popover.querySelector<HTMLButtonElement>('button:not(.antilia-popover-close)')?.focus();
	}
}

/** Puts a popover of an issue under it, or over it where there is no room under, within the window. */
function placePopover(view: EditorView, popover: HTMLElement, decoration: Decoration): void {
	const start = view.coordsAtPos(decoration.from);
	const end = view.coordsAtPos(decoration.to);
	const width = popover.offsetWidth;
	const height = popover.offsetHeight;
	const left = Math.min(Math.max(start.left, 8), Math.max(window.innerWidth - width - 8, 8));
	let top = Math.max(start.bottom, end.bottom) + 6;
	if (top + height > window.innerHeight - 8) {
		top = Math.max(Math.min(start.top, end.top) - height - 6, 8);
	}
	popover.style.setProperty('--antilia-popover-x', `${Math.round(left)}px`);
	popover.style.setProperty('--antilia-popover-y', `${Math.round(top)}px`);
}

/** The word before the cursor, completions are asked for; none where the cursor is no place for one. */
function wordBefore(rich: RichEditor): { from: number; to: number; query: string } | null {
	const before = textBefore(rich);
	if (before === null) {
		return null;
	}
	const query = /[\p{L}\p{N}_-]*$/u.exec(before)?.[0] ?? '';
	const to = rich.editor.state.selection.from;
	return query.length <= 50 ? { from: to - query.length, to, query } : null;
}

/** The text of the block before the cursor, where the cursor is in text and no code; null otherwise. */
function textBefore(rich: RichEditor): string | null {
	const selection = rich.editor.state.selection;
	if (!selection.empty || !rich.editor.isFocused) {
		return null;
	}
	const $from = selection.$from;
	const parent = $from.parent;
	if (!parent.isTextblock || parent.type.name === 'codeBlock' || $from.marks().some((mark) => mark.type.name === 'code')) {
		return null;
	}
	return parent.textBetween(0, $from.parentOffset, undefined, LEAF);
}

/** The query of the suggesters with a character the cursor is in, as `@gr`, in the text `before` it; null in none. */
function typedQuery(rich: RichEditor, before: string): { suggesters: Suggester[]; from: number; to: number; query: string } | null {
	let found: { char: string; at: number } | null = null;
	for (const suggester of rich.options.suggesters) {
		const char = suggester.char;
		if (!char) {
			continue;
		}
		const at = before.lastIndexOf(char);
		if (at < 0 || (at > 0 && !/[\s([{"'«“]/u.test(before[at - 1]))) {
			continue;
		}
		const query = before.slice(at + char.length);
		if (query.length > 50 || /[\s￼]/u.test(query) || (found && found.at > at)) {
			continue;
		}
		found = { char, at };
	}
	if (!found) {
		return null;
	}
	const { char, at } = found;
	const to = rich.editor.state.selection.from;
	return {
		suggesters: rich.options.suggesters.filter((suggester) => suggester.char === char),
		from: to - before.length + at,
		to,
		query: before.slice(at + char.length)
	};
}

/** Opens, follows or closes the list of the suggestions as the cursor moves and the user types. */
function followSuggestions(rich: RichEditor): void {
	const aids = rich.aids;
	if (!aids || !rich.options.suggesters.length) {
		return;
	}
	const before = textBefore(rich);
	if (before === null) {
		closeSuggestions(rich);
		return;
	}
	const typed = typedQuery(rich, before);
	if (typed) {
		if (aids.dismissed === typed.from) {
			closeSuggestions(rich);
			return;
		}
		aids.dismissed = -1;
		suggest(rich, typed.suggesters, false, typed.from, typed.to, typed.query);
		return;
	}
	aids.dismissed = -1;
	const suggesting = aids.suggesting;
	const word = suggesting?.completing ? wordBefore(rich) : null;
	if (suggesting && word && word.from === suggesting.from) {
		suggest(rich, suggesting.suggesters, true, word.from, word.to, word.query);
	} else {
		closeSuggestions(rich);
	}
}

function namesOf(suggesters: Suggester[]): string {
	return suggesters.map((suggester) => suggester.name).join();
}

/** Shows the list of the items of `suggesters` for `query`, asking the server a while after the user stopped typing. */
function suggest(rich: RichEditor, suggesters: Suggester[], completing: boolean, from: number, to: number, query: string): void {
	const aids = rich.aids;
	if (!aids) {
		return;
	}
	let suggesting = aids.suggesting;
	if (suggesting && (suggesting.from !== from || namesOf(suggesting.suggesters) !== namesOf(suggesters))) {
		closeSuggestions(rich);
		suggesting = null;
	}
	if (!suggesting) {
		const list = element('ul', dressed(rich, 'antilia-rich-text-menu antilia-rich-text-suggestions', 'rich-text-menu'));
		list.id = aids.listId;
		list.setAttribute('role', 'listbox');
		list.setAttribute('aria-label', say(rich, 'suggestions'));
		list.addEventListener('mousedown', (event) => {
			// the focus stays in the text
			event.preventDefault();
			const option = event.target instanceof Element ? event.target.closest<HTMLElement>('[data-index]') : null;
			const item = option && aids.suggesting ? aids.suggesting.items[Number(option.dataset.index)] : undefined;
			if (item) {
				chooseSuggestion(rich, item);
			}
		});
		rich.host.append(list);
		suggesting = { suggesters, completing, from, to, query: null, items: [], active: 0, finding: true, list, timer: 0, asked: 0 };
		aids.suggesting = suggesting;
		const dom = rich.editor.view.dom;
		dom.setAttribute('aria-autocomplete', 'list');
		dom.setAttribute('aria-controls', list.id);
		dom.setAttribute('aria-expanded', 'true');
	}
	suggesting.to = to;
	if (suggesting.query === query) {
		placeSuggestions(rich);
		return;
	}
	suggesting.query = query;
	suggesting.finding = true;
	showSuggestions(rich);
	const current = suggesting;
	window.clearTimeout(current.timer);
	current.timer = window.setTimeout(async () => {
		const asked = ++current.asked;
		const answers = await Promise.all(current.suggesters.map((suggester) =>
			postJson(rich, 'suggest', { name: suggester.name, query })
				.then((answer) => suggestionsOf(answer.items, suggester))
				.catch(() => [] as Item[])));
		if (aids.suggesting !== current || current.asked !== asked) {
			return;
		}
		current.items = answers.flat().slice(0, 10);
		current.active = 0;
		current.finding = false;
		showSuggestions(rich);
	}, SUGGEST_DELAY);
}

function suggestionsOf(value: unknown, suggester: Suggester): Item[] {
	if (!Array.isArray(value)) {
		return [];
	}
	const text = (raw: Record<string, unknown>, name: string): string =>
		(typeof raw[name] === 'string' ? (raw[name] as string).slice(0, 500) : '');
	return value.flatMap((each): Item[] => {
		const raw = record(each);
		if (!raw || !/^[\p{L}\p{N}_.@:+-]{1,200}$/u.test(text(raw, 'id')) || !text(raw, 'label').trim()) {
			return [];
		}
		return [{ id: text(raw, 'id'), label: text(raw, 'label'), detail: text(raw, 'detail'), text: text(raw, 'text'), suggester }];
	});
}

/** Writes the list of the suggestions: its items, the active one marked, or that they are being found or none is. */
function showSuggestions(rich: RichEditor): void {
	const suggesting = rich.aids?.suggesting;
	if (!suggesting) {
		return;
	}
	const { list, items, active } = suggesting;
	const options = items.map((item, index) => {
		const option = element('li', dressed(rich, 'antilia-rich-text-menu-item', 'rich-text-menu-item'));
		showState(rich, option, 'rich-text-menu-item-active', index === active);
		option.id = `${list.id}-${index}`;
		option.dataset.index = String(index);
		option.setAttribute('role', 'option');
		option.setAttribute('aria-selected', String(index === active));
		option.append(document.createTextNode(item.suggester.insert === 'mention' ? `${item.suggester.char ?? ''}${item.label}` : item.label));
		if (item.detail) {
			option.append(element('span', 'antilia-rich-text-suggestion-detail', item.detail));
		}
		return option;
	});
	if (!options.length) {
		const status = element('li', 'antilia-rich-text-suggestion-status',
			say(rich, suggesting.finding ? 'suggestions-finding' : 'suggestions-none'));
		status.setAttribute('role', 'option');
		status.setAttribute('aria-disabled', 'true');
		options.push(status);
	}
	list.replaceChildren(...options);
	const dom = rich.editor.view.dom;
	if (items.length) {
		dom.setAttribute('aria-activedescendant', `${list.id}-${active}`);
		list.children[active]?.scrollIntoView({ block: 'nearest' });
	} else {
		dom.removeAttribute('aria-activedescendant');
	}
	placeSuggestions(rich);
}

/** Puts the list of the suggestions under the start of what it is for, or over it where there is no room under. */
function placeSuggestions(rich: RichEditor): void {
	const suggesting = rich.aids?.suggesting;
	if (!suggesting) {
		return;
	}
	const list = suggesting.list;
	const at = rich.editor.view.coordsAtPos(Math.min(suggesting.from, rich.editor.state.doc.content.size));
	const box = rich.host.getBoundingClientRect();
	const width = list.offsetWidth;
	const height = list.offsetHeight;
	const left = Math.min(Math.max(at.left - box.left, 4), Math.max(box.width - width - 4, 4));
	let top = at.bottom - box.top + 4;
	if (at.bottom + height + 4 > window.innerHeight && at.top - height - 4 > 0) {
		top = at.top - box.top - height - 4;
	}
	list.style.left = `${Math.round(left)}px`;
	list.style.top = `${Math.round(top)}px`;
}

function closeSuggestions(rich: RichEditor): void {
	const aids = rich.aids;
	const suggesting = aids?.suggesting;
	if (!aids || !suggesting) {
		return;
	}
	window.clearTimeout(suggesting.timer);
	suggesting.list.remove();
	aids.suggesting = null;
	const dom = rich.editor.view.dom;
	for (const name of ['aria-autocomplete', 'aria-controls', 'aria-expanded', 'aria-activedescendant']) {
		dom.removeAttribute(name);
	}
}

/** Puts the item chosen in place of what the user typed for it: a mention, or its text. */
function chooseSuggestion(rich: RichEditor, item: Item): void {
	const suggesting = rich.aids?.suggesting;
	if (!suggesting) {
		return;
	}
	const { from, to } = suggesting;
	closeSuggestions(rich);
	const suggester = item.suggester;
	if (suggester.insert === 'mention' && rich.options.features.has('mention')) {
		rich.editor.chain().focus().insertContentAt({ from, to }, [
			{ type: 'mention', attrs: { mention: suggester.name, id: item.id, label: `${suggester.char ?? ''}${item.label}` } },
			{ type: 'text', text: ' ' }
		]).run();
		return;
	}
	const text = suggester.char ? `${suggester.char}${item.text || item.label}` : item.text || item.label;
	const view = rich.editor.view;
	view.dispatch(view.state.tr.insertText(`${text} `, from, to).scrollIntoView());
	view.focus();
}

/** Ends the writing aids of an editor the page takes away. */
function endAids(rich: RichEditor): void {
	const aids = rich.aids;
	if (aids) {
		window.clearTimeout(aids.timer);
		aids.popover?.close(false);
		closeSuggestions(rich);
	}
}

function forget(host: HTMLElement): void {
	const rich = editors.get(host);
	if (rich) {
		window.clearTimeout(rich.timer);
		rich.scroll.end();
		cancelUploads(rich);
		endAids(rich);
		rich.editor.destroy();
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
	const rich = host && editors.get(host);
	if (host && rich) {
		placeBubble(rich);
		if (!rich.focused) {
			rich.focused = true;
			rich.entered = rich.area.value;
			if (!rich.options.disabled) {
				announce(host, 'antilia-rich-text-editor:focus');
				window.Bails?.fire(host, 'rich-text-focus');
			}
		}
	}
}

function focusout(event: FocusEvent): void {
	const host = hostOf(event.target);
	const rich = host && editors.get(host);
	if (host && rich && !(event.relatedTarget instanceof window.Node && host.contains(event.relatedTarget))) {
		rich.focused = false;
		close(rich);
		closeSuggestions(rich);
		if (rich.bubble) {
			rich.bubble.hidden = true;
		}
		if (!rich.options.disabled) {
			tellChange(rich.area, rich.entered);
			announce(host, 'antilia-rich-text-editor:blur');
		}
		if (host.hasAttribute('data-bails-on-rich-text-blur')) {
			send(host, 'rich-text-blur');
		}
	}
}

/** A press outside an open menu closes it; a click on a label of an editor's text area focuses the editor. */
function pointerdown(event: PointerEvent): void {
	for (const rich of editors.values()) {
		const popup = rich.open && popupOf(rich.open);
		if (popup && event.target instanceof window.Node && !popup.contains(event.target) && !rich.open?.contains(event.target)) {
			close(rich);
		}
	}
}

function click(event: MouseEvent): void {
	const label = event.target instanceof Element ? event.target.closest('label') : null;
	const area = label?.control;
	const host = area instanceof HTMLTextAreaElement ? hostOf(area) : null;
	const rich = host && editors.get(host);
	if (rich) {
		event.preventDefault();
		rich.editor.chain().focus().run();
	}
}

function start(): void {
	document.addEventListener('focusin', focusin);
	document.addEventListener('focusout', focusout);
	document.addEventListener('pointerdown', pointerdown);
	document.addEventListener('click', click);
	onDiscard(() => editors.keys(), restore);
	window.addEventListener('pagehide', () => editors.forEach((_, host) => announce(host, 'antilia-rich-text-editor:leave')));
	document.addEventListener(EXTENSIONS_ADDED, () => {
		scan(document);
		recolor();
	});
	const bails = window.Bails;
	bails?.onNodeAdded((element) => scan(element));
	bails?.register(SAVED_CALL, savedCall as (...args: never[]) => unknown);
	bails?.onNodeRemoving((element) => {
		for (const host of hostsIn(element)) {
			forget(host);
		}
	});
	onTextHeard((element, text) => {
		const rich = editors.get(element as HTMLElement);
		if (rich) {
			rich.heard = text;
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
