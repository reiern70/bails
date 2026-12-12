import type { Adapter, Unsubscribe } from './adapter.js';
/**
 * Starts the date pickers of the document, those an update of the page brings too; once for a document.
 *
 * @param adapter the server's, which tells of the elements an update puts into the page or takes out, and of the
 *        changes the server takes or refuses
 * @param page the document
 * @returns stops them
 */
export declare function startDatePickers(adapter: Adapter, page?: Document): Unsubscribe;
