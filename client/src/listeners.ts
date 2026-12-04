/*
 * The listeners of one kind of news, such as the elements an update added.
 */

/** Stops a listener. */
export type Unsubscribe = () => void;

/** The listeners of one kind of news. */
export class Listeners<T> {
	#listeners: Array<(value: T) => void> = [];
	readonly #what: string;

	/** @param what the news, for the log when a listener fails */
	constructor(what: string) {
		this.#what = what;
	}

	/** Adds a listener; the function returned removes it. */
	add(listener: (value: T) => void): Unsubscribe {
		if (typeof listener !== 'function') {
			throw new TypeError(`Bails: a listener of ${this.#what} is a function`);
		}
		const own = (value: T): void => listener(value);
		this.#listeners.push(own);
		return () => {
			this.#listeners = this.#listeners.filter((other) => other !== own);
		};
	}

	/** Tells every listener; one that fails is logged and does not stop the others. */
	notify(value: T): void {
		for (const listener of this.#listeners.slice()) {
			try {
				listener(value);
			} catch (error) {
				console.error(`Bails: a listener of ${this.#what} failed`, error);
			}
		}
	}
}
