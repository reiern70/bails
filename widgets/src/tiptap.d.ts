/* What the rich text editor's module (#422) takes of the vendored Tiptap 3, widgets/vendor/tiptap/: the types alone. */

declare module 'tiptap' {
	type Attributes = Record<string, unknown>;

	/** A node or a mark of ProseMirror, as the module reads them. */
	interface PmNode {
		readonly type: { readonly name: string };
		readonly attrs: Attributes;
		readonly textContent: string;
		readonly content: { readonly size: number };
		resolve(position: number): unknown;
	}

	interface Selection {
		readonly from: number;
		readonly to: number;
		readonly anchor: number;
		readonly head: number;
		readonly empty: boolean;
		readonly node?: PmNode;
	}

	interface EditorState {
		readonly doc: PmNode;
		readonly selection: Selection;
		readonly tr: { setSelection(selection: unknown): unknown };
	}

	interface EditorView {
		readonly dom: HTMLElement;
		readonly state: EditorState;
		dispatch(transaction: unknown): void;
		coordsAtPos(position: number): { left: number; right: number; top: number; bottom: number };
		hasFocus(): boolean;
	}

	/** A chain of the commands the module runs, then run(). */
	interface Chain {
		run(): boolean;
		focus(): Chain;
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

	class Editor {
		constructor(options: {
			element: Element;
			extensions: Extensionish[];
			content: string;
			editable: boolean;
			injectCSS: boolean;
			editorProps: Record<string, unknown>;
			onUpdate?: () => void;
			onSelectionUpdate?: () => void;
			onTransaction?: () => void;
		});
		readonly view: EditorView;
		readonly state: EditorState;
		readonly isEmpty: boolean;
		readonly isFocused: boolean;
		readonly storage: Record<string, { characters?: () => number; words?: () => number }>;
		getHTML(): string;
		chain(): Chain;
		can(): { chain(): Chain };
		isActive(name: string | Attributes, attributes?: Attributes): boolean;
		getAttributes(name: string): Attributes;
		destroy(): void;
	}

	const Extension: { create(config: Config): Configurable };
	const Mark: { create(config: Config): Configurable };
	const TiptapNode: { create(config: Config): Configurable };
	function mergeAttributes(...attributes: Attributes[]): Attributes;

	const TextSelection: { between(anchor: unknown, head: unknown): unknown };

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
