import type { Adapter, Unsubscribe } from './adapter.js';
/**
 * Starts the auto-completes of the document, those an update of the page brings too; once for a document.
 *
 * @param adapter the server's, which makes the URLs the choices are asked for at, and tells of the elements an update
 *        puts into the page or takes out, and of the changes the server takes or refuses
 * @param page the document
 * @returns stops them, and the searches on their way
 */
export declare function startAutocompletes(adapter: Adapter, page?: Document): Unsubscribe;
