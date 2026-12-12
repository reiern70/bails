import { type Adapter, type Unsubscribe } from '../adapter.js';
/** A listener of a topic of Bails' client: the topic's event, then what the topic publishes. */
type Subscriber = (event: unknown, payload: unknown) => void;
/** The part of Bails' client, window.Bails, the adapter uses. */
export interface BailsClient {
    fire(element: Element, event: string, fields?: Record<string, unknown>): boolean;
    onNodeAdded(listener: (element: Element) => void): Unsubscribe;
    onNodeRemoving?(listener: (element: Element) => void): Unsubscribe;
    register?(name: string, fn: (...args: never[]) => unknown): void;
    Event?: {
        Topic?: Readonly<Record<string, string>>;
        subscribe?(topic: string, subscriber: Subscriber): Unsubscribe;
    };
}
/** The attribute whose URL takes an event, followed by the event's name. */
export declare const BAILS_EVENT_PREFIX = "data-bails-on-";
/** The name of the meta element of the request token. */
export declare const BAILS_TOKEN = "bails-token";
/** The header of the request token on a module's own requests. */
export declare const BAILS_TOKEN_HEADER = "Bails-Token";
/** The name of the meta element of the page's state, which a module's own request carries as BAILS_STATE_PARAM. */
export declare const BAILS_STATE = "bails-state";
/** The parameter of the page's state. */
export declare const BAILS_STATE_PARAM = "s";
/**
 * @param client gives Bails' client, which the adapter asks for each time
 * @returns the adapter of a page Bails wrote
 */
export declare function bailsAdapter(client?: () => BailsClient | undefined): Adapter;
export {};
