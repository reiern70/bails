/* What the rich text editor's module (#422) takes of the vendored Tiptap 3, widgets/vendor/tiptap/: the types alone. */

declare module 'tiptap' {
	type Attributes = Record<string, unknown>;

	/** A node or a mark of ProseMirror, as the module reads them. */
	interface PmNode {
		readonly type: {
			readonly name: string;
			readonly spec: { readonly tableRole?: string };
			create(attrs: Attributes, content: PmNode[], marks: readonly unknown[]): PmNode;
		};
		readonly attrs: Attributes;
		readonly textContent: string;
		readonly content: { readonly size: number };
		readonly isTextblock: boolean;
		readonly isText: boolean;
		readonly isLeaf: boolean;
		readonly text?: string;
		readonly nodeSize: number;
		readonly marks: readonly PmMark[];
		readonly lastChild: PmNode | null;
		eq(other: PmNode): boolean;
		cut(from: number, to?: number): PmNode;
		resolve(position: number): unknown;
		nodeAt(position: number): PmNode | null;
		forEach(visit: (child: PmNode, offset: number) => void): void;
		textBetween(from: number, to: number, blockSeparator?: string, leafText?: string): string;
	}

	interface ResolvedPos {
		readonly pos: number;
		readonly parent: PmNode;
		readonly parentOffset: number;
		marks(): readonly PmMark[];
	}

	interface Selection {
		readonly from: number;
		readonly to: number;
		readonly anchor: number;
		readonly head: number;
		readonly empty: boolean;
		readonly node?: PmNode;
		readonly $from: ResolvedPos;
	}

	/** How a change maps the positions of the text before it to those after it. */
	interface Mapping {
		map(position: number, assoc?: number): number;
	}

	interface Transaction {
		readonly mapping: Mapping;
		readonly docChanged: boolean;
		readonly doc: unknown;
		getMeta(key: unknown): unknown;
		setMeta(key: unknown, value: unknown): Transaction;
		setSelection(selection: unknown): Transaction;
		insertText(text: string, from?: number, to?: number): Transaction;
		delete(from: number, to: number): Transaction;
		replaceWith(from: number, to: number, content: unknown): Transaction;
		setNodeMarkup(position: number, type: undefined, attributes: Attributes): Transaction;
		scrollIntoView(): Transaction;
	}

	interface EditorState {
		readonly doc: PmNode & {
			descendants(visit: (node: PmNode & { readonly isText: boolean; readonly marks: readonly PmMark[]; readonly nodeSize: number }, position: number) => boolean | void): void;
		};
		readonly selection: Selection;
		readonly tr: Transaction;
		apply(transaction: Transaction): EditorState;
	}

	/** A mark of ProseMirror, as the module reads it. */
	interface PmMark {
		readonly type: { readonly name: string };
		readonly attrs: Attributes;
	}

	interface EditorView {
		readonly dom: HTMLElement;
		readonly state: EditorState;
		dispatch(transaction: unknown): void;
		updateState(state: EditorState): void;
		coordsAtPos(position: number): { left: number; right: number; top: number; bottom: number };
		posAtCoords(coords: { left: number; top: number }): { pos: number; inside: number } | null;
		hasFocus(): boolean;
		focus(): void;
	}

	/** A chain of the commands the module runs, then run(). */
	interface Chain {
		run(): boolean;
		command(act: (props: { tr: Transaction }) => boolean): Chain;
		focus(position?: 'end'): Chain;
		toggleBold(): Chain;
		toggleItalic(): Chain;
		toggleUnderline(): Chain;
		toggleStrike(): Chain;
		toggleCode(): Chain;
		toggleSuperscript(): Chain;
		toggleSubscript(): Chain;
		toggleBulletList(): Chain;
		toggleOrderedList(): Chain;
		toggleTaskList(): Chain;
		toggleBlockquote(): Chain;
		toggleCodeBlock(): Chain;
		setHorizontalRule(): Chain;
		setParagraph(): Chain;
		setCodeBlock(attributes?: Attributes): Chain;
		setHeading(attributes: { level: number }): Chain;
		setMark(name: string, attributes: Attributes): Chain;
		unsetMark(name: string): Chain;
		unsetAllMarks(): Chain;
		clearNodes(): Chain;
		undo(): Chain;
		redo(): Chain;
		updateAttributes(name: string, attributes: Attributes): Chain;
		extendMarkRange(name: string): Chain;
		setLink(attributes: Attributes): Chain;
		unsetLink(): Chain;
		insertContent(content: unknown): Chain;
		insertContentAt(position: number | { from: number; to: number }, content: unknown): Chain;
		setNodeSelection(position: number): Chain;
		setTextSelection(position: number | { from: number; to: number }): Chain;
		deleteRange(range: { from: number; to: number }): Chain;
		scrollIntoView(): Chain;
		setImage(attributes: Attributes): Chain;
		deleteSelection(): Chain;
		insertTable(options: { rows: number; cols: number; withHeaderRow: boolean }): Chain;
		addRowBefore(): Chain;
		addRowAfter(): Chain;
		deleteRow(): Chain;
		addColumnBefore(): Chain;
		addColumnAfter(): Chain;
		deleteColumn(): Chain;
		toggleHeaderRow(): Chain;
		deleteTable(): Chain;
		setContent(content: string | object, options: { contentType: 'html' | 'markdown' | 'json' }): Chain;
	}

	/** A link as the reader of Markdown gives it. */
	interface MarkdownToken {
		readonly href?: string;
		readonly title?: string | null;
		readonly text?: string;
		readonly tokens?: readonly unknown[];
	}

	/** What reads the Markdown inside a mark. */
	interface MarkdownHelpers {
		parseInline(tokens: readonly unknown[]): unknown;
		applyMark(name: string, content: unknown, attributes: Attributes): unknown;
	}

	interface Extensionish {
		readonly name: string;
	}

	interface Config {
		name?: string;
		[key: string]: unknown;
	}

	interface Configurable extends Extensionish {
		configure(options?: Record<string, unknown>): Configurable;
		extend(config: Config): Configurable;
	}

	/** A type of node or mark of the schema, with the rules reading it and how it is written. */
	interface SchemaType {
		readonly spec: { readonly parseDOM?: readonly { readonly tag?: string }[] };
	}

	class Editor {
		readonly isEditable: boolean;
		readonly schema: {
			readonly nodes: Record<string, SchemaType>;
			readonly marks: Record<string, SchemaType>;
			nodeFromJSON(json: unknown): PmNode;
		};
		/** The reader and writer of Markdown, of an editor that keeps it. */
		readonly markdown?: { parse(text: string): unknown };
		constructor(options: {
			/** Null for an editor that `mount` puts on the page. */
			element: Element | null;
			extensions: Extensionish[];
			content: string | object;
			contentType: 'html' | 'markdown' | 'json';
			editable: boolean;
			injectCSS: boolean;
			editorProps: Record<string, unknown>;
			onUpdate?: () => void;
			onSelectionUpdate?: (props: { transaction: { docChanged: boolean } }) => void;
			onTransaction?: () => void;
		});
		readonly view: EditorView;
		readonly state: EditorState;
		readonly isEmpty: boolean;
		readonly isFocused: boolean;
		readonly storage: Record<string, { characters?: () => number; words?: () => number }>;
		getHTML(): string;
		getMarkdown(): string;
		getJSON(): object;
		chain(): Chain;
		can(): { chain(): Chain };
		isActive(name: string | Attributes, attributes?: Attributes): boolean;
		getAttributes(name: string): Attributes;
		mount(element: Element): void;
		destroy(): void;
	}

	const Extension: { create(config: Config): Configurable };
	const Mark: { create(config: Config): Configurable };
	const TiptapNode: { create(config: Config): Configurable };
	function mergeAttributes(...attributes: Attributes[]): Attributes;
	/** The body of a document of its own that holds `html`, parsed through the editor's Trusted Types policy (#1096). */
	function elementFromString(html: string): HTMLElement;

	/** ProseMirror's parser of a schema. */
	const SchemaParser: { fromSchema(schema: unknown): { parse(dom: ParentNode): PmNode; parseSlice(dom: ParentNode, how: unknown): unknown } };

	class TextSelection {
		static between(anchor: unknown, head: unknown): unknown;
		static create(doc: unknown, anchor: number, head?: number): unknown;
	}

	/** A widget of ProseMirror's, drawn at a position of the text without being of it. */
	interface Decoration {
		readonly from: number;
		readonly to: number;
		readonly spec: Attributes;
	}

	interface DecorationSet {
		map(mapping: Mapping, doc: unknown): DecorationSet;
		add(doc: unknown, decorations: Decoration[]): DecorationSet;
		remove(decorations: Decoration[]): DecorationSet;
		find(start?: number, end?: number, predicate?: (spec: Attributes) => boolean): Decoration[];
	}

	const Decoration: {
		widget(position: number, element: HTMLElement, spec?: Attributes): Decoration;
		inline(from: number, to: number, attributes: Record<string, string>, spec?: Attributes): Decoration;
		node(from: number, to: number, attributes: Record<string, string>, spec?: Attributes): Decoration;
	};
	const DecorationSet: { readonly empty: DecorationSet; create(doc: unknown, decorations: Decoration[]): DecorationSet };

	class PluginKey {
		constructor(name: string);
		getState(state: EditorState): unknown;
	}

	class Plugin {
		constructor(spec: Record<string, unknown>);
	}

	const Blockquote: Configurable;
	const Bold: Configurable;
	const BulletList: Configurable;
	const CharacterCount: Configurable;
	const Code: Configurable;
	const CodeBlock: Configurable;
	const DocumentNode: Configurable;
	const Dropcursor: Configurable;
	const Gapcursor: Configurable;
	const HardBreak: Configurable;
	const Heading: Configurable;
	const Markdown: Configurable;
	const HorizontalRule: Configurable;
	const ImageNode: Configurable;
	const Italic: Configurable;
	const Link: Configurable;
	const ListItem: Configurable;
	const ListKeymap: Configurable;
	const OrderedList: Configurable;
	const Paragraph: Configurable;
	const Placeholder: Configurable;
	const Strike: Configurable;
	const Subscript: Configurable;
	const Superscript: Configurable;
	const Table: Configurable;
	const TableCell: Configurable;
	const TableHeader: Configurable;
	const TableRow: Configurable;
	const TaskItem: Configurable;
	const TaskList: Configurable;
	const TextNode: Configurable;
	const TrailingNode: Configurable;
	const Underline: Configurable;
	const UndoRedo: Configurable;
}
