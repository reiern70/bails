import type { Adapter, Unsubscribe } from './adapter.js';
/** The places of the notifications: the corners, and the middles of the edges. */
export declare const POSITIONS: readonly string[];
/** How long a notification takes to leave, its style sheet's animation, before it is taken out of the page. */
export declare const LEAVE = 200;
/** How many notifications a stack shows at most when its host does not say. */
export declare const MAX = 5;
/** How many notifications of calls may wait to be shown at once; the oldest go first past that. */
export declare const PENDING = 50;
/** The name of the function an answer calls to show a notification. */
export declare const SHOW = "antilia.notifications.show";
/** The call of an answer closing every notification shown, and those of calls not shown yet. */
export declare const CLOSE_ALL = "antilia.notifications.close-all";
/**
 * Starts the notifications of the document, those an update of the page brings too, and shows those the server's
 * answers call for; once for a document.
 *
 * @param adapter the server's, which tells of the elements an update puts into the page or takes out, and calls SHOW
 *        and CLOSE_ALL
 * @param document the document
 * @returns stops them
 */
export declare function startNotifications(adapter: Adapter, document?: Document): Unsubscribe;
