/* What the code editor's module (#421) takes of the vendored CodeMirror, widgets/vendor/codemirror/: the types alone. */

declare module 'codemirror' {
	type Extension = unknown;

	interface Facet<T> {
		of(value: T): Extension;
	}

	interface Range {
		anchor: number;
		head: number;
		from: number;
		to: number;
	}

	class EditorSelection {
		static create(ranges: readonly unknown[], mainIndex?: number): EditorSelection;
		static range(anchor: number, head: number): unknown;
		readonly ranges: readonly Range[];
		readonly mainIndex: number;
		readonly main: Range;
	}

	class EditorState {
		static create(config: { doc: string; selection?: EditorSelection; extensions: Extension }): EditorState;
		static allowMultipleSelections: Facet<boolean>;
		static tabSize: Facet<number>;
		static phrases: Facet<Record<string, string>>;
		static readOnly: Facet<boolean>;
		static transactionFilter: Facet<(transaction: never) => unknown>;
		readonly doc: Text;
		readonly selection: EditorSelection;
		readonly readOnly: boolean;
		facet<T>(facet: Facet<T>): readonly T[];
		replaceSelection(text: string): TransactionSpec;
		update(...specs: TransactionSpec[]): Transaction;
	}

	type TransactionSpec = { scrollIntoView?: boolean; userEvent?: string };

	interface Transaction {
		readonly docChanged: boolean;
	}

	type InputHandler = (view: EditorView, from: number, to: number, text: string, insert: () => Transaction) => boolean;

	interface Text {
		readonly length: number;
		toString(): string;
		lineAt(position: number): { readonly from: number; readonly to: number; readonly number: number };
	}

	/** A node of a syntax tree of Lezer's. */
	interface SyntaxNode {
		readonly name: string;
		readonly from: number;
		readonly to: number;
		readonly parent: SyntaxNode | null;
		readonly firstChild: SyntaxNode | null;
		readonly lastChild: SyntaxNode | null;
		readonly nextSibling: SyntaxNode | null;
		readonly prevSibling: SyntaxNode | null;
		getChild(name: string): SyntaxNode | null;
		getChildren(name: string): SyntaxNode[];
	}

	interface Tree {
		readonly topNode: SyntaxNode;
	}

	interface Parser {
		parse(text: string): Tree;
	}

	interface Panel {
		dom: HTMLElement;
		top?: boolean;
	}

	interface Diagnostic {
		from: number;
		to: number;
		severity: 'error';
		message: string;
	}

	class EditorView {
		constructor(config: { state: EditorState });
		static theme(spec: Record<string, Record<string, string>>): Extension;
		static cspNonce: Facet<string>;
		static darkTheme: Facet<boolean>;
		static scrollMargins: Facet<(view: EditorView) => { bottom: number; right: number }>;
		static contentAttributes: Facet<Record<string, string>>;
		static updateListener: Facet<(update: never) => void>;
		static editable: Facet<boolean>;
		static inputHandler: Facet<InputHandler>;
		static domEventHandlers(handlers: { beforeinput?: (event: InputEvent, view: EditorView) => boolean }): Extension;
		static lineWrapping: Extension;
		static scrollIntoView(position: number, options?: { y?: 'nearest' | 'start' | 'end' | 'center' }): unknown;
		readonly dom: HTMLElement;
		readonly scrollDOM: HTMLElement;
		readonly state: EditorState;
		readonly documentTop: number;
		dispatch(spec: { changes?: { from: number; to: number; insert: string }; effects?: unknown; selection?: { anchor: number; head?: number }; scrollIntoView?: boolean }): void;
		dispatch(transaction: Transaction): void;
		lineBlockAt(position: number): { readonly from: number; readonly top: number };
		lineBlockAtHeight(height: number): { readonly from: number; readonly top: number };
		coordsAtPos(position: number): { readonly top: number; readonly bottom: number } | null;
		requestMeasure(request: { read: () => null; write: () => void }): void;
		focus(): void;
		destroy(): void;
	}

	class Compartment {
		of(extension: Extension): Extension;
		reconfigure(extension: Extension): unknown;
	}

	const StreamLanguage: { define(parser: unknown): { readonly parser: Parser } };
	const markdownLanguage: { readonly parser: Parser };
	const showPanel: Facet<((view: EditorView) => Panel) | null>;
	const indentUnit: Facet<string>;
	const keymap: Facet<readonly unknown[]>;
	const defaultKeymap: readonly unknown[];
	const historyKeymap: readonly unknown[];
	const searchKeymap: readonly unknown[];
	const foldKeymap: readonly unknown[];
	const closeBracketsKeymap: readonly unknown[];
	const indentWithTab: unknown;
	const classHighlighter: unknown;
	const bracketMatchingHandle: unknown;
	const completeFromList: unknown;
	const ContextTracker: unknown;
	const continuedIndent: unknown;
	const defineLanguageFacet: unknown;
	const delimitedIndent: unknown;
	const ExternalTokenizer: unknown;
	const flatIndent: unknown;
	const foldInside: unknown;
	const foldNodeProp: unknown;
	const foldService: unknown;
	const HighlightStyle: unknown;
	const ifNotIn: unknown;
	const indentNodeProp: unknown;
	const indentService: unknown;
	const IterMode: unknown;
	const Language: unknown;
	const LanguageDescription: unknown;
	const LanguageSupport: unknown;
	const LocalTokenGroup: unknown;
	const LRLanguage: unknown;
	const LRParser: unknown;
	const NodeProp: unknown;
	const NodeWeakMap: unknown;
	const parseMixed: unknown;
	const snippetCompletion: unknown;
	const styleTags: unknown;
	const sublanguageProp: unknown;
	const syntaxTree: unknown;
	const tags: unknown;

	function bracketMatching(): Extension;
	function closeBrackets(): Extension;
	function crosshairCursor(): Extension;
	function drawSelection(): Extension;
	function dropCursor(): Extension;
	function foldGutter(): Extension;
	function highlightActiveLine(): Extension;
	function highlightActiveLineGutter(): Extension;
	function highlightSelectionMatches(): Extension;
	function highlightSpecialChars(): Extension;
	function history(): Extension;
	function indentOnInput(): Extension;
	function lineNumbers(): Extension;
	function placeholder(text: string): Extension;
	function rectangularSelection(): Extension;
	function search(config?: { top?: boolean }): Extension;
	function syntaxHighlighting(highlighter: unknown): Extension;
	function highlightTree(
		tree: Tree,
		highlighter: unknown,
		putStyle: (from: number, to: number, classes: string) => void
	): void;
	function setDiagnostics(state: EditorState, diagnostics: readonly Diagnostic[]): { effects?: unknown };
	function java(): Extension;
	function javascript(config?: { typescript?: boolean }): Extension;
	function json(): Extension;
	function markdown(config?: { base?: unknown; codeLanguages?: (info: string) => unknown }): Extension;
}
