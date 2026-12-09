/* What the code editor's module (#421) takes of the vendored CodeMirror, widgets/vendor/codemirror/: the types alone. */

declare module 'codemirror' {
	type Extension = unknown;

	interface Facet<T> {
		of(value: T): Extension;
	}

	interface Range {
		anchor: number;
		head: number;
	}

	class EditorSelection {
		static create(ranges: readonly unknown[], mainIndex?: number): EditorSelection;
		static range(anchor: number, head: number): unknown;
		readonly ranges: readonly Range[];
		readonly mainIndex: number;
	}

	class EditorState {
		static create(config: { doc: string; selection?: EditorSelection; extensions: Extension }): EditorState;
		static allowMultipleSelections: Facet<boolean>;
		static tabSize: Facet<number>;
		static phrases: Facet<Record<string, string>>;
		static readOnly: Facet<boolean>;
		static transactionFilter: Facet<(transaction: never) => unknown>;
		readonly doc: { readonly length: number; toString(): string };
		readonly selection: EditorSelection;
	}

	class EditorView {
		constructor(config: { state: EditorState });
		static theme(spec: Record<string, Record<string, string>>): Extension;
		static cspNonce: Facet<string>;
		static contentAttributes: Facet<Record<string, string>>;
		static updateListener: Facet<(update: never) => void>;
		static editable: Facet<boolean>;
		static lineWrapping: Extension;
		readonly dom: HTMLElement;
		readonly scrollDOM: HTMLElement;
		readonly state: EditorState;
		dispatch(spec: { effects?: unknown }): void;
		focus(): void;
		destroy(): void;
	}

	class Compartment {
		of(extension: Extension): Extension;
		reconfigure(extension: Extension): unknown;
	}

	const StreamLanguage: { define(parser: unknown): Extension };
	const indentUnit: Facet<string>;
	const keymap: Facet<readonly unknown[]>;
	const defaultKeymap: readonly unknown[];
	const historyKeymap: readonly unknown[];
	const searchKeymap: readonly unknown[];
	const foldKeymap: readonly unknown[];
	const closeBracketsKeymap: readonly unknown[];
	const indentWithTab: unknown;
	const classHighlighter: unknown;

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
	function java(): Extension;
	function javascript(config?: { typescript?: boolean }): Extension;
	function json(): Extension;
	function markdown(config?: { codeLanguages?: (info: string) => unknown }): Extension;
}
