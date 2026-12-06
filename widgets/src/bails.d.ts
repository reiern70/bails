/*
 * What the widgets' own modules use of Bails' JavaScript client, window.Bails (docs/ajax-protocol.md, "The client"):
 * the types alone, for the type check; the client is loaded before the modules, which find it at run time.
 */

/** A function that stops listening. */
type Unsubscribe = () => void;

/** The part of window.Bails the widgets' modules use. */
interface BailsClient {
	/** The function an answer's `calls`, or the page's, name `name`; it gets the call's `args`. */
	register(name: string, fn: (...args: never[]) => unknown): void;

	/** `listener(element)` is called once an update has put `element` into the page. */
	onNodeAdded(listener: (element: Element) => void): Unsubscribe;

	/** `listener(element)` is called before an update takes `element` out of the page. */
	onNodeRemoving(listener: (element: Element) => void): Unsubscribe;
}

interface Window {
	Bails?: BailsClient;
}
