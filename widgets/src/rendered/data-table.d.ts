import { ANSWER_MOST, type Adapter, type Unsubscribe } from './adapter.js';
/** A body's height: a length in pixels, a share of the table's parent, or of the font's or the window's sizes. */
export declare const HEIGHT_PATTERN: RegExp;
/** A column's width: a share of the table, or a length. */
export declare const WIDTH_PATTERN: RegExp;
/** The longest value an action sends; one longer is not sent. */
export declare const VALUE_MOST = 256;
/** The table's event. */
export declare const EVENT = "action";
/** The function the server's answers call to scroll a table back into sight. */
export declare const TOP = "antilia-table-top";
export declare const ROWS_CALL = "antilia-table-rows";
export declare const POLL_PATTERN: RegExp;
/** A class a row's value adds to an element. */
export declare const CLASS_TOKEN: RegExp;
export declare const COUNT_MOST = 1000;
export declare const TEXT_MOST = 1000;
export { ANSWER_MOST };
/** The pixel widths of the header cells' columns by their content and the rows', [] without a body of a height. */
export declare function measureColumns(cells: Element[], fill?: boolean): number[];
interface Row {
    key: string;
    number: number | null;
    selected: boolean | null;
    data: Record<string, unknown>;
    hidden: string[];
    disabled: Map<string, string>;
}
interface Answer {
    rows: Row[];
    itemCount: number;
    currentPage: number | null;
    footer: Record<string, unknown> | null | undefined;
    top: boolean;
}
export declare function answerOf(sent: unknown, most: number): Answer | null;
/**
 * Starts the data tables of the document, those an update of the page brings too; once for a document.
 *
 * @param adapter the server's, which takes the tables' event, tells of the calls and of the elements an update takes
 *        out, and calls TOP
 * @param document the document
 * @returns stops them
 */
export declare function startDataTable(adapter: Adapter, document?: Document): Unsubscribe;
