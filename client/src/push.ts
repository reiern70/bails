/*
 * The page's connection for what the server pushes (#13): server-sent events, opened with the tokens of the page's
 * subscriptions, opened again after a while that grows with each failure, from the last push the page got.
 */

import { LAST_PARAM, MAX_PUSH_TOKENS, PROTOCOL_VERSION, PUSH_PATH, TOKEN_PARAM, type Push } from './protocol.ts';

/** Opens a connection to the URL, as `new EventSource(url)` does; the tests give their own. */
export type OpenEvents = (url: string) => EventSource;

/** The wait before the first try again, in milliseconds; it doubles with each failure. */
export const FIRST_WAIT = 1_000;

/** The longest wait before trying again, in milliseconds. */
export const LONGEST_WAIT = 30_000;

/**
 * The page's connection. It is opened by {@link update} with the page's tokens, opened again with the id of the last
 * push when it breaks, and ended by a push that says so, until the tokens change.
 */
export class PushConnection {
	readonly #open: OpenEvents;
	readonly #receive: (push: Push) => void;
	#source: EventSource | null = null;
	/** The tokens the connection is for. */
	#tokens: string[] = [];
	/** The id of the last push. */
	#last = '';
	/** The failures since the connection was last open. */
	#failures = 0;
	#timer: ReturnType<typeof setTimeout> | undefined = undefined;
	/** Whether the server ended the connection: it is not opened again until the tokens change. */
	#ended = false;

	/**
	 * @param open opens the connection
	 * @param receive gets each push, in order
	 */
	constructor(open: OpenEvents, receive: (push: Push) => void) {
		this.#open = open;
		this.#receive = receive;
	}

	/**
	 * Opens the connection for `tokens`, the tokens of the page's subscriptions, unless it is open for them, or waits to
	 * be, or was ended for them; with none, closes it.
	 */
	update(tokens: string[]): void {
		const same = tokens.length === this.#tokens.length && tokens.every((token, i) => token === this.#tokens[i]);
		if (same && (this.#source !== null || this.#timer !== undefined || this.#ended)) {
			return;
		}
		this.close();
		this.#tokens = tokens;
		this.#ended = false;
		this.#failures = 0;
		if (tokens.length > MAX_PUSH_TOKENS) {
			console.error(`Bails: the page subscribes to more than ${MAX_PUSH_TOKENS} topics, so it gets no pushes`);
			this.#ended = true;
		} else if (tokens.length > 0) {
			this.#connect();
		}
	}

	/**
	 * Closes the connection, and leaves no timer behind: when the page goes, or the client stops (#72). {@link update}
	 * opens it again.
	 */
	close(): void {
		const source = this.#source;
		this.#source = null;
		source?.close();
		clearTimeout(this.#timer);
		this.#timer = undefined;
	}

	#connect(): void {
		const query = new URLSearchParams();
		for (const token of this.#tokens) {
			query.append(TOKEN_PARAM, token);
		}
		if (this.#last !== '') {
			query.append(LAST_PARAM, this.#last);
		}
		let source: EventSource;
		try {
			source = this.#open(`${PUSH_PATH}?${query}`);
		} catch (error) {
			console.error('Bails: the connection for pushes could not be opened', error);
			this.#retry();
			return;
		}
		this.#source = source;
		source.addEventListener('open', () => {
			if (this.#source === source) {
				this.#failures = 0;
			}
		});
		source.addEventListener('message', (event: MessageEvent) => {
			if (this.#source === source) {
				this.#message(event);
			}
		});
		source.addEventListener('error', () => {
			// The browser would open it again by itself, but not after a refusal, and without waiting longer each time.
			if (this.#source === source) {
				this.close();
				this.#retry();
			}
		});
	}

	#message(event: MessageEvent): void {
		if (typeof event.lastEventId === 'string' && event.lastEventId !== '') {
			this.#last = event.lastEventId;
		}
		let push: unknown;
		try {
			push = JSON.parse(String(event.data));
		} catch (error) {
			console.error('Bails: the server pushed what is not JSON', error);
			return;
		}
		if (typeof push !== 'object' || push === null || (push as Push).v !== PROTOCOL_VERSION) {
			console.error('Bails: the server pushed what is not of this version of the protocol, so the page gets no more');
			this.#end();
			return;
		}
		if ((push as Push).end === true) {
			this.#end();
		}
		this.#receive(push as Push);
	}

	#end(): void {
		this.close();
		this.#ended = true;
	}

	#retry(): void {
		const wait = Math.min(LONGEST_WAIT, FIRST_WAIT * 2 ** this.#failures);
		this.#failures++;
		// Between half the wait and all of it, so that pages that lost their server together come back apart.
		const delay = wait / 2 + Math.random() * (wait / 2);
		this.#timer = setTimeout(() => {
			this.#timer = undefined;
			this.#connect();
		}, delay);
	}
}
