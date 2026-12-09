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
	DocumentNode,
	Dropcursor,
	Editor,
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
	mergeAttributes,
	OrderedList,
	Paragraph,
	Placeholder,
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
	TrailingNode,
	Underline,
	UndoRedo,
	type Chain
} from 'tiptap';

/** An editor's element, its options as JSON. */
const HOST = '[data-antilia-rich-text-editor]';

/** The class of an editor Tiptap draws. */
const DRAWN = 'antilia-rich-text-editor';

/** How long the editor waits for the user to stop before it sends what changed, in milliseconds. */
const WAIT = 500;

/** The most a position or a scroll the server takes. */
const MOST_POSITION = 10_000_000;

/** A class of a palette, as the server writes them. */
const PALETTE_CLASS = /^antilia-(?:color|background)-[a-z]{1,16}$/;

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

/** What browsers ignore in an address, which hides no scheme then. */
const IGNORED = /[\u0000-\u0020\u007f-\u00a0\u1680\u180e\u2000-\u2029\u205f\u3000\ufeff]/g;

type Attributes = Record<string, unknown>;

interface Options {
	features: Set<string>;
	colors: string[];
	backgrounds: string[];
	otherSites: boolean;
	headingLevels: number[];
	limit: number | null;
	count: string | null;
	task: string | null;
	readOnly: boolean;
	disabled: boolean;
	spellcheck: boolean | null;
	language: string | null;
	placeholder: string | null;
	label: string | null;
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
	content: HTMLElement;
	toolbar: HTMLElement | null;
	bubble: HTMLElement | null;
	status: HTMLElement | null;
	options: Options;
	/** The HTML the server last heard. */
	text: string;
	/** The state the server last heard, as its fields. */
	sent: string;
	timer: number;
	focused: boolean;
	/** The tool whose menu or form is open. */
	open: HTMLButtonElement | null;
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
		features: new Set(strings(raw.features, /^[a-zA-Z]{1,32}$/)),
		colors: strings(raw.colors, PALETTE_CLASS),
		backgrounds: strings(raw.backgrounds, PALETTE_CLASS),
		otherSites: flag('otherSites'),
		headingLevels: Array.isArray(raw.headingLevels)
			? raw.headingLevels.filter((level): level is number => Number.isInteger(level) && level >= 1 && level <= 6)
			: [],
		limit: typeof limit === 'number' && Number.isInteger(limit) && limit > 0 ? limit : null,
		count: text('count'),
		task: text('task'),
		readOnly: flag('readOnly'),
		disabled: flag('disabled'),
		spellcheck: typeof raw.spellcheck === 'boolean' ? raw.spellcheck : null,
		language: language !== null && LANGUAGE.test(language) ? language : null,
		placeholder: text('placeholder'),
		label: text('label')
	};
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

/** The color behind the text, a class of its palette on a <mark>. */
function textBackground(classes: string[]) {
	return Mark.create({
		name: 'textBackground',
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
			return [{ tag: 'mark' }];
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

/** Links to safe addresses, with the class and the size of a file attached when the editor takes them. */
function link(attachments: boolean) {
	return Link.extend({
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

/** The types of the nodes the text's alignment aligns, those of the features of `has`. */
function alignedTypes(has: (feature: string) => boolean): string[] {
	return [
		'paragraph',
		...(has('heading') ? ['heading'] : []),
		...(has('table') ? ['tableCell', 'tableHeader'] : [])
	];
}

/** The extensions of an editor of `options`. */
function extensionsOf(options: Options): unknown[] {
	const has = (feature: string): boolean => options.features.has(feature);
	const extensions: unknown[] = [
		DocumentNode,
		Paragraph,
		TextNode,
		HardBreak,
		UndoRedo,
		Dropcursor.configure({ class: 'antilia-rich-text-drop-cursor', color: false }),
		Gapcursor,
		TrailingNode
	];
	const optional: Array<[string, unknown]> = [
		['bold', Bold],
		['italic', Italic],
		['underline', Underline],
		['strike', Strike],
		['code', Code],
		['superscript', Superscript],
		['subscript', Subscript],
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
		extensions.push(textColor(options.colors.filter((each) => each.startsWith('antilia-color-'))));
	}
	if (has('textBackground')) {
		extensions.push(textBackground(options.backgrounds.filter((each) => each.startsWith('antilia-background-'))));
	}
	if (has('link') || has('attachment')) {
		extensions.push(link(has('attachment')));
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
		extensions.push(textAlign(alignedTypes(has)));
	}
	if (options.placeholder) {
		extensions.push(Placeholder.configure({ placeholder: options.placeholder, emptyEditorClass: 'is-editor-empty' }));
	}
	if (options.count !== null || options.limit !== null) {
		extensions.push(CharacterCount.configure({ limit: options.limit }));
	}
	return extensions;
}

/** The HTML of the text, empty for none. */
function htmlOf(editor: Editor): string {
	return editor.isEmpty ? '' : editor.getHTML();
}

/** The fields of what the editor shows, the text among them when the server has not heard it. */
function fieldsOf(rich: RichEditor): { fields: Record<string, string | number>; key: string; text: string } {
	const selection = rich.editor.state.selection;
	const fields: Record<string, string | number> = {
		anchor: Math.min(selection.anchor, MOST_POSITION),
		head: Math.min(selection.head, MOST_POSITION),
		top: Math.min(Math.round(rich.content.scrollTop), MOST_POSITION),
		left: Math.min(Math.round(rich.content.scrollLeft), MOST_POSITION)
	};
	const key = JSON.stringify(fields);
	const text = htmlOf(rich.editor);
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

function later(host: HTMLElement): void {
	const rich = editors.get(host);
	if (rich) {
		window.clearTimeout(rich.timer);
		rich.timer = window.setTimeout(() => send(host, 'rich-text-change'), WAIT);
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
		superscript: () => chain.toggleSuperscript(),
		subscript: () => chain.toggleSubscript(),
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

/** Shows the tools as the text is where the cursor is: pressed, or not, and whether they can run. */
function refresh(rich: RichEditor): void {
	const editor = rich.editor;
	for (const button of [...tools(rich.toolbar), ...tools(rich.bubble)]) {
		const tool = button.dataset.tool ?? '';
		if (button.hasAttribute('aria-pressed')) {
			button.setAttribute('aria-pressed', String(pressed(editor, tool)));
		}
		if (tool === 'heading') {
			const level = [1, 2, 3, 4, 5, 6].find((each) => editor.isActive('heading', { level: each })) ?? 0;
			const items = Array.from(button.parentElement?.querySelectorAll<HTMLElement>('[data-level]') ?? []);
			for (const item of items) {
				item.setAttribute('aria-checked', String(item.dataset.level === String(level)));
			}
			const label = button.querySelector('.antilia-rich-text-tool-label');
			const current = items.find((item) => item.dataset.level === String(level));
			if (label && current) {
				label.textContent = current.textContent;
			}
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
					item.setAttribute('aria-checked', String(item.dataset.color === color));
				}
			}
		} else if (tool === 'link' || tool === 'image') {
			button.classList.toggle('antilia-rich-text-tool-active', editor.isActive(tool));
		} else if (tool !== 'table') {
			button.setAttribute('aria-disabled', String(!command(editor, tool, true)));
		}
	}
	for (const item of rich.toolbar?.querySelectorAll<HTMLElement>('[data-command]') ?? []) {
		const can = tableCommand(editor.can().chain(), item.dataset.command ?? '');
		item.setAttribute('aria-disabled', String(!can?.run()));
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
	status.textContent = rich.options.count.replace('{0}', String(characters)).replace('{1}', String(counter.words()));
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
	if (focusTool) {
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

function openPopup(rich: RichEditor, button: HTMLButtonElement): void {
	const popup = popupOf(button);
	if (!popup) {
		return;
	}
	close(rich);
	const tool = button.dataset.tool ?? '';
	if (tool === 'link' || tool === 'image') {
		fill(rich, tool, popup);
	}
	popup.hidden = false;
	button.setAttribute('aria-expanded', 'true');
	rich.open = button;
	const first =
		popup.querySelector<HTMLElement>('input') ??
		itemsOf(popup).find((item) => item.getAttribute('aria-checked') === 'true') ??
		itemsOf(popup)[0];
	first?.focus();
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
		(palette.includes(color) ? chain.setMark(tool, { color }) : chain.unsetMark(tool)).run();
	} else if (tool === 'table') {
		tableCommand(chain, item.dataset.command ?? '')?.run();
	}
	close(rich);
}

/** A tool clicked: its command, or its menu or form opened or closed. */
function useTool(rich: RichEditor, button: HTMLButtonElement): void {
	if (button.getAttribute('aria-disabled') === 'true') {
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
	if (tool === 'link' && button.closest('.antilia-rich-text-bubble')) {
		const own = rich.toolbar?.querySelector<HTMLButtonElement>('button[data-tool="link"]');
		if (own) {
			openPopup(rich, own);
		} else if (rich.editor.isActive('link')) {
			rich.editor.chain().focus().extendMarkRange('link').unsetLink().run();
		}
		return;
	}
	close(rich);
	command(rich.editor, tool, false);
}

/** Places the bubble menu over the selection, or hides it. */
function placeBubble(rich: RichEditor): void {
	const bubble = rich.bubble;
	if (!bubble) {
		return;
	}
	const selection = rich.editor.state.selection;
	const inside = rich.host.contains(document.activeElement);
	if (selection.empty || selection.node || !inside || rich.open) {
		bubble.hidden = true;
		return;
	}
	const view = rich.editor.view;
	const start = view.coordsAtPos(selection.from);
	const end = view.coordsAtPos(selection.to);
	const box = rich.host.getBoundingClientRect();
	const scroller = rich.content.getBoundingClientRect();
	if (end.bottom < scroller.top || start.top > scroller.bottom) {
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
	} else if (event.key === 'ArrowDown' && (event.target as HTMLElement).hasAttribute('aria-haspopup')) {
		event.preventDefault();
		openPopup(rich, event.target as HTMLButtonElement);
	} else if (event.key === 'Escape') {
		event.preventDefault();
		rich.editor.chain().focus().run();
	}
}

/** The keys of an open menu or form. */
function popupKey(rich: RichEditor, popup: HTMLElement, event: KeyboardEvent): void {
	if (event.key === 'Escape') {
		event.preventDefault();
		event.stopPropagation();
		close(rich, true);
		return;
	}
	if (popup.classList.contains('antilia-rich-text-form')) {
		if (event.key === 'Enter' && event.target instanceof HTMLInputElement) {
			event.preventDefault();
			formAction(rich, popup, 'apply');
		}
		return;
	}
	const items = itemsOf(popup);
	const at = items.indexOf(event.target as HTMLElement);
	const to = {
		ArrowDown: at + 1,
		ArrowRight: at + 1,
		ArrowUp: at - 1,
		ArrowLeft: at - 1,
		Home: 0,
		End: items.length - 1
	}[event.key];
	if (to !== undefined && items.length > 0) {
		event.preventDefault();
		items[(to + items.length) % items.length].focus();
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
			const item = target?.closest<HTMLElement>('.antilia-rich-text-menu-item, .antilia-rich-text-palette-color');
			if (item) {
				choose(rich, item);
				return;
			}
			const button = target?.closest<HTMLButtonElement>('button.antilia-rich-text-tool');
			if (button) {
				useTool(rich, button);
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
			placeBubble(rich);
			later(host);
		},
		{ passive: true }
	);
}

function draw(host: HTMLElement): void {
	if (editors.has(host)) {
		return;
	}
	const area = host.querySelector<HTMLTextAreaElement>(':scope > textarea.antilia-rich-text-editor-loading');
	const content = host.querySelector<HTMLElement>(':scope > .antilia-rich-text-scroller > .antilia-rich-text-content');
	const options = optionsOf(host);
	if (!area || !content || !options) {
		return;
	}
	const text = area.value;
	const shown = shownOf(host);
	const writable = !options.readOnly && !options.disabled;
	const name = nameOf(area, options);
	const attributes: Record<string, string> = {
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
		element: content,
		extensions: extensionsOf(options) as never[],
		content: text,
		editable: writable,
		injectCSS: false,
		editorProps: {
			attributes,
			handleKeyDown: (_view: unknown, event: KeyboardEvent) => {
				if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === 's') {
					event.preventDefault();
					send(host, 'rich-text-save');
					return true;
				}
				return false;
			}
		},
		onUpdate: () => {
			if (rich) {
				area.value = htmlOf(rich.editor);
				later(host);
			}
		},
		onSelectionUpdate: () => later(host),
		onTransaction: () => {
			if (rich) {
				refresh(rich);
				placeBubble(rich);
			}
		}
	});
	area.classList.replace('antilia-rich-text-editor-loading', 'antilia-rich-text-editor-field');
	area.tabIndex = -1;
	area.setAttribute('aria-hidden', 'true');
	host.classList.add(DRAWN);
	const toolbar = host.querySelector<HTMLElement>(':scope > .antilia-rich-text-toolbar');
	const bubble = host.querySelector<HTMLElement>(':scope > .antilia-rich-text-bubble');
	if (toolbar) {
		toolbar.hidden = false;
	}
	rich = {
		editor,
		host,
		area,
		content,
		toolbar,
		bubble,
		status: host.querySelector<HTMLElement>(':scope > .antilia-rich-text-status'),
		options,
		text: htmlOf(editor),
		sent: '',
		timer: 0,
		focused: false,
		open: null
	};
	editors.set(host, rich);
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
	refresh(rich);
	const drawn = rich;
	drawn.sent = fieldsOf(drawn).key;
	window.requestAnimationFrame(() => {
		content.scrollTop = shown.top;
		content.scrollLeft = shown.left;
		drawn.sent = fieldsOf(drawn).key;
	});
}

function forget(host: HTMLElement): void {
	const rich = editors.get(host);
	if (rich) {
		window.clearTimeout(rich.timer);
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
			if (!rich.options.disabled) {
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
		if (rich.bubble) {
			rich.bubble.hidden = true;
		}
		send(host, 'rich-text-blur');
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
