/*
 * The host of Advanced Widgets' @antilia/core in a Bails page: what its components need of the page they run in, from
 * the Bails client, window.Bails (docs/ajax-protocol.md). They start and stop with their elements as the client's
 * updates add and take them out, and get the messages the server pushes; their errors go to the console.
 */

import type { Host } from '@antilia/core/host';

/**
 * The fields a widget sends with an event it fires: a value of text, a number or a boolean, or a list of them under
 * the same name; null and undefined send nothing.
 */
export type Fields = Record<string, unknown>;

/** What the widgets use of the Bails client, window.Bails. */
export interface BailsApi {
	/**
	 * Sends an event the browser does not have, such as a dialog closed with Escape or a table's row action, to the
	 * handler of the element's component, or of the nearest one around it with a handler of the event, as the client
	 * sends the events of the elements (docs/ajax-protocol.md).
	 *
	 * @returns whether the event is sent: not when no component there has a handler of it, or the page is going away
	 */
	fire(element: Element, event: string, fields?: Fields): boolean;
	register(name: string, fn: (...args: never[]) => unknown): void;
	onNodeAdded(listener: (element: Element) => void): () => void;
	onNodeRemoving(listener: (element: Element) => void): () => void;
	onMessage(listener: (message: unknown) => void): () => void;
}

/** Where the host writes errors. */
export interface ErrorLog {
	error(message: string, error?: unknown): void;
}

/**
 * @param bails the page's client
 * @param log where errors go, the console by default
 * @returns the host of @antilia/core backed by the client
 */
export function bailsHost(bails: BailsApi, log: ErrorLog = console): Host {
	return {
		onNodeAdded: (listener) => bails.onNodeAdded(listener),
		onNodeRemoving: (listener) => bails.onNodeRemoving(listener),
		onMessage: (listener) => bails.onMessage(listener),
		log: {
			error(message, error) {
				log.error(message, error);
			}
		}
	};
}
