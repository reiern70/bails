/*
 * The topics the client publishes (#152), which the page's scripts subscribe to with Bails.Event.subscribe: the
 * moments of an Ajax call, the elements an update adds and takes out, and the page's connections for its pushes. Their
 * names and strings are those Apache Wicket's client gives its own, so that a Wicket developer knows them, but for the
 * progress of a call's files (#177), the downloads (#179) and a page a second tab shows (#180), which are Bails' own.
 */

/** Stops a subscription. */
export type Unsubscribe = () => void;

/** The first argument every subscriber gets: the topic published. */
export interface TopicEvent {
	readonly type: string;
}

/** A subscriber of a topic: it gets the topic's event, then what the topic publishes. */
export type Subscriber = (event: TopicEvent, ...args: never[]) => unknown;

/** The topics the client publishes. */
export const Topic = Object.freeze({
	/** An Ajax call is made, when its event happens: `(event, attrs)`. */
	AJAX_CALL_INIT: '/ajax/call/init',
	/**
	 * The call waits its turn, as another one is before it: `(event, attrs, channel)`, the name of its channel, empty for
	 * the page's queue (#1608).
	 */
	AJAX_CALL_QUEUED: '/ajax/call/queued',
	/**
	 * The call will never go: `(event, attrs, reason)`, a {@link DropReason} (#1608). Its `done` comes right after, but
	 * for a call its throttle held, which had no `init` and has no `done`. One that a precondition cancels is not dropped.
	 */
	AJAX_CALL_DROPPED: '/ajax/call/dropped',
	/** The call is about to be sent, when its turn comes: `(event, attrs)`. */
	AJAX_CALL_BEFORE: '/ajax/call/before',
	/** The call's preconditions passed: `(event, attrs)`; a subscriber that returns `false` cancels it. */
	AJAX_CALL_PRECONDITION: '/ajax/call/precondition',
	/** The call is being sent: `(event, attrs)`. */
	AJAX_CALL_BEFORE_SEND: '/ajax/call/beforeSend',
	/** The call was sent, and its answer did not come yet: `(event, attrs)`. */
	AJAX_CALL_AFTER: '/ajax/call/after',
	/**
	 * A call that sends files sent more of their bytes (#177): `(event, attrs, loaded, total)`, the bytes of its body sent
	 * so far and all of them, or 0 while the browser does not know. Bails' own: Wicket's client has no such topic.
	 */
	AJAX_CALL_PROGRESS: '/ajax/call/progress',
	/** The call's answer was applied: `(event, attrs, answer, status)`. */
	AJAX_CALL_SUCCESS: '/ajax/call/success',
	/** The call failed: `(event, attrs, error, status)`. */
	AJAX_CALL_FAILURE: '/ajax/call/failure',
	/** The call succeeded or failed: `(event, attrs, status)`. */
	AJAX_CALL_COMPLETE: '/ajax/call/complete',
	/** The call is over, whatever happened to it: `(event, attrs)`. */
	AJAX_CALL_DONE: '/ajax/call/done',
	/** The content of a lazy panel was put into the page (#1394): `(event, answer)`. Bails' own. */
	LAZY_SUCCESS: '/lazy/success',
	/** An update put an element into the page: `(event, element)`. */
	DOM_NODE_ADDED: '/dom/node/added',
	/** An update is about to take an element out of the page: `(event, element)`. */
	DOM_NODE_REMOVING: '/dom/node/removing',
	/** The page's WebSocket opened (#14): `(event)`. */
	WEBSOCKET_OPEN: '/websocket/open',
	/** A push that came over the socket brought a message: `(event, message)`. */
	WEBSOCKET_MESSAGE: '/websocket/message',
	/** The page's socket, which had opened, closed: `(event)`. */
	WEBSOCKET_CLOSED: '/websocket/closed',
	/** The page's socket failed: `(event)`. */
	WEBSOCKET_ERROR: '/websocket/error',
	/** The page's connection of server-sent events opened (#13): `(event)`. */
	PUSH_OPEN: '/push/open',
	/** A push that came by server-sent events brought a message: `(event, message)`. */
	PUSH_MESSAGE: '/push/message',
	/** The page's connection of server-sent events, which had opened, closed: `(event)`. */
	PUSH_CLOSED: '/push/closed',
	/** The answer of a call ordered a download, which the client is about to fetch (#179): `(event, attrs, download)`. */
	DOWNLOAD_BEFORE: '/download/before',
	/** The download came: saved, or taken by the browser (#179): `(event, attrs, download)`. */
	DOWNLOAD_SUCCESS: '/download/success',
	/** The download failed, and nothing was saved (#179): `(event, attrs, download, status, text)`. */
	DOWNLOAD_FAILURE: '/download/failure',
	/**
	 * A second browser tab shows the page (#180), which sent nothing and is about to go: `(event, url)`, where it goes, or
	 * `null` when the server named no URL of the page's origin. A subscriber that returns `false` keeps the page, which
	 * sends nothing more, so the page can show a message of its own in place of leaving. Bails' own.
	 */
	TAB_DUPLICATE: '/tab/duplicate'
});

/**
 * Why a call never goes (#1608). The first three are Wicket's, the others Bails' own:
 *
 * - `drop`: a newer call of its channel took its place.
 * - `active`: a call of its channel waited or was on its way.
 * - `throttle`: a newer event took its place while the throttle held it.
 * - `newer`: a newer `input` or `change` of the same control, or a newer push of the same topic, took its place.
 * - `failure`: the call before it failed.
 * - `gone`: while it waited, its timer stopped, its element or its form left the page, or its element stopped sending
 *   the event.
 * - `leave`: the page goes away.
 */
export type DropReason = 'drop' | 'active' | 'throttle' | 'newer' | 'failure' | 'gone' | 'leave';

/** The topic whose subscribers get every topic published. */
export const ALL_TOPICS = '*';

/** The subscribers of the topics. */
export class Topics {
	#subscribers = new Map<string, Array<Subscription>>();

	/** Adds `subscriber` to `topic`'s, or to every topic's with `*`; the function returned removes it. */
	subscribe(topic: string, subscriber: Subscriber): Unsubscribe {
		if (typeof topic !== 'string' || topic === '' || typeof subscriber !== 'function') {
			throw new TypeError('Bails: subscribe a function to a topic');
		}
		// A subscription of its own, so that the function returned removes it, and no other of the same function.
		const own: Subscription = { subscriber };
		this.#subscribers.set(topic, [...(this.#subscribers.get(topic) ?? []), own]);
		return () => this.#remove(topic, (other) => other === own);
	}

	/**
	 * Removes `subscriber` from `topic`'s subscribers; without `subscriber`, every subscriber of `topic`; without
	 * `topic`, every subscriber of every topic.
	 */
	unsubscribe(topic?: string, subscriber?: Subscriber): void {
		if (topic === undefined || topic === null) {
			this.#subscribers.clear();
		} else if (subscriber === undefined || subscriber === null) {
			this.#subscribers.delete(topic);
		} else {
			this.#remove(topic, (other) => other.subscriber === subscriber);
		}
	}

	/**
	 * Calls each subscriber of `topic`, then each of `*`, in the order they subscribed, with the topic's event and
	 * `args`. One that throws is logged and does not stop the others.
	 *
	 * @returns whether no subscriber returned `false`
	 */
	publish(topic: string, ...args: unknown[]): boolean {
		const event: TopicEvent = Object.freeze({ type: topic });
		let passed = true;
		const subscriptions = [...(this.#subscribers.get(topic) ?? []), ...(this.#subscribers.get(ALL_TOPICS) ?? [])];
		for (const { subscriber } of subscriptions) {
			try {
				if ((subscriber as (event: TopicEvent, ...args: unknown[]) => unknown)(event, ...args) === false) {
					passed = false;
				}
			} catch (error) {
				console.error(`Bails: a subscriber of ${topic} failed`, error);
			}
		}
		return passed;
	}

	#remove(topic: string, removed: (subscription: Subscription) => boolean): void {
		const kept = (this.#subscribers.get(topic) ?? []).filter((other) => !removed(other));
		if (kept.length > 0) {
			this.#subscribers.set(topic, kept);
		} else {
			this.#subscribers.delete(topic);
		}
	}
}

/** A subscriber, once for each time it subscribed. */
interface Subscription {
	subscriber: Subscriber;
}
