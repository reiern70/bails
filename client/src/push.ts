/*
 * The page's connection for what the server pushes (#13): server-sent events, opened with the tokens of the page's
 * subscriptions and its mark, so the server sends first what was pushed to it while it loaded (#139), opened again after
 * a while that grows with each failure, from the last push the page got. Or a WebSocket (#14), when the application
 * takes them, over which the page sends its events too; when the socket does not open, server-sent events.
 */

import {
	LAST_PARAM,
	MARK_PARAM,
	MAX_PUSH_TOKENS,
	PROTOCOL_VERSION,
	PUSH_PATH,
	TOKEN_PARAM,
	type Push
} from './protocol.ts';
import { Topic } from './topics.ts';

/** Opens a connection to the URL, as `new EventSource(url)` does; the tests give their own. */
export type OpenEvents = (url: string) => EventSource;

/** Opens a WebSocket to the URL, as `new WebSocket(url)` does; the tests give their own. */
export type OpenSocket = (url: string) => WebSocket;

/** Told the URL of a connection of server-sent events that failed before it opened, which the server may have refused. */
export type Failed = (url: string) => void;

/** Told the topics of the connection (#152): it opened, closed or failed. */
export type Tell = (topic: string) => void;

/** The wait before the first try again, in milliseconds; it doubles with each failure. */
export const FIRST_WAIT = 1_000;

/** The longest wait before trying again, in milliseconds. */
export const LONGEST_WAIT = 30_000;

/**
 * What the socket answers to an event the page sent over it: the Ajax answer, or the status of the error the request
 * would have had and its text; and the cookies the answer set, sealed, for the page to set before it applies it.
 */
export interface Reply {
	answer?: unknown;
	error?: number;
	text?: string;
	cookie?: string;
	/** The URL of the error's page (#1138). */
	page?: string;
}

/** The event on its way over the socket. */
interface Pending {
	re: number;
	resolve(reply: Reply): void;
	reject(error: unknown): void;
}

/**
 * The page's connection. It is opened by {@link update} with the page's tokens, opened again with the id of the last
 * push when it breaks, and ended by a push that says so, until the tokens change.
 */
export class PushConnection {
	readonly #open: OpenEvents;
	readonly #openSocket: OpenSocket | null;
	readonly #receive: (push: Push, socket: boolean) => void;
	readonly #failed: Failed | null;
	readonly #tell: Tell;
	#source: EventSource | null = null;
	#socket: WebSocket | null = null;
	/** Whether the socket sent its first frame: it is open, and of this version of the protocol. */
	#greeted = false;
	/** Whether the connection of server-sent events opened. */
	#opened = false;
	/** Whether the page's events go over the socket. */
	#events = false;
	/** The URL of the page's socket, without its query; empty for server-sent events. */
	#socketUrl = '';
	/** Whether a socket did not open: the page keeps to server-sent events. */
	#refused = false;
	/** The event on its way over the socket. */
	#pending: Pending | null = null;
	/** The number of the last event sent over the socket. */
	#sent = 0;
	/** The tokens the connection is for. */
	#tokens: string[] = [];
	/** The page's push mark (#139). */
	#mark = '';
	/** The application's base path (#199), which `PUSH_PATH` is below; empty for none. */
	#base = '';
	/** The id of the last push. */
	#last = '';
	/** The failures since the connection was last open. */
	#failures = 0;
	#timer: ReturnType<typeof setTimeout> | undefined = undefined;
	/** Whether the server asked, on the last connection, to be told when the page is left (#1881). */
	#leave = false;
	/** Whether the server ended the connection: it is not opened again until the tokens change. */
	#ended = false;

	/**
	 * @param open opens the connection of server-sent events
	 * @param receive gets each push, in order, and whether it came over the socket
	 * @param openSocket opens a WebSocket; without it, the page keeps to server-sent events
	 * @param failed told when a connection of server-sent events fails before it opens, the first time since the last
	 * one was open
	 * @param tell told the topics of the connection: it opened, closed or failed
	 */
	constructor(
		open: OpenEvents,
		receive: (push: Push, socket: boolean) => void,
		openSocket?: OpenSocket,
		failed?: Failed,
		tell?: Tell
	) {
		this.#open = open;
		this.#receive = receive;
		this.#openSocket = openSocket ?? null;
		this.#failed = failed ?? null;
		this.#tell = tell ?? (() => undefined);
	}

	/**
	 * Opens the connection for `tokens`, the tokens of the page's subscriptions, unless it is open for them, or waits to
	 * be, or was ended for them; with none, closes it. With `socket`, the URL of the page's WebSocket, it opens a socket,
	 * unless one did not open before. `mark`, the page's push mark, goes with every connection (#139). The connection of
	 * server-sent events is below `base`, the application's base path (#199), empty for none.
	 */
	update(tokens: string[], socket = '', mark = '', base = ''): void {
		const same = tokens.length === this.#tokens.length && tokens.every((token, i) => token === this.#tokens[i]);
		if (same && (this.#source !== null || this.#socket !== null || this.#timer !== undefined || this.#ended)) {
			return;
		}
		this.close();
		this.#tokens = tokens;
		this.#mark = mark;
		this.#base = base;
		this.#socketUrl = this.#openSocket && !this.#refused ? socket : '';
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
	 * opens it again. An event on its way over the socket fails. A connection that had opened tells it closed.
	 */
	close(): void {
		const source = this.#source;
		const opened = source !== null && this.#opened;
		this.#source = null;
		this.#opened = false;
		source?.close();
		const socket = this.#socket;
		const greeted = socket !== null && this.#greeted;
		this.#socket = null;
		this.#greeted = false;
		this.#events = false;
		socket?.close();
		this.#fail(new Error('the socket closed'));
		clearTimeout(this.#timer);
		this.#timer = undefined;
		if (opened) {
			this.#tell(Topic.PUSH_CLOSED);
		}
		if (greeted) {
			this.#tell(Topic.WEBSOCKET_CLOSED);
		}
	}

	/**
	 * The URL to send a `POST` to as the browser leaves the page (#1881), which tells the server that it is gone and did
	 * not lose its connection; `null` when the server did not ask for it, or was told already.
	 */
	left(): string | null {
		if (!this.#leave || this.#ended || this.#tokens.length === 0) {
			return null;
		}
		this.#leave = false;
		return `${this.#base}${PUSH_PATH}?${new URLSearchParams([[TOKEN_PARAM, this.#tokens[0]]])}`;
	}

	/** Opens again, after the longest wait, a connection the server refused with a push that ended it (#1882). */
	again(): void {
		if (this.#ended && this.#timer === undefined) {
			this.#ended = false;
			this.#failures = Math.ceil(Math.log2(LONGEST_WAIT / FIRST_WAIT));
			this.#retry(false);
		}
	}

	/** Whether the page's socket is open, whether or not it takes the page's events (#1118). */
	get socketOpen(): boolean {
		return this.#socket !== null && this.#greeted;
	}

	/** Whether the page's events go over the socket now: it is open, takes them, and no event is on its way. */
	get events(): boolean {
		return this.#socket !== null && this.#greeted && this.#events && this.#pending === null;
	}

	/**
	 * Sends an event over the socket, `url` and `body` as the Ajax request would post them (#14). It settles with the
	 * socket's reply; it fails when the socket closes first, or `signal` aborts.
	 */
	send(url: string, body: string, signal: AbortSignal): Promise<Reply> {
		const socket = this.#socket;
		if (!socket || !this.events) {
			return Promise.reject(new Error('the socket takes no events'));
		}
		const re = ++this.#sent;
		return new Promise<Reply>((resolve, reject) => {
			const pending: Pending = { re, resolve, reject };
			this.#pending = pending;
			signal.addEventListener(
				'abort',
				() => {
					if (this.#pending === pending) {
						this.#pending = null;
						reject(new DOMException('aborted', 'AbortError'));
					}
				},
				{ once: true }
			);
			try {
				socket.send(JSON.stringify({ event: re, url, body }));
			} catch (error) {
				this.#pending = null;
				reject(error);
			}
		});
	}

	#connect(): void {
		const query = new URLSearchParams();
		for (const token of cutTokens(this.#tokens)) {
			query.append(TOKEN_PARAM, token);
		}
		if (this.#mark !== '') {
			query.append(MARK_PARAM, this.#mark);
		}
		if (this.#last !== '') {
			query.append(LAST_PARAM, this.#last);
		}
		if (this.#socketUrl !== '') {
			this.#connectSocket(`${this.#socketUrl}?${query}`);
			return;
		}
		const url = `${this.#base}${PUSH_PATH}?${query}`;
		let source: EventSource;
		try {
			source = this.#open(url);
		} catch (error) {
			console.error('Bails: the connection for pushes could not be opened', error);
			this.#retry();
			return;
		}
		this.#source = source;
		let opened = false;
		source.addEventListener('open', () => {
			if (this.#source === source) {
				opened = true;
				this.#opened = true;
				this.#failures = 0;
				this.#tell(Topic.PUSH_OPEN);
			}
		});
		source.addEventListener('leave', () => {
			if (this.#source === source) {
				this.#leave = true;
			}
		});
		source.addEventListener('message', (event: MessageEvent) => {
			if (this.#source === source) {
				if (typeof event.lastEventId === 'string' && event.lastEventId !== '') {
					this.#last = event.lastEventId;
				}
				this.#message(event.data);
			}
		});
		source.addEventListener('error', () => {
			// The browser would open it again by itself, but not after a refusal, and without waiting longer each time.
			if (this.#source === source) {
				const first = !opened && this.#failures === 0;
				this.close();
				// One that opened did not fail: the server may have closed it for the access rule to be asked anew (#297),
				// so its next failure to open is asked about, as a page's first.
				this.#retry(!opened);
				if (first) {
					// Refused, perhaps, as a page shown again from the browser's cache after a logout: an event cannot say.
					this.#failed?.(url);
				}
			}
		});
	}

	#connectSocket(url: string): void {
		let socket: WebSocket;
		try {
			socket = this.#openSocket!(url);
		} catch (error) {
			console.error('Bails: the socket could not be opened', error);
			this.#fallBack();
			return;
		}
		this.#socket = socket;
		socket.addEventListener('message', (event: MessageEvent) => {
			if (this.#socket === socket) {
				this.#frame(event.data);
			}
		});
		// An error is followed by the close.
		socket.addEventListener('error', () => {
			if (this.#socket === socket) {
				this.#tell(Topic.WEBSOCKET_ERROR);
			}
		});
		socket.addEventListener('close', () => {
			if (this.#socket === socket) {
				this.#lost();
			}
		});
	}

	/** A frame of the socket: its first, then pushes, replies to the page's events, or the end of its events. */
	#frame(data: unknown): void {
		let frame: Record<string, unknown>;
		try {
			frame = JSON.parse(String(data));
		} catch (error) {
			console.error('Bails: the socket sent what is not JSON', error);
			return;
		}
		if (typeof frame !== 'object' || frame === null) {
			return;
		}
		if (!this.#greeted) {
			if (frame.v !== PROTOCOL_VERSION) {
				console.error('Bails: the socket is not of this version of the protocol, so the page keeps to server-sent events');
				this.#fallBack();
				return;
			}
			this.#greeted = true;
			this.#failures = 0;
			this.#events = frame.events === true;
			this.#leave = frame.leave === true;
			this.#tell(Topic.WEBSOCKET_OPEN);
		} else if ('push' in frame) {
			if (typeof frame.id === 'string' && frame.id !== '') {
				this.#last = frame.id;
			}
			this.#pushed(frame.push, true);
		} else if (typeof frame.re === 'number') {
			const pending = this.#pending;
			if (pending?.re === frame.re) {
				this.#pending = null;
				pending.resolve(frame as Reply);
			}
		} else if (frame.events === false) {
			this.#events = false;
		}
	}

	/** The socket closed by itself: it opens again, unless it never opened, when the page keeps to server-sent events. */
	#lost(): void {
		const greeted = this.#greeted;
		this.close();
		if (greeted) {
			this.#retry(false);
		} else {
			this.#fallBack();
		}
	}

	/** The socket did not open: server-sent events, at once, until the page is loaded again. */
	#fallBack(): void {
		this.close();
		this.#refused = true;
		this.#socketUrl = '';
		this.#connect();
	}

	/** Fails the event on its way over the socket. */
	#fail(error: unknown): void {
		const pending = this.#pending;
		this.#pending = null;
		pending?.reject(error);
	}

	#message(data: unknown): void {
		let push: unknown;
		try {
			push = JSON.parse(String(data));
		} catch (error) {
			console.error('Bails: the server pushed what is not JSON', error);
			return;
		}
		this.#pushed(push, false);
	}

	/** A push that came, over the socket or by server-sent events. */
	#pushed(push: unknown, socket: boolean): void {
		if (typeof push !== 'object' || push === null || (push as Push).v !== PROTOCOL_VERSION) {
			console.error('Bails: the server pushed what is not of this version of the protocol, so the page gets no more');
			this.#end();
			return;
		}
		if ((push as Push).end === true) {
			this.#end();
		}
		this.#receive(push as Push, socket);
	}

	#end(): void {
		this.close();
		this.#ended = true;
	}

	/** Opens the connection again after a wait, which grows with each time it `failed` to open. */
	#retry(failed = true): void {
		const wait = Math.min(LONGEST_WAIT, FIRST_WAIT * 2 ** this.#failures);
		if (failed) {
			this.#failures++;
		}
		// Between half the wait and all of it, so that pages that lost their server together come back apart.
		const delay = wait / 2 + Math.random() * (wait / 2);
		this.#timer = setTimeout(() => {
			this.#timer = undefined;
			this.#connect();
		}, delay);
	}
}

/**
 * The tokens as the connection's URL holds them (#1013): those of the same page, mount and parameters together, the first
 * whole and the others cut to `<topic>~<signature>`, so the URL holds the page's parameters once.
 */
function cutTokens(tokens: string[]): string[] {
	const pages = new Map<string, string[]>();
	for (const token of tokens) {
		const [start, end] = [token.indexOf('~'), token.lastIndexOf('~')];
		const page = token.slice(start, end);
		const same = pages.get(page);
		if (same) {
			same.push(token.slice(0, start) + token.slice(end));
		} else {
			pages.set(page, [token]);
		}
	}
	return [...pages.values()].flat();
}
