/*
 * The host of Advanced Widgets' @antilia/core in a Bails page: what its components need of the page they run in, from
 * the Bails client, window.Bails (docs/ajax-protocol.md). They start and stop with their elements as the client's
 * updates add and take them out, and get the messages the server pushes; their errors go to the console.
 */

import type { Host } from '@antilia/core/host';

/** What the widgets use of the Bails client, window.Bails. */
export interface BailsApi {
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
