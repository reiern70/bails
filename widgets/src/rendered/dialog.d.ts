import type { Adapter, Unsubscribe } from './adapter.js';
/** The event the dialog's element sends to be closed. */
export declare const CLOSE = "close";
/** The event the dialog's element sends, staying open, when it asks the server to close it. */
export declare const CLOSING = "closing";
/** The widths the dialog takes: a number and a unit of these, nothing else. */
export declare const LENGTH: RegExp;
/**
 * Starts the dialogs of the document, those in it and those its updates bring, talking to the server through the
 * adapter; a document started already is not started again.
 *
 * @returns stops them
 */
export declare function startDialogs(adapter: Adapter, document?: Document): Unsubscribe;
