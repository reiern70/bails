/*
 * What the widgets' own modules use of Bails' JavaScript client, window.Bails (docs/ajax-protocol.md, "The client"):
 * the types alone, for the type check; the client is loaded before the modules, which find it at run time.
 */

/** A function that stops listening. */
type Unsubscribe = () => void;

/** The part of window.Bails the widgets' modules use. */
interface BailsClient {
	/** The function an answer's `append`, or the page's, name `name`; it gets the call's `args`. */
	register(name: string, fn: (...args: never[]) => unknown): void;

	/** `listener(element)` is called once an update has put `element` into the page. */
	onNodeAdded(listener: (element: Element) => void): Unsubscribe;

	/** `listener(element)` is called before an update takes `element` out of the page. */
	onNodeRemoving(listener: (element: Element) => void): Unsubscribe;

	/**
	 * Sends `event` to the URL of `element`'s attribute `data-bails-on-<event>`, or of the closest element around it with
	 * one, with `fields`, veiling `veil` if given: whether the client took it.
	 */
	fire(element: Element, event: string, fields?: Record<string, unknown>, veil?: Element): boolean;

	/** Sends `event` as `fire`, as the page is left: at once, in a request that outlives the page, whose answer nothing hears. */
	leave(element: Element, event: string, fields?: Record<string, unknown>): boolean;

	/** The nonce of the page's Content Security Policy, for a style sheet of the application's own code. */
	readonly nonce?: string;

	/** The topics the client publishes. */
	Event: BailsEvents;
}

/** The part of window.Bails.Event the widgets' modules use. */
interface BailsEvents {
	/** The names of the client's topics. */
	Topic: Readonly<Record<string, string>>;

	/** `subscriber(event, ...args)` is called when `topic` is published, with its arguments. */
	subscribe(topic: string, subscriber: (event: { type: string }, ...args: never[]) => unknown): Unsubscribe;

	/** Publishes `topic` with `args` to its subscribers. */
	publish(topic: string, ...args: unknown[]): void;
}

interface Window {
	Bails?: BailsClient;
}
