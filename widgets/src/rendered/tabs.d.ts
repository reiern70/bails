import type { Adapter, Unsubscribe } from './adapter.js';
/** The tabs' event. */
export declare const SELECT = "select";
export declare const CLOSE = "close";
/** Sent instead of `close` for a tab the server closes itself. */
export declare const CLOSING = "closing";
/** The pixels the menu keeps from the edges of the window. */
export declare const MARGIN = 4;
/**
 * Starts the tabs of the document, those an update of the page brings too; once for a document.
 *
 * @param adapter the server's, which sends their selects, tells of the selects' moments and of the elements an update
 *        puts into the page or takes out
 * @param document the document
 * @returns stops them
 */
export declare function startTabs(adapter: Adapter, document?: Document): Unsubscribe;
