import type { Adapter, Unsubscribe } from './adapter.js';
/** The attribute of an element given scroll bars: x, y, both, or empty for the axes its CSS scrolls along. */
export declare const SCROLLBAR = "data-antilia-scrollbar";
/** The attribute of the CSS selector, relative to the element, of a header staying at its top. */
export declare const HEADER = "data-antilia-scrollbar-header";
/** The function an answer calls to scroll an element: `antilia-scrollbar({ id, to, top, left, element, smooth })`. */
export declare const SCROLL_CALL = "antilia-scrollbar";
/** The class of the wrapper holding an element and its bars. */
export declare const WRAPPER = "antilia-scrollbar";
/** The elements given scroll bars. */
export declare const HOSTS = "[data-antilia-scrollbar], .antilia-scrollbar > :first-child, .ant-data-table-body";
/**
 * Gives the hosts of the document their scroll bars, those an update of the page brings too, takes the bars of those
 * it takes out, and scrolls the hosts the server's answers ask to; once for a document.
 *
 * @param adapter the server's, which tells of the elements an update puts into the page and calls SCROLL_CALL
 * @param document the document
 * @returns stops them, taking all the bars
 */
export declare function startScrollbars(adapter: Adapter, document?: Document): Unsubscribe;
