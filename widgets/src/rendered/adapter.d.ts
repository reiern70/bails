/** Stops listening. */
export type Unsubscribe = () => void;
/** A field's value: null and undefined send nothing, an array a field for each of its items. */
export type FieldValue = string | number | boolean | null | undefined | readonly (string | number | boolean)[];
/** The fields an event carries, by their names. */
export type Fields = Readonly<Record<string, FieldValue>>;
/** A field as a request carries it. */
export interface Field {
    name: string;
    value: string;
}
/** A call an element of the page makes to the server: the same object at each of its moments. */
export interface Call {
    /** The element that makes it. */
    readonly element: Element;
    /** Its event. */
    readonly event: string;
    /** The fields it sends, as they were when it started. */
    readonly fields: Fields;
}
/** The moments of a call: it starts, the server took it, it is over, taken or not. */
export type CallPhase = 'start' | 'success' | 'done';
/** The names of the functions a server's answer calls: lowercase letters, digits, dots and dashes, a letter first. */
export declare const CALL_NAME: RegExp;
export declare const ANSWER_MOST = 4000000;
/** How a module talks to the server that wrote its markup. */
export interface Adapter {
    /** The server: 'bails', 'wicket' or 'none'. */
    readonly name: string;
    /** Sends the event of the element to the server; false when the server takes no such event there, or is not in the page. */
    fire(element: Element, event: string, fields?: Fields): boolean;
    /** Whether the element itself, not one around it, sends the event to the server, which is in the page to take it. */
    takes(element: Element, event: string): boolean;
    /** Calls the listener with each element an update of the page puts into it. */
    onNodeAdded(listener: (element: Element) => void): Unsubscribe;
    /** Calls the listener with each element an update of the page is about to take out of it. */
    onNodeRemoving(listener: (element: Element) => void): Unsubscribe;
    /** Calls the listener at each moment of each call the page's elements make, with the same call each time. */
    onCall(listener: (call: Call, phase: CallPhase) => void): Unsubscribe;
    /**
     * Registers the function the server's answers call by the name, which gets the call's argument; throws for a name
     * that is not of CALL_NAME, or that another function holds.
     */
    register(name: string, fn: (args: unknown) => void): Unsubscribe;
    /**
     * @returns the URL of a module's own request: the url, when it is http(s) of the page's origin, with the fields and
     *          what the server finds the page by; null for any other
     */
    resourceUrl(url: string, fields?: Fields): string | null;
    /** The token the server checks on a module's own requests; null when it checks none. */
    token(): string | null;
    /** The headers a module's own request carries for the server to check it; a module sends them to the page's origin only. */
    headers(): Readonly<Record<string, string>>;
}
/** A page without a server to talk to. */
export declare const noServer: Adapter;
/**
 * @returns the fields as a request carries them, in their order
 */
export declare function fieldsOf(fields?: Fields): Field[];
/**
 * @returns the element, or the closest one around it, whose attribute prefix + event routes the event; null for none
 *          or for an event name that is not lowercase letters, digits and dashes
 */
export declare function routeOf(element: Element, prefix: string, event: string): Element | null;
/** Throws for the name of a function an answer calls that is not of CALL_NAME. */
export declare function checkCallName(name: string): void;
/**
 * @returns the URL, when it is http or https and of the page's origin; else null
 */
export declare function sameOrigin(url: string | null, document: Document): string | null;
/**
 * @returns the URL with the fields added to its query, before its fragment; the URL as it is without fields
 */
export declare function withQuery(url: string, fields?: Fields): string;
/**
 * @returns the fields a server's client keeps for a call, a list of {name, value} or an object of them, by their names:
 *          a list for a name sent more than once; a value that is no text, number or boolean, as a file, is left out
 */
export declare function fieldsFrom(sent: unknown): Fields;
/**
 * @param kept the object a server's client keeps of a call, and gives at each of its moments
 * @param read makes the call of it; null when it has no element or no event
 * @returns the call of the object, the same each time; null for none
 */
export declare function callOf(kept: unknown, read: (kept: Record<string, unknown>) => Call | null): Call | null;
