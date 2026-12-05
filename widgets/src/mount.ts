/*
 * The mounter: it starts each widget on the elements that name it, data-antilia="<name>", with the options of their
 * data-antilia-options (JSON), when the page loads and when an update of the Bails client adds them, and destroys it
 * when an update takes them out. Each widget's module defines its widget (define) and registers the functions an Ajax
 * answer's calls may name (register, registerFor), as antilia.<widget>.<what>.
 *
 * The modules of the widgets share this one, a chunk of the build, so a page has one mounter whatever widgets it
 * loads, and one host of @antilia/core, set the first time a widget is defined.
 */

import { getHost, setHost } from '@antilia/core/host';

import { bailsHost, type BailsApi } from './host.ts';

/** The attribute that names the widget of an element. */
export const NAME_ATTRIBUTE = 'data-antilia';

/** The attribute that holds a widget's options, as JSON. */
export const OPTIONS_ATTRIBUTE = 'data-antilia-options';

/** A widget started on an element. */
export interface Started {
	/** Stops the widget: its listeners, timers and what it added outside its element. */
	destroy(): void;
}

/**
 * Starts a widget on an element with its options: gives what destroys it, a Started or a function, or nothing when
 * there is nothing to destroy.
 */
export type Start<O = never> = (element: HTMLElement, options: O) => Started | (() => void) | void;

/** A function of a widget, about the widget started on the element with the id the call gives first. */
export type WidgetFunction<I> = (instance: I, element: HTMLElement, ...args: never[]) => unknown;

declare global {
	interface Window {
		Bails?: BailsApi;
	}
}

/** A widget started on an element, and what it gave. */
interface Instance {
	name: string;
	given: unknown;
	stop: () => void;
}

export class Mounter {
	private readonly window: Window;
	private readonly starts = new Map<string, Start<unknown>>();
	private readonly instances = new WeakMap<Element, Instance>();
	private installed = false;

	/**
	 * @param window the page's window, whose Bails is the client
	 */
	constructor(window: Window) {
		this.window = window;
	}

	/**
	 * Defines a widget: starts it on the elements of the page that name it, now or once the page is parsed, and on
	 * those the client's updates add from now on.
	 *
	 * @param name the widget's name, as data-antilia gives it
	 * @param start starts it on an element
	 */
	define<O>(name: string, start: Start<O>): void {
		if (this.starts.has(name)) {
			return;
		}
		this.starts.set(name, start as Start<unknown>);
		this.install();
		const document = this.window.document;
		if (document.readyState === 'loading') {
			document.addEventListener('DOMContentLoaded', () => this.start(document.documentElement), { once: true });
		} else {
			this.start(document.documentElement);
		}
	}

	/**
	 * Registers a widget's function with the client, as antilia.<widget>.<what>, for an Ajax answer's calls.
	 *
	 * @param name the widget's name
	 * @param what the function's
	 * @param fn the function, which gets the call's arguments
	 */
	register(name: string, what: string, fn: (...args: never[]) => unknown): void {
		const bails = this.window.Bails;
		if (!bails) {
			getHost().log.error(`antilia.${name}.${what}: the page has no Bails client to register it with`);
			return;
		}
		bails.register(`antilia.${name}.${what}`, fn);
	}

	/**
	 * Registers a function about one widget: the call gives the id of the widget's element first, and fn gets what
	 * the widget's start gave, the element, and the call's other arguments. A call for an element without the widget
	 * started on it does nothing but log an error.
	 *
	 * @param name the widget's name
	 * @param what the function's
	 * @param fn the function
	 */
	registerFor<I>(name: string, what: string, fn: WidgetFunction<I>): void {
		this.register(name, what, ((id: string, ...args: never[]) => {
			const element = this.window.document.getElementById(id);
			const instance = element && this.instances.get(element);
			if (!element || !instance || instance.name !== name) {
				getHost().log.error(`antilia.${name}.${what}: no ${name} is started on the element with id ${id}`);
				return undefined;
			}
			return fn(instance.given as I, element as HTMLElement, ...args);
		}) as (...args: never[]) => unknown);
	}

	/**
	 * @param element an element
	 * @returns what the start of the widget started on the element gave, if one is
	 */
	instance(element: Element): unknown {
		return this.instances.get(element)?.given;
	}

	/**
	 * Starts the widgets defined on the element and inside it that are not started yet.
	 *
	 * @param root the element
	 */
	start(root: Element): void {
		for (const element of within(root)) {
			const name = element.getAttribute(NAME_ATTRIBUTE)!;
			const start = this.starts.get(name);
			if (!start || this.instances.has(element)) {
				continue;
			}
			let options: unknown;
			try {
				options = JSON.parse(element.getAttribute(OPTIONS_ATTRIBUTE) ?? 'null');
			} catch (error) {
				getHost().log.error(`antilia: the options of a ${name} are not JSON`, error);
				continue;
			}
			try {
				const given = start(element as HTMLElement, options);
				this.instances.set(element, { name, given, stop: stopper(given) });
			} catch (error) {
				getHost().log.error(`antilia: a ${name} did not start`, error);
			}
		}
	}

	/**
	 * Destroys the widgets started on the element and inside it.
	 *
	 * @param root the element
	 */
	stop(root: Element): void {
		for (const element of within(root)) {
			const instance = this.instances.get(element);
			if (!instance) {
				continue;
			}
			this.instances.delete(element);
			try {
				instance.stop();
			} catch (error) {
				getHost().log.error(`antilia: a ${instance.name} did not stop`, error);
			}
		}
	}

	/** Sets the host of @antilia/core and listens to the client's updates, once. */
	private install(): void {
		if (this.installed) {
			return;
		}
		this.installed = true;
		const bails = this.window.Bails;
		if (!bails) {
			getHost().log.error('antilia: the page has no Bails client; its widgets start only when it loads');
			return;
		}
		setHost(bailsHost(bails));
		bails.onNodeAdded((element) => this.start(element));
		bails.onNodeRemoving((element) => this.stop(element));
	}
}

/** The element and those inside it that name a widget, in the order of the document. */
function within(root: Element): Element[] {
	const found = Array.from(root.querySelectorAll(`[${NAME_ATTRIBUTE}]`));
	return root.hasAttribute(NAME_ATTRIBUTE) ? [root, ...found] : found;
}

/** What destroys a widget, from what its start gave. */
function stopper(given: unknown): () => void {
	if (typeof given === 'function') {
		return given as () => void;
	}
	if (given && typeof (given as Started).destroy === 'function') {
		return () => (given as Started).destroy();
	}
	return () => undefined;
}

/** The page's mounter. */
export const mounter = new Mounter(window);

/** Defines a widget on the page's mounter; see Mounter.define. */
export function define<O>(name: string, start: Start<O>): void {
	mounter.define(name, start);
}

/** Registers a widget's function with the page's client; see Mounter.register. */
export function register(name: string, what: string, fn: (...args: never[]) => unknown): void {
	mounter.register(name, what, fn);
}

/** Registers a function about one widget with the page's client; see Mounter.registerFor. */
export function registerFor<I>(name: string, what: string, fn: WidgetFunction<I>): void {
	mounter.registerFor(name, what, fn);
}
