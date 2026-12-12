import type { Adapter, Unsubscribe } from './adapter.js';
/** The pixels a submenu keeps from the edges of the window. */
export declare const MARGIN = 8;
/** How long the pointer rests on an item before its submenu opens, in milliseconds. */
export declare const REST = 150;
/** How long the pointer is away from a menu that opens on hover before its submenus close, in milliseconds. */
export declare const AWAY = 400;
/**
 * How long after the pointer opened a submenu of the bar a click on its item leaves it open, in milliseconds: the click
 * of a user who did not wait for it.
 */
export declare const GRACE = 600;
/**
 * Starts the menus of the document, those an update of the page brings too; once for a document.
 *
 * @param adapter the server's, which tells of the elements an update puts into the page or takes out
 * @param document the document
 * @returns stops them
 */
export declare function startMenu(adapter: Adapter, document?: Document): Unsubscribe;
