import type { Adapter, Unsubscribe } from './adapter.js';
/** The event the popover's element sends once the user closed it, with the field OPENING. */
export declare const CLOSE = "close";
/** The field of CLOSE naming the opening closed, the host's count, so a server leaves a later one open. */
export declare const OPENING = "opening";
/** The widest a bubble gets: a number and a unit of these, nothing else. */
export declare const LENGTH: RegExp;
/** The id of a trigger. */
export declare const TRIGGER_ID: RegExp;
/**
 * Starts the popovers of the document, those in it and those its updates bring, talking to the server through the
 * adapter; a document started already is not started again.
 *
 * @returns stops them
 */
export declare function startPopovers(adapter: Adapter, document?: Document): Unsubscribe;
