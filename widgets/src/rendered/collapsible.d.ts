import type { Adapter, Unsubscribe } from './adapter.js';
/** The attribute of a panel's <details> whose server remembers it: whether the server knows it expanded. */
export declare const EXPANDED = "data-antilia-expanded";
/** The event a toggle sends, with the field open. */
export declare const TOGGLE = "toggle";
/**
 * Starts the collapsible panels of the document; once for a document.
 *
 * @param adapter the server's, which takes the toggles
 * @param page the document
 * @returns stops them
 */
export declare function startCollapsibles(adapter: Adapter, page?: Document): Unsubscribe;
