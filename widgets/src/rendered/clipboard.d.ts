import type { Adapter, Unsubscribe } from './adapter.js';
/** The attribute of a copy button, whose value is the text to copy. */
export declare const COPY = "data-antilia-copy";
/** The attribute that names the event that copies, when it is not a click. */
export declare const COPY_ON = "data-antilia-copy-on";
/** The attribute of what screen readers read once the text is copied. */
export declare const COPIED = "data-antilia-copied";
/** The attribute of the classes the button takes while it shows its check mark. */
export declare const HOST_CLASS = "data-antilia-host-class";
/** The id of the page's one status. */
export declare const STATUS = "antilia-clipboard-status";
/** How long the check mark shows, in milliseconds. */
export declare const SHOWN = 1500;
/** The name of the function an answer calls to copy a text, its field text. */
export declare const COPY_CALL = "antilia.clipboard.copy";
/** The longest text an answer copies, in characters; a longer one is refused. */
export declare const MAX_TEXT: number;
/**
 * Starts the copy buttons of the document, those an update of the page brings too, and copies the texts the server's
 * answers send; once for a document.
 *
 * @param adapter the server's, which tells of the elements an update puts into the page and calls COPY_CALL
 * @param page the document
 * @returns stops them
 */
export declare function startClipboard(adapter: Adapter, page?: Document): Unsubscribe;
