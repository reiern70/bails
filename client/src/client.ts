/*
 * The client: it listens on the document for the events the page's elements name, sends them to the server one at a
 * time, and applies the answers.
 */

import { CaughtClicks } from './caught.ts';
import { fetchDownload, type Outcome } from './download.ts';
import { SessionWatch } from './expiry.ts';
import { readWarning } from './warning.ts';
import { CONTENT_LOADED_EVENT, LazyPanels } from './lazy.ts';
import { LostScripts } from './lost.ts';
import { morph, parse, parsePage, remember, replaces } from './morph.ts';
import { isWebUrl, trustedData, trustedScriptUrl } from './trusted.ts';
import {
	AJAX_ATTRIBUTE,
	CANCEL_EVENT,
	EDITOR_ATTRIBUTE,
	PAGE_SUBMIT_ATTRIBUTE,
	POPUP_ATTRIBUTE,
	POPUP_CLOSE_ATTRIBUTE,
	POPUP_CLOSED_ATTRIBUTE,
	SAVE_EVENT,
	SENT_TWICE_ATTRIBUTE,
	SENT_TWICE_FIELD,
	AJAX_HEADER,
	AWAY_META,
	BASE_META,
	BESIDE_FIELD,
	CALL_LISTENERS_ATTRIBUTE,
	CHILD_FIELD,
	KEY_FIELD,
	MODIFIERS_FIELD,
	CALLS_META,
	CLIENT_INFO_EVENT,
	CLIENT_INFO_LANGUAGES,
	CONNECTED_ATTRIBUTE,
	ClientInfoField,
	COOKIE_FIELD,
	COOKIE_PATH,
	DATA_FIELD,
	DOWNLOAD_FAILED_EVENT,
	DOWNLOADED_EVENT,
	ERROR_PAGE_HEADER,
	ERROR_PATH,
	DYNAMIC_PARAMS_LIMIT,
	EVENT_ATTRIBUTE_PREFIX,
	EVENT_PARAM,
	EXPIRY_META,
	FORK_FIELD,
	FORK_META,
	WARNING_META,
	HEAD_ATTRIBUTE,
	LABEL_CLASSES,
	LEAVING_COOKIE,
	LEAVING_COOKIE_AGE,
	LEAVING_COOKIE_IDS,
	LEAVING_FIELD,
	LEAVING_ID_FIELD,
	LEAVING_LIMIT,
	LIMITS_PARAM,
	LINK_KEY_SEPARATOR,
	MARK_META,
	PAGE_META,
	PARAM_VALUE_LIMIT,
	PLACEHOLDER_ATTRIBUTE,
	PROTOCOL_VERSION,
	PUSH_ATTRIBUTE,
	PUSH_EVENT,
	LISTENS_ATTRIBUTE,
	SESSION_PATH,
	SOCKET_HEADER,
	SHORTEST_TIMER_INTERVAL,
	SOCKET_META,
	STATE_FIELD,
	RESOURCE_PARAM,
	STATE_PARAM,
	STATUS_FIELD,
	TAB_FIELD,
	FOCUS_FIELD,
	FOCUS_ID_LIMIT,
	TAB_STATE_META,
	VEIL_META,
	REPLACE_META,
	VEILS_LIMIT,
	WAITING_PUSHES_LIMIT,
	TEXT_FIELD,
	TIMER_ATTRIBUTE,
	TIMER_EVENT,
	TIMER_TOKEN,
	TOKEN_FIELD,
	TOPIC_FIELD,
	UPLOAD_PROGRESS_ATTRIBUTE,
	basePathOf,
	isReservedParam,
	linkEventUrl,
	type Answer,
	type Call,
	type CallAttributes,
	type Download,
	type Fire,
	type HeadItem,
	type Push,
	type Throttle,
	type Update
} from './protocol.ts';
import { PushConnection, type OpenEvents, type OpenSocket } from './push.ts';
import { removeElements } from './removal.ts';
import { Selectors } from './selectors.ts';
import { TabGuard, randomId, tabEnvironment, tabId, type TabEnvironment, type Verdict } from './tabs.ts';
import { Topic, Topics, type DropReason, type Subscriber, type Unsubscribe } from './topics.ts';
import { Busy, Indicators, LocalVeils, veilDrops } from './veil.ts';

/** The key of the session's storage that keeps when a page last loaded again because its connection was refused (#139). */
export const REFUSED_KEY = 'bails-push-refused';

/** The milliseconds after such a load in which a refused connection loads no page again, so a page never loops. */
export const REFUSED_WAIT = 60_000;

/**
 * The events the client listens for, which an element sends from itself and the elements inside it; an element names
 * one with `data-bails-on-<event>`. It listens for others only where {@link LISTENS_ATTRIBUTE} names them (#1605), as a
 * widget's script fires events of names the browser has too, `select` and `close`.
 */
export const EVENTS = [
	'click',
	'dblclick',
	'change',
	'input',
	'submit',
	'reset',
	'keydown',
	'keyup',
	'focusin',
	'focusout',
	'mousedown',
	'mouseup',
	'mouseover',
	'mouseout',
	'contextmenu',
	'copy',
	'cut',
	'paste'
];

/** The events the client listens for that do not bubble, which an element sends from itself alone (#186). */
export const TARGET_EVENTS = ['focus', 'blur', 'mouseenter', 'mouseleave'];

/** The events whose listeners on the document the browser takes as passive, unless told otherwise. */
const PASSIVE_EVENTS = ['wheel', 'mousewheel', 'touchstart', 'touchmove'];

/** The events of the keys a veil takes (#736). */
const KEY_EVENTS = ['keydown', 'keypress', 'keyup'];

/** What comes before the browser follows a link, opens it in a new tab or copies it (#999). */
const LINK_EVENTS = ['pointerdown', 'focusin', 'click'];

/** What the page's scripts can change. */
export interface Options {
	/** The milliseconds before the veil shows. */
	veilDelay: number;
	/** The milliseconds after which a request with no answer is an error; 0 for none. */
	timeout: number;
	/** The message of an error. */
	errorText: string;
	/** Whether the page connects by WebSocket when the application takes them (#14). */
	websocket: boolean;
}

/** The key of a keyboard event and the modifiers held with it (#1857), as the fields its call sends; none for another. */
function keyFields(event: Event): { name: string; value: string }[] {
	const { key, ctrlKey, shiftKey, altKey, metaKey } = event as KeyboardEvent;
	if (!KEY_EVENTS.includes(event.type) || typeof key !== 'string') {
		return [];
	}
	const held = Object.entries({ ctrl: ctrlKey, shift: shiftKey, alt: altKey, meta: metaKey });
	const names = held.filter(([, down]) => down).map(([name]) => name);
	return [
		{ name: KEY_FIELD, value: key },
		{ name: MODIFIERS_FIELD, value: names.join(' ') }
	];
}

/** What the client needs of the browser; the tests give their own. */
export interface Environment {
	window: Window & typeof globalThis;
	fetch(url: string, init: RequestInit): Promise<Response>;
	/**
	 * Sends a request with files (#177), as `fetch` does, and tells `progress` how many bytes of its body went so far and
	 * how many there are, or 0 while it does not know, as `XMLHttpRequest` tells them; without it, files go by `fetch`,
	 * which tells nothing of them.
	 */
	upload?: Upload;
	/** Goes to another URL. */
	assign(url: string): void;
	/**
	 * Goes to another URL in place of the page in the tab's history (#180), as `location.replace`; without it,
	 * {@link assign}.
	 */
	replace?(url: string): void;
	/** Loads the page again. */
	reload(): void;
	/** Opens the connection for what the server pushes (#13), as `new EventSource(url)`; without it, the page gets none. */
	events?: OpenEvents;
	/** Opens a WebSocket (#14), as `new WebSocket(url)`; without it, the page keeps to server-sent events and Ajax. */
	socket?: OpenSocket;
	/** Saves a download's blob as a file named `name` (#179); without it, a link with `download` saves it. */
	save?(blob: Blob, name: string): void;
	/**
	 * Opens a new window at a download's URL (#179) that cannot reach this page, and gives it, or `null` when the browser
	 * refused; without it, `window.open`.
	 */
	open?(url: string): Window | null;
	/**
	 * The nonce of the page's Content Security Policy (#183), which the client's own `<script>` carries. The client sets
	 * it on the scripts and style sheets it adds for the head items of an Ajax answer, so they load as those the page
	 * wrote; empty or missing on a page without one.
	 */
	nonce?: string;
	/**
	 * What finds out that a second tab shows the page (#180): the tab's storage, the line to the other tabs and the
	 * document's age; `null` for nothing to find out. Without it, those of `window`.
	 */
	tabs?: TabEnvironment | null;
}

/** Sends a request with files, telling `progress` how much of its body went (#177). */
export type Upload = (url: string, init: RequestInit, progress: (loaded: number, total: number) => void) => Promise<Response>;

/**
 * The fields a script sends with an event it fires: a value of text, a number or a boolean, or a list of them under
 * the same name; null and undefined send nothing.
 */
export type Fields = Record<string, unknown>;

/**
 * A function of the page's script that gives the parameters of the calls whose elements name it (#186), registered with
 * `Bails.parameters`: an object of names and values, each a string or a list of strings, read when a call is queued.
 */
export type Parameters = (attrs: Attributes) => Record<string, string | string[]>;

/** What the page's scripts reach as `window.Bails`. */
export interface Api {
	/** With `veil`, the call veils that element (#601), as a call from inside an element with `data-bails-veil`. */
	fire(element: Element, event: string, fields?: Fields, veil?: Element): boolean;
	/** Sends the event as the page is left (#1219), in `beforeunload` or `pagehide`: nothing hears its answer. */
	leave(element: Element, event: string, fields?: Fields): boolean;
	/**
	 * Registers the function the answers' calls name `name`. When it returns a promise, the client waits for it, at
	 * most the request's timeout, before the next call, the updates that follow it and the next request (#1604): so it
	 * must not wait for a request of the page itself.
	 */
	register(name: string, fn: (...args: never[]) => unknown): void;
	ajaxCallListener(name: string, listener: AjaxCallListener): void;
	parameters(name: string, fn: Parameters): void;
	onNodeAdded(listener: (element: Element) => void): Unsubscribe;
	onNodeRemoving(listener: (element: Element) => void): Unsubscribe;
	onMessage(listener: (message: unknown) => void): Unsubscribe;
	configure(options: Partial<Options>): void;
	/**
	 * The nonce of the page's Content Security Policy (#183), empty without one: for a script that adds a `<script>` or
	 * a `<style>` of its own, from a URL or code the application controls. Never for anything read from the page, the
	 * user or the server's data: an element with the nonce runs whatever it holds.
	 */
	readonly nonce: string;
	/**
	 * The base path the application is served under (#199), `/shop`, empty at the site's root: for a script that makes
	 * a URL of the application's, `${Bails.base}/orders.json`. Empty too when the page's meta holds no base path.
	 */
	readonly base: string;
	/**
	 * Holds the page's session (#793) while work that must not be cut off goes on, such as a long upload of a script's
	 * own: the page keeps the session meanwhile, and the session guard does not warn. The function returned lets it go;
	 * call it when the work ends or fails.
	 */
	holdSession(): () => void;
	Event: EventApi;
}

/** The topics the client publishes, which the page's scripts reach as `Bails.Event` (#152). */
export interface EventApi {
	/** The topics' names. */
	Topic: typeof Topic;
	/** Adds `subscriber` to `topic`'s subscribers, or to every topic's with `*`; the function returned removes it. */
	subscribe(topic: string, subscriber: Subscriber): Unsubscribe;
	/** Removes `subscriber` from `topic`'s; without it, every subscriber of `topic`; without `topic`, every one. */
	unsubscribe(topic?: string, subscriber?: Subscriber): void;
	/** Publishes `topic`, a script's own, with `args`. */
	publish(topic: string, ...args: unknown[]): void;
}

/** A field an Ajax call sends: an item of {@link Attributes.ep}. */
export interface Field {
	name: string;
	value: unknown;
}

/**
 * The attributes of an Ajax call (#152), which its listeners get, named as Wicket names the attributes of its own: the
 * URL, the event, the element's id, the form's, and the fields. Listeners read them, and add to `ep`.
 */
export interface Attributes {
	/** The URL the call posts to. */
	readonly u: string;
	/** The event's name: `click`, `submit`, a script's, `push`. */
	readonly e: string;
	/**
	 * The id of the element that sends the event; empty when it has none, as a component's element that needs no id
	 * (#140).
	 */
	readonly c: string;
	/**
	 * The id of the form whose fields the call sends: a submit's, or that of an element whose attributes say so (#186);
	 * absent for another call.
	 */
	readonly f?: string;
	/**
	 * The fields the call sends after the page's tokens, read when the event happened: a form's, a control's, a
	 * script's. A listener adds to them, or changes them, up to the precondition; from `beforeSend` on, the body is
	 * written. A value is text, a number or a boolean, or a file; null and undefined send nothing, and `bails-state` and
	 * `bails-token` are the client's own.
	 */
	ep: Field[];
	/** The element that sends the event. */
	readonly element: Element;
	/** The browser's event that made the call; absent for one a script fires or a push. */
	readonly event?: Event;
	/** Whether the call goes over the page's socket (#14), known from `beforeSend` on. */
	socket?: boolean;
	/** Its channel (#186), `<name>|<queue|drop|active>`, which an `init` may change; absent for the page's queue. */
	ch?: string;
	/** Its throttle (#186), which held it before its `init`. */
	readonly tr?: Throttle;
	/** Whether the client prevented the browser's default action of its event for it (#186). */
	readonly pd?: boolean;
	/** How far its event went (#186): `bubble`, `stop` or `stop-immediate`. */
	readonly sp?: string;
	/** The milliseconds after which it is an error without an answer (#186), which a listener may change up to `beforeSend`. */
	rt?: number;
	/** The selector of the children whose events its element takes (#186). */
	readonly sel?: string;
	/** The names of the functions whose parameters it sends (#186), added to `ep` before its `init`. */
	readonly dep?: string[];
	/** The id of the element that shows it waits or is on its way (#186), in place of the veil. */
	readonly i?: string;
	/** Whether it neither marks the page busy nor shows a veil (#487). */
	readonly nv?: boolean;
	/** The ids of the elements it veils in place of the page (#784). */
	readonly v?: string[];
	/** Whether it aborts the form's upload on its way, then goes first (#804). */
	readonly cu?: boolean;
	/** Whether it goes beside a form's upload on its way, without waiting or a veil (#804). */
	readonly bu?: boolean;
}

/**
 * The handlers of an Ajax call listener (#152), after Wicket's `AjaxCallListener`: the functions a page's script
 * registers under a name with `Bails.ajaxCallListener`, which run for the calls of the elements that name it
 * (`ComponentExt::ajax_call_listener`), each before the topic of its moment. Each gets the call's attributes, and some
 * more: `precondition` cancels the call by returning `false`.
 */
export interface AjaxCallListener {
	init?(attrs: Attributes): void;
	/** The call waits its turn (#1608), in the channel of this name, empty for the page's queue. */
	queued?(attrs: Attributes, channel: string): void;
	/** The call will never go (#1608); its `done` follows, unless its throttle held it, before its `init`. */
	dropped?(attrs: Attributes, reason: DropReason): void;
	before?(attrs: Attributes): void;
	precondition?(attrs: Attributes): unknown;
	beforeSend?(attrs: Attributes): void;
	after?(attrs: Attributes): void;
	/** Bails' own (#177): a call that sends files sent `loaded` bytes of its body's `total`, or 0 while unknown. */
	progress?(attrs: Attributes, loaded: number, total: number): void;
	success?(attrs: Attributes, answer: unknown, status: number): void;
	failure?(attrs: Attributes, error: unknown, status: number): void;
	complete?(attrs: Attributes, status: number): void;
	done?(attrs: Attributes): void;
}

/** The moments of an Ajax call, each with its topic. */
const MOMENTS = Object.freeze({
	init: Topic.AJAX_CALL_INIT,
	queued: Topic.AJAX_CALL_QUEUED,
	dropped: Topic.AJAX_CALL_DROPPED,
	before: Topic.AJAX_CALL_BEFORE,
	precondition: Topic.AJAX_CALL_PRECONDITION,
	beforeSend: Topic.AJAX_CALL_BEFORE_SEND,
	after: Topic.AJAX_CALL_AFTER,
	progress: Topic.AJAX_CALL_PROGRESS,
	success: Topic.AJAX_CALL_SUCCESS,
	failure: Topic.AJAX_CALL_FAILURE,
	complete: Topic.AJAX_CALL_COMPLETE,
	done: Topic.AJAX_CALL_DONE
});

type Moment = keyof typeof MOMENTS;

/** The name of an Ajax call listener. */
const CALL_LISTENER_NAME = /^[A-Za-z0-9._-]+$/;

/** An event to send: an Ajax call. */
interface Request {
	url: string;
	/** The element with the event's attribute. */
	source: Element;
	event: string;
	/** The form a submit sends. */
	form: HTMLFormElement | null;
	/** The control a change or an input comes from. */
	control: Element | null;
	/** Whether it shows no veil: the event of a topic a push fired (#13). */
	quiet?: boolean;
	/** Its attributes, its fields among them, read when the event happened: a submit's files too (#66). */
	attrs: Attributes;
	/** The names of its element's Ajax call listeners. */
	listeners: string[];
	/** Whether its indicator shows (#186), until it is done. */
	indicated?: boolean;
	/** The element its script has it veil (#601), in place of the one around its source. */
	region?: Element;
	/** The veils of its own it shows (#601, #784), until it is done. */
	veiled?: Array<string | Element>;
	/** The timer whose tick it is (#186), armed again once it is done. */
	ticking?: Ticking;
	/** Whether its files are on their way (#804), until its answer came or it failed. */
	uploading?: boolean;
	/** Whether it was aborted on its way (#804): its `failure` runs, but no error shows and the queue goes on. */
	cancelled?: boolean;
	/** Whether its form was submitted before and that submit was not answered yet (#1043): `refuse` or `run`, as the form says. */
	twice?: string;
}

/** A timer of an element (#186): its ticks are its event of the element, one at a time. */
interface Ticking {
	/** Its event: `timer`, or `timer-2` and so on for the others of its element (#1442). */
	event: string;
	/** The milliseconds between a tick's answer and the next tick. */
	interval: number;
	/** When the interval started: the timer's start, or the last tick's end. */
	since: number;
	/** The timeout of the next tick; absent while a tick waits or is on its way, while the page is hidden, and once stopped. */
	timeout?: ReturnType<typeof setTimeout>;
	/** Whether a tick waits or is on its way. */
	busy: boolean;
	/** Whether a tick failed, which stops the timer. */
	failed: boolean;
}

/** A push to apply, in order with the answers (#13). */
interface Pushed {
	push: Push;
	/** The count of the user's changes when it came. */
	since: number;
	/** Whether it came over the page's socket (#14). */
	socket: boolean;
}

/** Where the focus was before an answer was applied. */
interface Focus {
	element: Element;
	start: number | null;
	end: number | null;
}

const NOT_TYPED = new Set(['checkbox', 'radio', 'file', 'hidden', 'submit', 'button', 'reset', 'image', 'range', 'color']);

/** The client of one page. */
export class Client {
	readonly options: Options = {
		veilDelay: 300,
		timeout: 60_000,
		errorText: 'The page could not be updated. Please try again.',
		websocket: true
	};
	/** The topics' subscribers (#152). */
	readonly topics = new Topics();
	readonly #functions = new Map<string, (...args: unknown[]) => unknown>();
	readonly #callListeners = new Map<string, AjaxCallListener>();
	/** The popup windows whose closing the page hears (#1395), each with its topic and its name. */
	readonly #popups = new Map<Window, [string, string]>();
	#popupTimer: number | undefined;
	/** The functions that give calls' parameters (#186), by name. */
	readonly #parameters = new Map<string, Parameters>();
	readonly #environment: Environment;
	readonly #document: Document;
	readonly #busy: Busy;
	/** The click a veil caught, given back once it is down (#733). */
	readonly #caught: CaughtClicks;
	readonly #lost: LostScripts;
	readonly #indicators: Indicators;
	readonly #localVeils: LocalVeils;
	/** The lazy panels' loads (#771). */
	readonly #lazy: LazyPanels;
	/** The check boxes that check a whole group (#1004). */
	readonly #selectors: Selectors;
	#queue: Array<Request | Pushed> = [];
	#current: Request | Pushed | null = null;
	/** Aborts the request on its way, its timer and the wait for its answer's head items. */
	#controller: AbortController | null = null;
	/** Aborted once the client stops, which ends every wait for the functions of an answer's calls (#1604). */
	#life = new AbortController();
	/** Whether the page is going away, after a redirect or a reload. */
	#leaving = false;
	/** Whether the function `listen` returned stopped the client: it sends nothing more (#72). */
	#stopped = false;
	/** The timers of the page's elements (#186), each element's by their events. */
	readonly #timers = new Map<Element, Map<string, Ticking>>();
	/** The events listened for by their names (#1605), with whether an element prevents their default action. */
	readonly #listened = new Map<string, { prevents: boolean; stop: () => void }>();
	/**
	 * The elements that sent what the browser tells of itself (#186), by id, or themselves when they have none: each
	 * sends it once while the page is shown, so an answer that renders it again does not make it send again.
	 */
	readonly #informed = new Set<string | Element>();
	/** The events a throttle holds (#186), by the id they are held under. */
	readonly #held = new Map<string, { request: Request; timer: ReturnType<typeof setTimeout> }>();
	/** When each form control was last changed by the user, by the count of changes. */
	readonly #edits = new WeakMap<Element, number>();
	/** The editors of editable labels whose save or cancel waits or is on its way (#1133). */
	readonly #closing = new WeakSet<Element>();
	/** The ids of the updates whose control matched by place and renamed was warned of (#857). */
	readonly #renamedWarned = new Set<string>();
	#editCount = 0;
	/** The bytes of the events sent as the page is left that are on their way (#1219). */
	#leavingBytes = 0;
	/** The connection for what the server pushes (#13). */
	readonly #push: PushConnection | null;
	/** Aborts the request that asks why the connection failed (#139). */
	#probe: AbortController | null = null;
	/** The nonce of the page's Content Security Policy (#183), or empty. */
	readonly #nonce: string;
	/** What finds out that a second tab shows the page (#180). */
	#tabs: TabGuard | null = null;
	/** Whether the page waits to know it is the tab's own (#180): its events wait, and go once it is. */
	#checking = false;
	/** What the page does once it is the tab's own (#180): what it does once loaded, or shown from the cache. */
	#afterCheck: Array<() => void> = [];
	/** Whether a second tab shows the page (#180), which sends nothing more. */
	#duplicated = false;
	/** Whether the console was told that the page's base path is wrong (#199). */
	#wrongBase = false;
	/** What sends the page where the server says once its session ended on its own (#577). */
	readonly #session: SessionWatch;
	/** Whether a script configured the `veilDelay`, which wins over the page's (#462). */
	#veilConfigured = false;

	constructor(environment: Environment) {
		this.#environment = environment;
		this.#nonce = environment.nonce ?? '';
		this.#document = environment.window.document;
		this.#caught = new CaughtClicks(this.#document);
		this.#lost = new LostScripts(this.#document, this.#nonce);
		this.#busy = new Busy(this.#document, () => this.#veilDelay(), () => this.#caught.lowered());
		this.#indicators = new Indicators(this.#document);
		this.#localVeils = new LocalVeils(this.#document, () => this.#veilDelay(), () => this.#caught.lowered());
		this.#lazy = new LazyPanels({
			document: this.#document,
			fetch: (url, init) => this.#environment.fetch(url, init),
			state: () => meta(this.#document, STATE_FIELD),
			timeout: () => this.options.timeout,
			edits: () => this.#editCount,
			apply: (answer, since, signal) => this.#applyLazy(answer, since, signal),
			loaded: (element) => this.#contentLoaded(element)
		});
		this.#selectors = new Selectors(this.#document, (box) => this.#edits.set(box, ++this.#editCount));
		this.#session = new SessionWatch(
			environment.window,
			(url, init) => environment.fetch(url, init),
			(url) => {
				this.#leave();
				this.#environment.assign(url);
			}
		);
		const events = environment.events;
		this.#push = events
			? new PushConnection(
					events,
					(push, socket) => this.#pushed(push, socket),
					environment.socket,
					(url) => void this.#refused(url),
					(topic) => this.#connection(topic)
				)
			: null;
	}

	/**
	 * Listens on the document. The function returned stops the client: it stops listening, drops the requests that
	 * wait, aborts the one on its way and applies no answer, and leaves no timer, veil or message behind (#72).
	 */
	listen(): () => void {
		this.#stopped = false;
		this.#life = new AbortController();
		this.#lost.start(this.#life.signal);
		const window = this.#environment.window;
		this.#guardTabs();
		const edited = (event: Event): void => {
			if (isElement(event.target)) {
				this.#edits.set(event.target, ++this.#editCount);
			}
		};
		const handle = (event: Event): void => this.#handle(event);
		const shown = (event: PageTransitionEvent): void => {
			if (event.persisted) {
				this.#leaving = this.#duplicated;
				this.#busy.stop();
				// Another tab may have taken the page meanwhile (#180).
				if (this.#tabs && !this.#duplicated) {
					this.#checking = true;
					this.#tabs.resume();
				}
				// What the page does once loaded, should it still wait, does this too.
				if (this.#afterCheck.length === 0) {
					this.#whenChecked(() => {
						this.#subscribe();
						this.#syncTimers();
						this.#sendClientInfo();
						this.#watchSession();
					});
				}
			}
		};
		// The connection closes when the page goes, and opens again if the browser shows it again from its cache; its
		// timers stop, and start again.
		const hidden = (): void => {
			this.#tabs?.pause();
			this.#push?.close();
			// The server need not wait for this page to come back, as for one whose connection broke (#1881).
			const left = this.#push?.left();
			if (left) {
				void this.#environment
					.fetch(left, { method: 'POST', credentials: 'same-origin', keepalive: true })
					.catch(() => undefined);
			}
			this.#stopTimers();
			this.#session.stop();
		};
		// The timers wait while the browser hides the page, and the ticks they missed go once it shows it (#186).
		const visibility = (): void => {
			for (const [element, timers] of this.#timers) {
				for (const ticking of timers.values()) {
					this.#arm(element, ticking);
				}
			}
			this.#lazy.arm();
		};
		// A veil takes the keys that press what it covers too, before any other listener (#736).
		const keys = (event: Event): void => {
			const covered = (element: Element): boolean => this.#busy.veiled() || this.#localVeils.covers(element);
			if (veilDrops(event as KeyboardEvent, covered)) {
				event.preventDefault();
				event.stopImmediatePropagation();
			}
		};
		for (const type of KEY_EVENTS) {
			window.addEventListener(type, keys, true);
		}
		const linked = (event: Event): void => {
			if (isElement(event.target)) {
				addState(event.target);
			}
		};
		for (const type of LINK_EVENTS) {
			this.#document.addEventListener(type, linked, true);
		}
		const editor = (event: Event): void => this.#editor(event);
		this.#document.addEventListener('keydown', editor, true);
		this.#document.addEventListener('focusout', editor, true);
		this.#document.addEventListener('input', edited, true);
		this.#document.addEventListener('change', edited, true);
		for (const type of EVENTS) {
			this.#document.addEventListener(type, handle);
		}
		this.#syncListened();
		const popup = (event: Event): void => {
			closePopup(window, event as MouseEvent);
			const opened = openPopup(window, event as MouseEvent);
			if (opened) {
				this.#watchPopup(...opened);
			}
		};
		this.#document.addEventListener('click', popup);
		for (const type of TARGET_EVENTS) {
			this.#document.addEventListener(type, handle, true);
		}
		window.addEventListener('pageshow', shown);
		window.addEventListener('pagehide', hidden);
		this.#document.addEventListener('visibilitychange', visibility);
		const unfollow = this.#caught.start();
		const unselect = this.#selectors.start();
		// The calls kept for the page are made once it has loaded, after the deferred scripts that register them; then
		// the page connects for its pushes.
		let loaded = false;
		const load = (): void => {
			if (!loaded) {
				loaded = true;
				remember(this.#document);
				this.#selectors.sync();
				this.#syncListened();
				this.#whenChecked(() => {
					this.#pageCalls();
					this.#subscribe();
					this.#syncTimers();
					this.#sendClientInfo();
					this.#watchSession();
				});
			}
		};
		if (this.#document.readyState === 'loading') {
			this.#document.addEventListener('DOMContentLoaded', load, { once: true });
		} else {
			queueMicrotask(load);
		}
		return () => {
			loaded = true;
			for (const type of KEY_EVENTS) {
				window.removeEventListener(type, keys, true);
			}
			for (const type of LINK_EVENTS) {
				this.#document.removeEventListener(type, linked, true);
			}
			this.#document.removeEventListener('keydown', editor, true);
			this.#document.removeEventListener('focusout', editor, true);
			this.#document.removeEventListener('input', edited, true);
			this.#document.removeEventListener('change', edited, true);
			for (const type of EVENTS) {
				this.#document.removeEventListener(type, handle);
			}
			for (const { stop } of this.#listened.values()) {
				stop();
			}
			this.#listened.clear();
			this.#document.removeEventListener('click', popup);
			window.clearInterval(this.#popupTimer);
			this.#popupTimer = undefined;
			this.#popups.clear();
			for (const type of TARGET_EVENTS) {
				this.#document.removeEventListener(type, handle, true);
			}
			this.#document.removeEventListener('DOMContentLoaded', load);
			window.removeEventListener('pageshow', shown);
			window.removeEventListener('pagehide', hidden);
			this.#document.removeEventListener('visibilitychange', visibility);
			unfollow();
			unselect();
			this.#tabs?.stop();
			this.#tabs = null;
			this.#checking = false;
			this.#afterCheck = [];
			this.#halt();
		};
	}

	/** Publishes `topic`, or nothing without one, once the popup window `opened` closed (#1395). */
	#watchPopup(opened: Window, name: string, topic: string | null): void {
		if (topic === null || !POPUP_TOPIC.test(topic)) {
			this.#popups.delete(opened);
			return;
		}
		this.#popups.set(opened, [topic, name]);
		// No event tells a page that a window it opened closed.
		this.#popupTimer ??= this.#environment.window.setInterval(() => {
			for (const [popup, [closed, named]] of [...this.#popups]) {
				if (popup.closed) {
					this.#popups.delete(popup);
					this.#publish(closed, named);
				}
			}
			if (this.#popups.size === 0) {
				this.#environment.window.clearInterval(this.#popupTimer);
				this.#popupTimer = undefined;
			}
		}, POPUP_INTERVAL);
	}

	/**
	 * Starts finding out whether a second tab shows the page (#180), when the page has a public id and a URL to go to,
	 * and the client is in a tab of its own: a page opened with its state token (`?s=`) waits meanwhile; a fresh visit's,
	 * whose instance is new, does not.
	 */
	#guardTabs(): void {
		const page = meta(this.#document, PAGE_META);
		const away = meta(this.#document, AWAY_META);
		if (this.#tabs || this.#duplicated || page === '' || away === '') {
			return;
		}
		const window = this.#environment.window;
		const environment = this.#environment.tabs === undefined ? tabEnvironment(window) : this.#environment.tabs;
		if (!environment) {
			return;
		}
		let fresh = true;
		try {
			fresh = !new URL(window.location.href).searchParams.has(STATE_PARAM);
		} catch {
			// A URL the browser shows is one.
		}
		this.#checking = !fresh;
		this.#tabs = new TabGuard(environment, page, fresh, (verdict) => this.#judged(verdict, away));
		this.#tabs.start();
	}

	/**
	 * The id of the tab, which the page's events bring when it has {@link TAB_STATE_META} (#576); empty for another
	 * page, or in a frame, or without the tab's storage.
	 */
	#tabId(): string {
		if (meta(this.#document, TAB_STATE_META) !== '1') {
			return '';
		}
		const environment =
			this.#environment.tabs === undefined ? tabEnvironment(this.#environment.window) : this.#environment.tabs;
		return environment ? tabId(environment) : '';
	}

	/** Runs `action` now, or once the page knows it is the tab's own (#180). */
	#whenChecked(action: () => void): void {
		if (this.#checking) {
			this.#afterCheck.push(action);
		} else {
			action();
		}
	}

	/** The page is the tab's own, and what waited goes; or a second tab shows it, and it goes to `away` (#180). */
	#judged(verdict: Verdict, away: string): void {
		if (verdict === 'duplicate') {
			this.#duplicate(away);
			return;
		}
		if (!this.#checking) {
			return;
		}
		this.#checking = false;
		const actions = this.#afterCheck;
		this.#afterCheck = [];
		for (const action of actions) {
			action();
		}
		this.#next();
	}

	/**
	 * A second tab shows the page (#180): it sends nothing more, the events that wait are dropped, its connection closes
	 * and its timers stop; then the topic `/tab/duplicate`, and unless a subscriber keeps the page, it goes to `away`, a
	 * URL of its own origin, or to the copy of the page the server makes (#318), in its place in the tab's history. A request already on its way, after a late answer of
	 * another tab, ends as it would: its render's id (#176) keeps it from running twice.
	 */
	#duplicate(away: string): void {
		if (this.#duplicated) {
			return;
		}
		this.#duplicated = true;
		this.#checking = false;
		this.#afterCheck = [];
		this.#leaving = true;
		const held = this.#release();
		this.#stopTimers();
		this.#push?.close();
		const dropped = this.#queue;
		this.#queue = [];
		this.#drop(dropped, 'leave');
		this.#dropHeld(held);
		const url = sameOrigin(this.#environment.window, away);
		if (url === null) {
			console.error('Bails: a second tab shows the page, which has no URL of its origin to go to');
		}
		const go = !this.#stopped && this.topics.publish(Topic.TAB_DUPLICATE, url) && url !== null;
		if (go) {
			this.#busy.showVeil();
			if (meta(this.#document, FORK_META) === '1') {
				void this.#fork(url);
			} else {
				this.#replace(url);
			}
		} else {
			this.#busy.stop();
			this.#indicators.end();
			this.#localVeils.end();
		}
	}

	#replace(url: string): void {
		const environment = this.#environment;
		if (environment.replace) {
			environment.replace(url);
		} else {
			environment.assign(url);
		}
	}

	/** Asks the server at `away` for a copy of the page (#318) and goes to it, or to `away` when it makes none. */
	async #fork(away: string): Promise<void> {
		this.#probe?.abort();
		const probe = new AbortController();
		this.#probe = probe;
		const timeout = this.options.timeout;
		const timer = timeout > 0 ? setTimeout(() => probe.abort(), timeout) : undefined;
		const tokens: [string, string, string] = [
			meta(this.#document, STATE_FIELD),
			meta(this.#document, TOKEN_FIELD),
			this.#tabId()
		];
		let copy: string | null = null;
		try {
			const response = await this.#environment.fetch(away, {
				method: 'POST',
				headers: {
					[AJAX_HEADER]: '1',
					'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8',
					Accept: 'application/json'
				},
				body: bodyOf(this.#document, [[FORK_FIELD, '1']], tokens).toString(),
				credentials: 'same-origin',
				signal: probe.signal
			});
			if (response.status !== 200 || !isJson(response)) {
				throw new Error(`the answer is ${response.status}, not JSON`);
			}
			const answer = (await response.json()) as Answer;
			copy = typeof answer.redirect === 'string' ? sameOrigin(this.#environment.window, answer.redirect) : null;
		} catch (error) {
			if (!this.#stopped) {
				console.error('Bails: the server made no copy of the page for this tab', error);
			}
		} finally {
			clearTimeout(timer);
			if (this.#probe === probe) {
				this.#probe = null;
			}
		}
		if (!this.#stopped) {
			this.#replace(copy ?? away);
		}
	}

	/** What the page's scripts reach as `window.Bails`. */
	api(): Api {
		const topics = this.topics;
		const base = (): string => this.#base() ?? '';
		return Object.freeze({
			fire: (element: Element, event: string, fields?: Fields, veil?: Element) => this.fire(element, event, fields, veil),
			leave: (element: Element, event: string, fields?: Fields) => this.leave(element, event, fields),
			register: (name: string, fn: (...args: never[]) => unknown) => this.register(name, fn),
			ajaxCallListener: (name: string, listener: AjaxCallListener) => this.ajaxCallListener(name, listener),
			parameters: (name: string, fn: Parameters) => this.parameters(name, fn),
			onNodeAdded: (listener: (element: Element) => void) =>
				this.#alias([Topic.DOM_NODE_ADDED], listener, 'the elements added'),
			onNodeRemoving: (listener: (element: Element) => void) =>
				this.#alias([Topic.DOM_NODE_REMOVING], listener, 'the elements removed'),
			onMessage: (listener: (message: unknown) => void) =>
				this.#alias([Topic.PUSH_MESSAGE, Topic.WEBSOCKET_MESSAGE], listener, 'the messages'),
			configure: (options: Partial<Options>) => this.configure(options),
			nonce: this.#nonce,
			get base(): string {
				return base();
			},
			holdSession: () => this.#session.hold(),
			Event: Object.freeze({
				Topic,
				subscribe: (topic: string, subscriber: Subscriber) => topics.subscribe(topic, subscriber),
				unsubscribe: (topic?: string, subscriber?: Subscriber) => topics.unsubscribe(topic, subscriber),
				publish: (topic: string, ...args: unknown[]) => {
					if (typeof topic !== 'string' || topic === '') {
						throw new TypeError('Bails: publish a topic');
					}
					topics.publish(topic, ...args);
				}
			})
		});
	}

	/** Subscribes `listener` to `topics` with the value each publishes, as the names before the topics did. */
	#alias(names: string[], listener: (value: never) => void, what: string): Unsubscribe {
		if (typeof listener !== 'function') {
			throw new TypeError(`Bails: a listener of ${what} is a function`);
		}
		const stops = names.map((topic) =>
			this.topics.subscribe(topic, (_event, value) => (listener as (value: unknown) => void)(value))
		);
		return () => {
			for (const stop of stops) {
				stop();
			}
		};
	}

	/**
	 * Sends `event` as the page's elements send theirs, for a script such as a widget's: to the URL of the attribute
	 * `data-bails-on-<event>` of `element` or the closest element around it that has one, with `fields` after the
	 * tokens, through the same queue, held by the element's throttle and in its channel (#186). The event may have any
	 * name of ASCII letters, digits, `-`, `_`, `.` and `:`.
	 *
	 * @returns whether the client took the event: not when no element has the attribute, as when the component is
	 *          disabled, or when the page is going away
	 */
	fire(element: Element, event: string, fields?: Fields, veil?: Element): boolean {
		if (!isElement(element) || typeof event !== 'string' || !EVENT_NAME.test(event)) {
			throw new TypeError('Bails: fire an event, named with ASCII letters, digits, -, _, . and :, at an element');
		}
		const sent = fieldsOf(fields);
		const attribute = EVENT_ATTRIBUTE_PREFIX + event;
		const source = element.closest(having(attribute));
		const url = source && eventUrlOf(source, attribute);
		if (!source || !url || this.#leaving || this.#stopped) {
			return false;
		}
		const request = requestOf(url, source, event, sent);
		if (veil && isElement(veil)) {
			request.region = veil;
		}
		this.#take(request);
		return true;
	}

	/**
	 * Sends `event` as {@link fire}, but at once, as the page is left (#1219): out of the queue, in a request that outlives
	 * the page, whose answer nothing hears. It spends no render, so a page that stays after all goes on as it was.
	 *
	 * @returns whether it was sent
	 */
	leave(element: Element, event: string, fields?: Fields): boolean {
		if (!isElement(element) || typeof event !== 'string' || !EVENT_NAME.test(event)) {
			throw new TypeError('Bails: leave with an event, named with ASCII letters, digits, -, _, . and :, at an element');
		}
		const attribute = EVENT_ATTRIBUTE_PREFIX + event;
		const source = element.closest(having(attribute));
		const url = source && eventUrlOf(source, attribute);
		if (!source || !url || this.#stopped || this.#duplicated || this.#checking) {
			return false;
		}
		const request = requestOf(url, source, event, fieldsOf(fields));
		this.#addParameters(request);
		const sent = sentFields(request.attrs.ep);
		if (sent.some(([, value]) => typeof value !== 'string')) {
			return false;
		}
		const form = bodyOf(this.#document, sent, [meta(this.#document, STATE_FIELD), meta(this.#document, TOKEN_FIELD), this.#tabId()]);
		form.append(LEAVING_FIELD, '1');
		const id = randomId(this.#environment.window.crypto);
		form.append(LEAVING_ID_FIELD, id);
		// URL-encoded, so a character is a byte.
		const body = form.toString();
		// Past the browser's limit a request that outlives the page is refused: a plain one may still get there.
		const keepalive = this.#leavingBytes + body.length <= LEAVING_LIMIT;
		const counted = keepalive ? body.length : 0;
		this.#leavingBytes += counted;
		const ended = (): void => {
			this.#leavingBytes -= counted;
			this.#tellLeaving(id, false);
		};
		this.#environment
			.fetch(url, {
				method: 'POST',
				headers: {
					[AJAX_HEADER]: '1',
					'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8',
					Accept: 'application/json'
				},
				body,
				credentials: 'same-origin',
				keepalive
			})
			.then(ended, ended);
		this.#tellLeaving(id, true);
		return true;
	}

	/**
	 * Names the event `id`, sent as the page is left, in the cookie the page brings when it is asked for again (#1704), or
	 * takes it out: that request may reach the server first. The other tabs' ids stay in it.
	 */
	#tellLeaving(id: string, sent: boolean): void {
		try {
			const pair = this.#document.cookie.split(';').find((each) => each.trim().startsWith(`${LEAVING_COOKIE}=`));
			const told = pair ? pair.slice(pair.indexOf('=') + 1).trim().split('.') : [];
			const ids = told.filter((each) => each !== '' && each !== id);
			if (!sent && ids.length === told.length) {
				return;
			}
			if (sent) {
				ids.push(id);
			}
			const age = ids.length > 0 ? LEAVING_COOKIE_AGE : 0;
			const secure = this.#document.location?.protocol === 'https:' ? '; Secure' : '';
			this.#document.cookie = `${LEAVING_COOKIE}=${ids.slice(-LEAVING_COOKIE_IDS).join('.')}; Path=${this.#base() || '/'}; Max-Age=${age}; SameSite=Lax${secure}`;
		} catch {
			// A page without cookies, as in a sandboxed frame: the server waits only for the events it has.
		}
	}

	/** Registers the function the answers' calls name `name`; the client waits for the promise it returns, if any (#1604). */
	register(name: string, fn: (...args: never[]) => unknown): void {
		if (typeof name !== 'string' || typeof fn !== 'function') {
			throw new TypeError('Bails: register a function under a name');
		}
		this.#functions.set(name, fn as (...args: unknown[]) => unknown);
	}

	/**
	 * Registers the Ajax call listener `name` (#152): the handlers of the calls of the elements that name it in their
	 * `data-bails-call-listeners`, in place of those registered under the name before.
	 */
	ajaxCallListener(name: string, listener: AjaxCallListener): void {
		if (typeof name !== 'string' || !CALL_LISTENER_NAME.test(name) || typeof listener !== 'object' || listener === null) {
			throw new TypeError(
				'Bails: register an Ajax call listener, an object of handlers, under a name of ASCII letters, digits, -, _ and .'
			);
		}
		for (const [moment, handler] of Object.entries(listener)) {
			if (!(moment in MOMENTS) || typeof handler !== 'function') {
				throw new TypeError(`Bails: ${moment} is no handler of an Ajax call listener`);
			}
		}
		this.#callListeners.set(name, { ...listener });
	}

	/**
	 * Registers the function `name` that gives the parameters of the calls whose elements name it in their `dep` (#186),
	 * in place of the one registered under the name before.
	 */
	parameters(name: string, fn: Parameters): void {
		if (typeof name !== 'string' || !CALL_LISTENER_NAME.test(name) || typeof fn !== 'function') {
			throw new TypeError('Bails: register a function of parameters under a name of ASCII letters, digits, -, _ and .');
		}
		this.#parameters.set(name, fn);
	}

	/**
	 * The milliseconds before the veil shows (#462): the `veilDelay` a script configured, else the page's
	 * {@link VEIL_META}, `none` for never, else the option's default.
	 */
	#veilDelay(): number {
		if (!this.#veilConfigured) {
			const content = meta(this.#document, VEIL_META);
			if (content === 'none') {
				return Number.POSITIVE_INFINITY;
			}
			if (/^\d{1,6}$/.test(content)) {
				return Number(content);
			}
		}
		return this.options.veilDelay;
	}

	/** Changes the options given; the others stay. */
	configure(options: Partial<Options>): void {
		const { veilDelay, timeout, errorText, websocket } = options ?? {};
		if (typeof veilDelay === 'number' && !Number.isNaN(veilDelay)) {
			this.options.veilDelay = veilDelay;
			this.#veilConfigured = true;
		}
		if (typeof timeout === 'number' && timeout >= 0) {
			this.options.timeout = timeout;
		}
		if (typeof errorText === 'string') {
			this.options.errorText = errorText;
		}
		if (typeof websocket === 'boolean') {
			this.options.websocket = websocket;
		}
	}

	/**
	 * Sends the call of the closest element, from the event's target up, with the event's attribute; one that takes the
	 * events of its children that match its selector, only for them (#186). An event that does not bubble goes from its
	 * target alone, or a child its selector matches. The element's attributes say whether the browser's default action
	 * is prevented and how far the event goes: to the calls of the elements around it too, with `bubble`. An event
	 * `listened` for by its name goes only from elements that name it (#1605), and also when a script prevented its
	 * default action, as one that accepts a drop does.
	 */
	#handle(event: Event, listened = false): void {
		const type = event.type;
		if (type === 'keydown') {
			this.#enter(event as KeyboardEvent);
		}
		const target = event.target;
		if (!isElement(target) || (event.defaultPrevented && !listened) || postsPage(event)) {
			return;
		}
		// An HTML element's attributes have lower-case names.
		const attribute = EVENT_ATTRIBUTE_PREFIX + (listened ? type.toLowerCase() : type);
		const sends = listened ? `${having(attribute)}[${LISTENS_ATTRIBUTE}~="${type}"]` : having(attribute);
		const bubbles = listened ? event.bubbles : !TARGET_EVENTS.includes(type);
		let source = bubbles ? sourceOf(event, target, sends) : target.closest(sends);
		for (; source; source = source.parentElement?.closest(sends) ?? null) {
			const call = callOf(source, type);
			const child = call.sel ? childOf(target, source, call.sel, bubbles) : null;
			if (call.sel ? !child : !bubbles && source !== target) {
				continue;
			}
			const url = eventUrlOf(source, attribute);
			if (!url) {
				return;
			}
			if (call.pd || type === 'submit' || (type === 'click' && isLinkOrButton(child ?? source))) {
				event.preventDefault();
			}
			if (call.sp === 'stop') {
				event.stopPropagation();
			} else if (call.sp === 'stop-immediate') {
				event.stopImmediatePropagation();
			}
			if (this.#leaving) {
				return;
			}
			const request = this.#request(event, source, url, call);
			request.attrs.ep.push(...keyFields(event));
			if (child) {
				request.attrs.ep.push({ name: CHILD_FIELD, value: child.id });
			}
			this.#take(request);
			if (call.sp !== 'bubble') {
				return;
			}
		}
	}

	/** Sends `request` now, or once its throttle lets it (#186): a newer event held under the same id takes its place. */
	#take(request: Request): void {
		const throttle = request.attrs.tr;
		if (!throttle) {
			this.#enqueue(request);
			return;
		}
		const key = typeof throttle.id === 'string' && throttle.id !== '' ? `#${throttle.id}` : `${keyOf(request.source)}.${request.event}`;
		const held = this.#held.get(key);
		const release = (): void => {
			const now = this.#held.get(key);
			this.#held.delete(key);
			if (now && !this.#leaving && !this.#stopped) {
				this.#enqueue(now.request);
			}
		};
		const delay = Math.max(0, Number(throttle.d) || 0);
		if (!held) {
			this.#held.set(key, { request, timer: setTimeout(release, delay) });
			return;
		}
		const replaced = held.request;
		held.request = request;
		if (throttle.p === true) {
			clearTimeout(held.timer);
			held.timer = setTimeout(release, delay);
		}
		this.#moment('dropped', replaced, 'throttle' satisfies DropReason);
	}

	/**
	 * Starts the timers of the elements with `data-bails-timer` that the page shows (#186), and stops those of the
	 * elements that left it and those the attribute lost; a timer whose interval changed starts anew. A timer that runs
	 * keeps its interval, and one that a failed tick stopped stays stopped.
	 */
	#syncTimers(): void {
		if (this.#stopped || this.#leaving) {
			return;
		}
		const shown = new Set<Ticking>();
		for (const element of this.#document.querySelectorAll(`[${TIMER_ATTRIBUTE}]`)) {
			for (const token of (element.getAttribute(TIMER_ATTRIBUTE) ?? '').split(/\s+/)) {
				const [, event = TIMER_EVENT, milliseconds] = TIMER_TOKEN.exec(token) ?? [];
				const interval = Number(milliseconds);
				if (!(interval >= SHORTEST_TIMER_INTERVAL) || !element.hasAttribute(EVENT_ATTRIBUTE_PREFIX + event)) {
					continue;
				}
				const timers = this.#timers.get(element) ?? new Map<string, Ticking>();
				this.#timers.set(element, timers);
				const ticking = timers.get(event);
				if (ticking?.interval === interval) {
					shown.add(ticking);
					continue;
				}
				clearTimeout(ticking?.timeout);
				const started: Ticking = { event, interval, since: Date.now(), busy: false, failed: false };
				shown.add(started);
				timers.set(event, started);
				this.#arm(element, started);
			}
		}
		for (const [element, timers] of this.#timers) {
			for (const [event, ticking] of timers) {
				if (!shown.has(ticking)) {
					clearTimeout(ticking.timeout);
					timers.delete(event);
				}
			}
			if (timers.size === 0) {
				this.#timers.delete(element);
			}
		}
		this.#syncListened();
		// The lazy panels the page shows now load (#771).
		this.#lazy.scan();
		this.#selectors.sync();
	}

	/**
	 * Listens for the events the page's elements name in their {@link LISTENS_ATTRIBUTE} (#1605), and no longer for those
	 * none names: while it is captured for one that does not bubble. A listener is passive, as the browser's default for
	 * its event, unless an element prevents the event's default action.
	 */
	#syncListened(): void {
		if (this.#stopped) {
			return;
		}
		const named = new Map<string, boolean>();
		for (const element of this.#document.querySelectorAll(`[${LISTENS_ATTRIBUTE}]`)) {
			for (const type of (element.getAttribute(LISTENS_ATTRIBUTE) ?? '').split(/\s+/)) {
				if (EVENT_NAME.test(type) && !EVENTS.includes(type) && !TARGET_EVENTS.includes(type)) {
					const prevents = PASSIVE_EVENTS.includes(type) && callOf(element, type).pd === true;
					named.set(type, named.get(type) === true || prevents);
				}
			}
		}
		for (const [type, { prevents, stop }] of this.#listened) {
			if (named.get(type) !== prevents) {
				stop();
				this.#listened.delete(type);
			}
		}
		for (const [type, prevents] of named) {
			if (this.#listened.has(type)) {
				continue;
			}
			const passive = PASSIVE_EVENTS.includes(type) && !prevents;
			const captured = (event: Event): void => {
				if (!event.bubbles) {
					this.#handle(event, true);
				}
			};
			const bubbled = (event: Event): void => this.#handle(event, true);
			this.#document.addEventListener(type, captured, { capture: true, passive });
			this.#document.addEventListener(type, bubbled, { passive });
			const stop = (): void => {
				this.#document.removeEventListener(type, captured, true);
				this.#document.removeEventListener(type, bubbled);
			};
			this.#listened.set(type, { prevents, stop });
		}
	}

	/**
	 * Sets the timeout of the next tick of a timer of `element`, an interval after its start or its last tick's answer:
	 * none while a tick waits or is on its way, once one failed, and while the page is hidden; one that is due goes at
	 * once.
	 */
	#arm(element: Element, ticking: Ticking): void {
		clearTimeout(ticking.timeout);
		ticking.timeout = undefined;
		if (ticking.busy || ticking.failed || this.#document.hidden || this.#stopped || this.#leaving) {
			return;
		}
		const wait = Math.max(0, ticking.since + ticking.interval - Date.now());
		ticking.timeout = setTimeout(() => this.#tick(element, ticking), wait);
	}

	/** Whether `ticking` is still a timer of `element`: it did not stop. */
	#ticks(element: Element, ticking: Ticking): boolean {
		return this.#timers.get(element)?.get(ticking.event) === ticking;
	}

	/** Sends a tick of a timer of `element`: its event, as the others, without the veil. */
	#tick(element: Element, ticking: Ticking): void {
		ticking.timeout = undefined;
		const url = eventUrlOf(element, EVENT_ATTRIBUTE_PREFIX + ticking.event);
		if (!this.#ticks(element, ticking) || !element.isConnected || !url) {
			return;
		}
		ticking.busy = true;
		const request = requestOf(url, element, ticking.event, [], { quiet: true });
		request.ticking = ticking;
		this.#take(request);
	}

	/**
	 * Sends the event `client-info` of each element of the page with its attribute that has not sent it yet (#186),
	 * with what the browser tells of itself, as the other events but without the veil.
	 */
	#sendClientInfo(): void {
		if (this.#stopped || this.#leaving) {
			return;
		}
		const attribute = EVENT_ATTRIBUTE_PREFIX + CLIENT_INFO_EVENT;
		for (const element of this.#document.querySelectorAll(`[${attribute}]`)) {
			const url = eventUrlOf(element, attribute);
			const key = element.id || element;
			if (!url || this.#informed.has(key)) {
				continue;
			}
			this.#informed.add(key);
			this.#take(requestOf(url, element, CLIENT_INFO_EVENT, clientInfo(this.#environment.window), { quiet: true }));
		}
	}

	/** Stops every timer: the page goes away, or the client stops. */
	#stopTimers(): void {
		for (const timers of this.#timers.values()) {
			for (const ticking of timers.values()) {
				clearTimeout(ticking.timeout);
			}
		}
		this.#timers.clear();
		this.#lazy.stop();
	}

	/**
	 * Lets go of the events the throttles hold, unsent: they had no `init`, so they have no `done`.
	 *
	 * @returns their calls, whose `dropped` is the caller's to run
	 */
	#release(): Request[] {
		const held = [...this.#held.values()];
		this.#held.clear();
		return held.map(({ request, timer }) => {
			clearTimeout(timer);
			return request;
		});
	}

	/**
	 * Saves the editor of an editable label once it is left or Enter is pressed, Ctrl+Enter in a text area, and cancels
	 * it at Escape (#1133): once, until its call is done. The keys go no further, to a form or a dialog around it.
	 */
	#editor(event: Event): void {
		const target = event.target;
		if (!isElement(target) || !target.hasAttribute(EDITOR_ATTRIBUTE)) {
			return;
		}
		let name = SAVE_EVENT;
		if (event.type === 'keydown') {
			const { key, isComposing, ctrlKey, metaKey } = event as KeyboardEvent;
			const enter = key === 'Enter' && (target.localName !== 'textarea' || ctrlKey || metaKey);
			if (isComposing || !(enter || key === 'Escape')) {
				return;
			}
			event.preventDefault();
			event.stopPropagation();
			name = enter ? SAVE_EVENT : CANCEL_EVENT;
		} else if (!target.isConnected || this.#document.activeElement === target) {
			// The answer took it away, or the window lost the focus, not the editor.
			return;
		}
		const url = eventUrlOf(target, EVENT_ATTRIBUTE_PREFIX + name);
		if (!url || this.#leaving || this.#closing.has(target)) {
			return;
		}
		this.#closing.add(target);
		const fields = name === SAVE_EVENT ? controlFields(target) : [];
		this.#enqueue(requestOf(url, target, name, fields, { control: target, cause: event }));
	}

	/**
	 * Enter in a text field of a form inside a form, which renders as a `<div>` (#142): the browser would submit the
	 * outer `<form>` with its first button, which may be the outer form's, so the client submits the inner form, with
	 * its first button, as a browser does a form of its own, or without one when it has none.
	 */
	#enter(event: KeyboardEvent): void {
		const target = event.target;
		if (
			event.key !== 'Enter' ||
			event.defaultPrevented ||
			event.isComposing ||
			!isElement(target) ||
			target.localName !== 'input' ||
			!isTyped(target)
		) {
			return;
		}
		const form = (target as HTMLInputElement).form;
		const attribute = EVENT_ATTRIBUTE_PREFIX + 'submit';
		const inner = target.closest(`[${attribute}]`);
		const url = inner && eventUrlOf(inner, attribute);
		if (!form || !inner || !url || inner === form || !form.contains(inner)) {
			return;
		}
		event.preventDefault();
		const button = Array.from(form.elements).find(
			(control) =>
				isSubmitButton(control) &&
				!(control as HTMLButtonElement).disabled &&
				control.closest(`[${attribute}]`) === inner,
		);
		if (button) {
			form.requestSubmit(button as HTMLButtonElement);
		} else if (!this.#leaving) {
			this.#enqueue(requestOf(url, inner, 'submit', formFields(form, null), { form, cause: event }));
		}
	}

	/**
	 * The request of `event` from `source` to `url`, with its fields: a submit's form's, or a changed control's; with
	 * `f`, the fields of the form `source` is in, or is, but its files, as a validating form's (#186); with `sr`, those
	 * inside `source` when no form's go (#1595).
	 */
	#request(event: Event, source: Element, url: string, { f: whole, sr }: CallAttributes): Request {
		if (event.type === 'submit' && typeof whole !== 'string') {
			const form = isForm(event.target) ? event.target : source.closest('form');
			if (form) {
				const fields = formFields(form, (event as SubmitEvent).submitter ?? null);
				return requestOf(url, source, event.type, fields, { form, cause: event });
			}
		}
		const changed = event.type === 'change' || event.type === 'input';
		const control = changed ? ([event.target, source].find(isNamedControl) ?? undefined) : undefined;
		// A form's id: the call submits it (#1154), with its files.
		const named = typeof whole === 'string' ? this.#document.getElementById(whole) : null;
		const around = whole === true ? (isForm(source) ? source : source.closest('form')) : null;
		const form = isForm(named) ? named : around;
		if (form) {
			const all = formFields(form, null);
			const fields = named ? all : all.filter(([, value]) => typeof value === 'string');
			return requestOf(url, source, event.type, fields, { form, control, cause: event });
		}
		if (sr) {
			return requestOf(url, source, event.type, elementFields(source), { control, cause: event });
		}
		if (control) {
			return requestOf(url, source, event.type, controlFields(control), { control, cause: event });
		}
		return requestOf(url, source, event.type, [], { cause: event });
	}

	/**
	 * Puts `request` in the queue, once its call's `init` ran (#152), unless the same form's submit waits or is on its
	 * way. It takes the place of the `input` or `change` of the same control that waits last, and the event of a topic
	 * that of the same element, topic and data: the call that gives way is done.
	 */
	#enqueue(request: Request, first = false): void {
		if (request.event === 'submit' && request.form) {
			const same = (other: Request | Pushed | null): boolean =>
				isRequest(other) && other.event === 'submit' && other.form === request.form && other.source === request.source;
			if (same(this.#current) || this.#queue.some(same)) {
				const twice = request.source.getAttribute(SENT_TWICE_ATTRIBUTE);
				const refused = (other: Request | Pushed | null): boolean => same(other) && (other as Request).twice === 'refuse';
				if (twice !== 'run' && (twice !== 'refuse' || refused(this.#current) || this.#queue.some(refused))) {
					return;
				}
				request.twice = twice;
			}
		}
		for (const name of request.listeners) {
			if (!this.#callListeners.has(name)) {
				console.error(`Bails: no Ajax call listener is registered as "${name}"`);
			}
		}
		this.#addParameters(request);
		this.#moment('init', request);
		if (this.#leaving || this.#stopped) {
			this.#drop([request], 'leave');
			return;
		}
		// Its throttle held it while its element left the page (#1607): it aborts no upload and goes beside none.
		if (this.#left(request)) {
			this.#drop([request], 'gone');
			return;
		}
		// Beside a form's upload on its way, a call may abort it and go first, or go at once out of the queue (#804).
		if (request.attrs.cu === true && this.#cancelUpload()) {
			first = true;
		} else if (request.attrs.bu === true && this.#uploading() && !hasFiles(request)) {
			void this.#sendBeside(request);
			return;
		}
		// Every channel goes through the page's one queue, so no call goes with the state another one went with (#176);
		// a channel chooses which of its calls are dropped before they go (#186).
		const [channel, kind] = channelOf(request.attrs.ch);
		if (channel !== '') {
			const same = (other: Request | Pushed | null): boolean => isRequest(other) && channelOf(other.attrs.ch)[0] === channel;
			if (kind === 'active' && (same(this.#current) || this.#queue.some(same))) {
				this.#drop([request], 'active');
				return;
			}
			if (kind === 'drop') {
				const dropped = this.#queue.filter(same);
				this.#queue = this.#queue.filter((other) => !same(other));
				this.#drop(dropped, 'drop');
			}
		}
		const indicator = request.attrs.i;
		if (typeof indicator === 'string' && indicator !== '') {
			this.#indicators.show(indicator, request.source);
			request.indicated = true;
		} else if (!request.quiet && request.attrs.nv !== true) {
			const regions = this.#regionsOf(request);
			if (regions.length > 0 || Array.isArray(request.attrs.v)) {
				request.veiled = regions.map((region) => this.#localVeils.show(region));
			}
		}
		const last = this.#queue[this.#queue.length - 1];
		if (
			isRequest(last) &&
			(request.event === 'input' || request.event === 'change') &&
			last.event === request.event &&
			last.source === request.source &&
			last.control === request.control
		) {
			this.#queue[this.#queue.length - 1] = request;
			this.#drop([last], 'newer');
			this.#tellQueued(request);
			return;
		}
		if (request.quiet) {
			// The event of a topic gives way to a newer one of the same data, which goes last; others wait, up to a limit (#973).
			const topic = fieldOf(request, TOPIC_FIELD);
			const data = fieldOf(request, DATA_FIELD);
			const waiting = this.#queue.filter(
				(other): other is Request =>
					isRequest(other) &&
					other.quiet === true &&
					other.event === request.event &&
					other.source === request.source &&
					fieldOf(other, TOPIC_FIELD) === topic
			);
			let dropped = waiting.filter((other) => fieldOf(other, DATA_FIELD) === data);
			if (dropped.length === 0 && waiting.length >= WAITING_PUSHES_LIMIT) {
				console.error(`Bails: more than ${WAITING_PUSHES_LIMIT} pushes of a topic wait, the oldest is dropped`);
				dropped = waiting.slice(0, 1);
			}
			this.#queue = this.#queue.filter((other) => !isRequest(other) || !dropped.includes(other));
			this.#drop(dropped, 'newer');
		} else if (marksBusy(request)) {
			this.#busy.start(request.veiled === undefined);
		}
		if (first) {
			this.#queue.unshift(request);
		} else {
			this.#queue.push(request);
		}
		this.#next();
		this.#tellQueued(request);
	}

	/** Runs the `queued` of `request` while it waits (#1608): not once it went, or was dropped. */
	#tellQueued(request: Request): void {
		if (this.#queue.includes(request)) {
			this.#moment('queued', request, channelOf(request.attrs.ch)[0]);
		}
	}

	/**
	 * Adds to `request`'s fields the parameters the functions its element names in `dep` give (#186), in order: each a
	 * string, of at most `PARAM_VALUE_LIMIT` bytes, under a name not the client's own, up to `DYNAMIC_PARAMS_LIMIT` of
	 * them. What is left out is logged, and so is a function that is not registered or throws; the call goes on.
	 */
	#addParameters(request: Request): void {
		let count = 0;
		for (const name of request.attrs.dep ?? []) {
			const fn = this.#parameters.get(name);
			if (!fn) {
				console.error(`Bails: no function of parameters is registered as "${name}"`);
				continue;
			}
			let given: unknown;
			try {
				given = fn(request.attrs);
			} catch (error) {
				console.error(`Bails: the function of parameters "${name}" failed`, error);
				continue;
			}
			if (typeof given !== 'object' || given === null || Array.isArray(given)) {
				console.error(`Bails: the function of parameters "${name}" gave no object of parameters`);
				continue;
			}
			for (const [param, values] of Object.entries(given)) {
				for (const value of Array.isArray(values) ? values : [values]) {
					if (isReservedParam(param) || param === '') {
						console.error(`Bails: "${param}" is the client's own, no parameter of "${name}"`);
					} else if (typeof value !== 'string') {
						console.error(`Bails: the parameter "${param}" of "${name}" is no string`);
					} else if (new TextEncoder().encode(value).length > PARAM_VALUE_LIMIT) {
						console.error(`Bails: the parameter "${param}" of "${name}" is longer than ${PARAM_VALUE_LIMIT} bytes`);
					} else if (count >= DYNAMIC_PARAMS_LIMIT) {
						console.error(`Bails: a call sends at most ${DYNAMIC_PARAMS_LIMIT} parameters of functions`);
						return;
					} else {
						request.attrs.ep.push({ name: param, value });
						count++;
					}
				}
			}
		}
	}

	/** The calls that throttles held as the page goes away are dropped (#1608), without a `done`. */
	#dropHeld(held: Request[]): void {
		for (const request of held) {
			this.#moment('dropped', request, 'leave' satisfies DropReason);
		}
	}

	/** The calls among `items`, taken out of the queue unsent, are dropped for `reason` (#1608), then done (#152). */
	#drop(items: Array<Request | Pushed>, reason: DropReason): void {
		for (const item of items) {
			if (isRequest(item)) {
				this.#moment('dropped', item, reason);
				this.#moment('done', item);
			}
		}
	}

	/**
	 * Whether the element of `request`, or its form, left the page or is now a placeholder, or its element no longer
	 * sends its event, as its component is disabled (#1607). One with the same id that took its place counts as it.
	 */
	#left(request: Request): boolean {
		const source = this.#shown(request.source);
		const sends = source !== null && eventUrlOf(source, EVENT_ATTRIBUTE_PREFIX + request.event) !== null;
		const left = !sends || (request.form !== null && this.#shown(request.form) === null);
		if (left && request.event === CLIENT_INFO_EVENT) {
			// It was not told, so it is once its element shows again.
			this.#informed.delete(request.source.id || request.source);
		}
		return left;
	}

	/** `element`, or the one with its id that took its place; `null` once it left the page or is a placeholder. */
	#shown(element: Element): Element | null {
		const now = element.isConnected ? element : element.id ? this.#document.getElementById(element.id) : null;
		return now?.hasAttribute(PLACEHOLDER_ATTRIBUTE) ? null : now;
	}

	/**
	 * The elements `request` veils in place of the page (#601, #784): those its script gave, else those of the ids its
	 * attributes name in `v` that the page has, else the one around its source.
	 */
	#regionsOf(request: Request): Element[] {
		if (request.region) {
			return [request.region];
		}
		const ids = request.attrs.v;
		if (Array.isArray(ids) && ids.length > 0) {
			return ids
				.slice(0, VEILS_LIMIT)
				.filter((id): id is string => typeof id === 'string' && id !== '')
				.map((id) => this.#document.getElementById(id))
				.filter((element): element is HTMLElement => element !== null);
		}
		const region = this.#localVeils.regionOf(request.source);
		return region ? [region] : [];
	}

	/**
	 * Runs the handlers of `moment` of the Ajax call listeners of `request`'s element, then publishes its topic, with
	 * the call's attributes and `args` (#152), as Wicket does; nothing once the client stopped. One that throws is
	 * logged and stops none of the others.
	 *
	 * @returns whether the call goes on: `false` when a `precondition` returned `false`
	 */
	#moment(moment: Moment, request: Request, ...args: unknown[]): boolean {
		if (moment === 'done' && request.veiled !== undefined) {
			request.veiled.forEach((key) => this.#localVeils.hide(key));
			request.veiled = undefined;
		}
		if (moment === 'done' && request.indicated) {
			request.indicated = false;
			this.#indicators.hide(request.attrs.i ?? '', request.source);
		}
		if (moment === 'done') {
			this.#closing.delete(request.source);
		}
		// A tick that a throttle dropped has no `done`, and its timer goes on.
		const ticking = moment === 'done' || moment === 'dropped' ? request.ticking : undefined;
		if (ticking) {
			request.ticking = undefined;
			ticking.busy = false;
			ticking.since = Date.now();
			if (this.#ticks(request.source, ticking)) {
				this.#arm(request.source, ticking);
			}
		}
		if (this.#stopped) {
			return moment !== 'precondition';
		}
		const attrs = request.attrs;
		for (const name of request.listeners) {
			const listener = this.#callListeners.get(name);
			const handler = listener?.[moment] as ((...args: unknown[]) => unknown) | undefined;
			if (typeof handler !== 'function') {
				continue;
			}
			try {
				if (handler.call(listener, attrs, ...args) === false && moment === 'precondition') {
					return false;
				}
			} catch (error) {
				console.error(`Bails: the ${moment} of the Ajax call listener "${name}" failed`, error);
			}
		}
		const passed = this.topics.publish(MOMENTS[moment], attrs, ...args);
		return moment !== 'precondition' || passed;
	}

	/** Publishes `topic` with `args`, unless the client stopped. */
	/** Marks the page's root element while its connection is open (#413), and tells the topic. */
	#connection(topic: string): void {
		const root = this.#document.documentElement;
		if (topic === Topic.PUSH_OPEN || topic === Topic.WEBSOCKET_OPEN) {
			root.setAttribute(CONNECTED_ATTRIBUTE, '');
		} else if (topic === Topic.PUSH_CLOSED || topic === Topic.WEBSOCKET_CLOSED) {
			root.removeAttribute(CONNECTED_ATTRIBUTE);
		}
		this.#publish(topic);
	}

	#publish(topic: string, ...args: unknown[]): void {
		if (!this.#stopped) {
			this.topics.publish(topic, ...args);
		}
	}

	/** Sends the next request, unless one is on its way. */
	#next(): void {
		if (this.#current || this.#leaving || this.#stopped || this.#checking) {
			return;
		}
		const item = this.#queue.shift();
		// The page stays busy and veiled for the calls left that want it, not for those that follow them (#1485).
		const left = [item, ...this.#queue].filter(marksBusy);
		if (left.length === 0) {
			this.#busy.stop();
		} else if (left.every((request) => request.veiled !== undefined)) {
			this.#busy.unwanted();
		}
		if (!item) {
			return;
		}
		this.#current = item;
		void (isRequest(item) ? this.#send(item) : this.#applyPush(item));
	}

	/**
	 * Sends `request`, when its turn came: its call's `before`, then its preconditions, which may cancel it, then its
	 * `beforeSend`, and its `after` once it is on its way (#152).
	 */
	async #send(request: Request): Promise<void> {
		// A tick whose timer stopped while it waited, as its element left the page, is not sent (#186).
		if (request.ticking && !this.#ticks(request.source, request.ticking)) {
			this.#drop([request], 'gone');
			this.#current = null;
			this.#next();
			return;
		}
		// An answer or a push took its element away while it waited (#1607).
		if (this.#left(request)) {
			this.#drop([request], 'gone');
			this.#current = null;
			this.#next();
			return;
		}
		this.#moment('before', request);
		if (this.#current !== request) {
			return;
		}
		if (!this.#moment('precondition', request)) {
			this.#moment('done', request);
			if (this.#current === request) {
				this.#current = null;
				this.#next();
			}
			return;
		}
		if (this.#current !== request) {
			return;
		}
		const state = meta(this.#document, STATE_FIELD);
		const token = meta(this.#document, TOKEN_FIELD);
		const tab = this.#tabId();
		const fields = sentFields(request.attrs.ep);
		const files = fields.some(([, value]) => typeof value !== 'string');
		const body = bodyOf(this.#document, fields, [state, token, tab]);
		if (request.twice === 'refuse') {
			body.append(SENT_TWICE_FIELD, '1');
		}
		// Over the page's socket when it takes the events (#14), but a submit with a file, which goes as multipart, and an
		// event of a form with limits of its own (#1584), which may bring more than a frame.
		const push = this.#push;
		const socket = push?.events === true && !files && !request.url.includes(`${LIMITS_PARAM}=`);
		request.attrs.socket = socket;
		this.#moment('beforeSend', request);
		if (this.#current !== request) {
			return;
		}
		const since = this.#editCount;
		const sent = sentControl(this.#document, fields);
		const controller = new AbortController();
		this.#controller = controller;
		const timeout = this.#timeout(request);
		const timer = timeout > 0 ? setTimeout(() => controller.abort(), timeout) : undefined;
		controller.signal.addEventListener('abort', () => clearTimeout(timer), { once: true });
		let status = 0;
		let answer: unknown;
		let errorPage: unknown = null;
		if (socket && push) {
			const sending = push.send(request.url, body.toString(), controller.signal);
			this.#moment('after', request);
			try {
				const reply = await sending;
				if (typeof reply.cookie === 'string') {
					await this.#setCookies(reply.cookie, token, controller.signal);
				}
				if (typeof reply.error === 'number') {
					status = reply.error;
					errorPage = reply.page;
					throw new Error(`the answer is ${status}: ${String(reply.text ?? '')}`);
				}
				status = 200;
				answer = reply.answer;
			} catch (error) {
				if (this.#current === request) {
					this.#fail(request, status, error, errorPage);
				}
				return;
			} finally {
				clearTimeout(timer);
			}
			await this.#answered(request, answer, since, controller, status, sent);
			return;
		}
		const init: RequestInit = {
			method: 'POST',
			headers: files
				? { [AJAX_HEADER]: '1', ...this.#socketHeader(), Accept: 'application/json' }
				: {
						[AJAX_HEADER]: '1',
						...this.#socketHeader(),
						'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8',
						Accept: 'application/json'
					},
			body: files ? body : body.toString(),
			credentials: 'same-origin',
			signal: controller.signal
		};
		// Files go so that the page hears how much of them went (#177): the call's `progress`, and the form's bars, which
		// the veil leaves uncovered until the last byte went.
		const upload = files ? this.#environment.upload : undefined;
		const bars = upload ? progressBars(request.form) : [];
		// The session is held while files go, so that it neither ends nor warns before they went (#793).
		const letGo = upload ? this.#session.hold() : null;
		let fetching: Promise<Response>;
		request.uploading = files;
		try {
			if (upload) {
				if (bars.length > 0) {
					this.#busy.hold();
					this.#localVeils.hold();
					showBars(bars);
				}
				fetching = upload.call(this.#environment, request.url, init, (loaded, total) => {
					if (this.#current !== request || controller.signal.aborted) {
						return;
					}
					fillBars(bars, loaded, total);
					this.#moment('progress', request, loaded, total);
					if (total > 0 && loaded >= total) {
						this.#busy.release();
						this.#localVeils.release();
					}
				});
			} else {
				fetching = this.#environment.fetch(request.url, init);
			}
		} catch (error) {
			fetching = Promise.reject(error);
		}
		this.#moment('after', request);
		try {
			const response = await fetching;
			status = response.status;
			errorPage = response.headers.get(ERROR_PAGE_HEADER);
			if (status !== 200 || !isJson(response)) {
				throw new Error(`the answer is ${status}, not JSON`);
			}
			answer = await response.json();
		} catch (error) {
			request.uploading = false;
			if (this.#current === request) {
				hideBars(bars);
				this.#busy.release();
				this.#localVeils.release();
				if (request.cancelled) {
					this.#cancelled(request, error);
				} else {
					this.#fail(request, status, error, errorPage);
				}
			}
			return;
		} finally {
			clearTimeout(timer);
			letGo?.();
		}
		request.uploading = false;
		hideBars(bars);
		this.#busy.release();
		this.#localVeils.release();
		// An upload whose form a call beside it took away applies nothing of its answer (#804).
		if (files && this.#current === request && !uploadShown(request)) {
			this.#cancelled(request, new DOMException('The form of the upload left the page', 'AbortError'));
			return;
		}
		await this.#answered(request, answer, since, controller, status, sent);
	}

	/**
	 * Applies the answer to `request`, then fetches the download it orders (#179), then runs its call's `success`,
	 * `complete` and `done` (#152), then sends the event that tells how the download went, before the next request.
	 */
	async #answered(
		request: Request,
		answer: unknown,
		since: number,
		controller: AbortController,
		status: number,
		sent: Sent | null
	): Promise<void> {
		// A client stopped while the request was on its way applies nothing of its answer.
		if (this.#current !== request) {
			return;
		}
		try {
			await this.#apply(answer, since, controller.signal, this.#timeout(request), request.event === 'submit', sent);
		} catch (error) {
			if (this.#current === request) {
				this.#fail(request, status, error);
			}
			return;
		}
		// An answer that sends the browser away orders no download.
		const download = isAnswer(answer) && !this.#leaving ? answer.download : undefined;
		let outcome: Outcome | null = null;
		if (this.#current === request && download && typeof download === 'object') {
			outcome = await this.#download(request, download, controller.signal);
		}
		if (this.#current === request) {
			this.#moment('success', request, answer, status);
			this.#moment('complete', request, status);
			this.#moment('done', request);
		}
		if (this.#current === request) {
			this.#current = null;
			this.#controller = null;
			if (download && outcome) {
				this.#downloaded(download, outcome);
			}
			this.#subscribe();
			this.#syncTimers();
			this.#sendClientInfo();
			this.#watchSession();
			this.#next();
		}
	}

	/**
	 * Fetches the file of `download`, ordered by the answer to `request` (#179), between the topics `/download/before`
	 * and `/download/success` or `/download/failure`. The request stays the current one, so the veil stays and the
	 * requests after it wait; it gives up after the options' `timeout`, as a failure with status `0`, and a frame or a
	 * window after `COOKIE_WAIT` whatever the timeout.
	 *
	 * @returns how it went; `null` when the client stopped meanwhile
	 */
	async #download(request: Request, download: Download, signal: AbortSignal): Promise<Outcome | null> {
		this.#publish(Topic.DOWNLOAD_BEFORE, request.attrs, download);
		const stop = new AbortController();
		const abort = (): void => stop.abort();
		signal.addEventListener('abort', abort, { once: true });
		const timeout = this.#timeout(request);
		const timer = timeout > 0 ? setTimeout(abort, timeout) : undefined;
		let outcome: Outcome;
		try {
			outcome = await fetchDownload(this.#environment, download, stop.signal);
		} catch (error) {
			if (!signal.aborted) {
				console.error('Bails: the download failed', error);
			}
			outcome = { ok: false, status: 0, text: '' };
		} finally {
			clearTimeout(timer);
			signal.removeEventListener('abort', abort);
		}
		if (signal.aborted || this.#current !== request) {
			return null;
		}
		if (outcome.ok) {
			this.#publish(Topic.DOWNLOAD_SUCCESS, request.attrs, download);
		} else {
			this.#publish(Topic.DOWNLOAD_FAILURE, request.attrs, download, outcome.status, outcome.text);
		}
		return outcome;
	}

	/** The milliseconds `request` waits for its answer, and its download: its own `rt` (#186), or the option's. */
	#timeout(request: Request): number {
		const own = request.attrs.rt;
		return typeof own === 'number' && own >= 0 ? own : this.options.timeout;
	}

	/**
	 * Tells the component that ordered `download` how it went (#179): the event `downloaded`, or `download-failed` with
	 * its `status` and `text`, from the element of the download's `id`, before the requests that wait. A failure that no
	 * element hears sends `bails:error`, whose default shows the message.
	 */
	#downloaded(download: Download, outcome: Outcome): void {
		const event = outcome.ok ? DOWNLOADED_EVENT : DOWNLOAD_FAILED_EVENT;
		const attribute = EVENT_ATTRIBUTE_PREFIX + event;
		const source = typeof download.id === 'string' ? this.#document.getElementById(download.id) : null;
		const url = source && eventUrlOf(source, attribute);
		if (source && url) {
			const fields: Array<[string, string]> = outcome.ok
				? []
				: [
						[STATUS_FIELD, String(outcome.status)],
						[TEXT_FIELD, outcome.text]
					];
			this.#enqueue(requestOf(url, source, event, fields), true);
			return;
		}
		if (!outcome.ok) {
			const window = this.#environment.window;
			const error = new window.CustomEvent('bails:error', {
				detail: { status: outcome.status, download: true },
				cancelable: true
			});
			if (this.#document.dispatchEvent(error)) {
				this.#busy.showMessage(this.options.errorText);
			}
		}
	}

	/**
	 * Sets the cookies the answer to an event sent over the socket set, which a socket's frame cannot (#14): it posts
	 * them, as the frame brought them sealed, to the server, which sets them.
	 */
	async #setCookies(sealed: string, token: string, signal: AbortSignal): Promise<void> {
		const body = new URLSearchParams();
		body.append(COOKIE_FIELD, sealed);
		body.append(TOKEN_FIELD, token);
		const base = this.#base();
		if (base === null) {
			throw new Error(`the page's ${BASE_META} is not a base path, so the cookies of the answer were not set`);
		}
		const response = await this.#environment.fetch(`${base}${COOKIE_PATH}`, {
			method: 'POST',
			headers: { 'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8' },
			body: body.toString(),
			credentials: 'same-origin',
			signal
		});
		if (response.status !== 204) {
			throw new Error(`the cookies of the answer were not set (${response.status})`);
		}
	}

	/** A push came (#13), over the socket or not: it waits for the answers before it, and shows no veil. */
	#pushed(push: Push, socket: boolean): void {
		if (this.#leaving || this.#stopped) {
			return;
		}
		// A page that switched the session guard off does not follow the push of its session's end (#793).
		if (push.sessionEnd === true && meta(this.#document, EXPIRY_META) === '') {
			return;
		}
		if (push.refused === true && !mayLoadAgain(this.#environment.window)) {
			console.error('Bails: the server refused the connection for pushes, so the page gets none');
			this.#push?.again();
			return;
		}
		this.#queue.push({ push, since: this.#editCount, socket });
		this.#next();
	}

	/**
	 * Applies a push as an answer, then gives its messages to the page's scripts, then sends the event `push` of each
	 * element subscribed with a handler to each topic it fires. One that cannot be applied is logged and dropped.
	 */
	async #applyPush(item: Pushed): Promise<void> {
		const controller = new AbortController();
		this.#controller = controller;
		const push = item.push;
		try {
			await this.#apply({ ...push, state: undefined, url: undefined, mark: undefined }, item.since, controller.signal);
			if (this.#current === item && !this.#leaving) {
				const topic = item.socket ? Topic.WEBSOCKET_MESSAGE : Topic.PUSH_MESSAGE;
				for (const message of list<unknown>(push.messages)) {
					this.#publish(topic, message);
				}
				for (const fire of list<Fire>(push.fire)) {
					this.#fire(fire);
				}
			}
		} catch (error) {
			console.error('Bails: a push could not be applied', error);
		}
		if (this.#current === item) {
			this.#current = null;
			this.#controller = null;
			this.#subscribe();
			this.#syncTimers();
			this.#sendClientInfo();
			this.#next();
		}
	}

	/** Sends the event `push` of each element subscribed to the topic `fire` names that has a handler. */
	#fire(fire: Fire): void {
		const topic = fire?.topic;
		if (typeof topic !== 'string') {
			return;
		}
		const fields: Array<[string, string]> = [[TOPIC_FIELD, topic]];
		if (fire.data !== undefined && fire.data !== null) {
			fields.push([DATA_FIELD, JSON.stringify(fire.data)]);
		}
		const attribute = EVENT_ATTRIBUTE_PREFIX + PUSH_EVENT;
		for (const source of this.#document.querySelectorAll(`[${PUSH_ATTRIBUTE}][${attribute}]`)) {
			const url = eventUrlOf(source, attribute);
			if (url && tokensOf(source).some((token) => token.split('~')[0] === topic)) {
				this.#enqueue(requestOf(url, source, PUSH_EVENT, [...fields], { quiet: true }));
			}
		}
	}

	/** Opens the page's connection for its subscriptions, or opens it anew when they changed (#13). */
	#subscribe(): void {
		if (!this.#push || this.#stopped || this.#leaving) {
			return;
		}
		const tokens: string[] = [];
		for (const element of this.#document.querySelectorAll(`[${PUSH_ATTRIBUTE}]`)) {
			for (const token of tokensOf(element)) {
				if (!tokens.includes(token)) {
					tokens.push(token);
				}
			}
		}
		// A base path the page's meta does not give right turns the connection off, rather than send the tokens to
		// another application's path (#199).
		const base = this.#base();
		if (base === null) {
			this.#push.update([]);
			return;
		}
		this.#push.update(tokens, this.#socketUrl(), meta(this.#document, MARK_META), base);
	}

	/**
	 * Waits the idle timeout of the page's session from now, its last request, then asks the server whether it ended on
	 * its own (#577); nothing when the page's meta gives none.
	 */
	#watchSession(): void {
		if (this.#stopped || this.#leaving || this.#duplicated) {
			return;
		}
		const seconds = Number(meta(this.#document, EXPIRY_META));
		const base = this.#base();
		if (!Number.isInteger(seconds) || seconds < 1 || base === null) {
			this.#session.stop();
			return;
		}
		this.#session.arm(`${base}${SESSION_PATH}`, seconds, readWarning(meta(this.#document, WARNING_META)));
	}

	/**
	 * The connection at `url` failed before it opened (#139): when the server refused it, as it refuses a page shown
	 * again from the browser's cache after a login or a logout, whose tokens are of the session that was, the page
	 * loads again, with tokens of its own, unless a page of the tab did so a minute ago. Else it keeps trying.
	 */
	async #refused(url: string): Promise<void> {
		this.#probe?.abort();
		const probe = new AbortController();
		this.#probe = probe;
		let status: number;
		try {
			const response = await this.#environment.fetch(url, {
				headers: { Accept: 'text/event-stream' },
				credentials: 'same-origin',
				signal: probe.signal
			});
			status = response.status;
		} catch {
			return;
		} finally {
			// What a connection that opened now would send is not read.
			probe.abort();
			if (this.#probe === probe) {
				this.#probe = null;
			}
		}
		if (status !== 403 || this.#stopped || this.#leaving) {
			return;
		}
		if (!mayLoadAgain(this.#environment.window)) {
			console.error('Bails: the server refused the connection for pushes, so the page gets none');
			return;
		}
		this.#leave();
		this.#environment.reload();
	}

	/**
	 * The application's base path (#199), as the page's meta gives it: empty for none; `null`, said once in the console,
	 * when the meta holds no base path, so the client sends nothing to its own paths.
	 */
	#base(): string | null {
		const base = basePathOf(this.#document);
		if (base === null && !this.#wrongBase) {
			this.#wrongBase = true;
			console.error(`Bails: the page's ${BASE_META} is not a base path, so the client sends nothing to its own paths`);
		}
		return base;
	}

	/** The header that tells the server the page's socket is open (#1118), which another server may hold. */
	#socketHeader(): Record<string, string> {
		return this.#push?.socketOpen ? { [SOCKET_HEADER]: '1' } : {};
	}

	/** The URL of the page's WebSocket (#14), when the application takes them and the page's scripts did not refuse. */
	#socketUrl(): string {
		const path = this.options.websocket ? meta(this.#document, SOCKET_META) : '';
		if (path === '') {
			return '';
		}
		const url = new URL(path, this.#environment.window.location.href);
		url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
		url.search = '';
		url.hash = '';
		return url.href;
	}

	/** Stops the client: what waits is dropped, what is on its way aborted, and the page is no longer busy. */
	#halt(): void {
		this.#stopped = true;
		this.#life.abort();
		this.#release();
		this.#push?.close();
		this.#session.stop();
		this.#probe?.abort();
		this.#probe = null;
		this.#queue = [];
		this.#current = null;
		const controller = this.#controller;
		this.#controller = null;
		controller?.abort();
		this.#busy.end();
		this.#indicators.end();
			this.#localVeils.end();
		this.#stopTimers();
	}

	/** The request whose files are on their way (#804), if one is. */
	#uploading(): Request | null {
		const current = this.#current;
		return isRequest(current) && current.uploading === true ? current : null;
	}

	/**
	 * Aborts the request whose files are on their way (#804), if one is: once its fetch gives up, its `failure`,
	 * `complete` and `done` run, and the requests that wait go on.
	 *
	 * @returns whether one was on its way
	 */
	#cancelUpload(): boolean {
		const request = this.#uploading();
		if (!request) {
			return false;
		}
		request.cancelled = true;
		this.#controller?.abort();
		return true;
	}

	/**
	 * Sends `request` beside the upload on its way (#804), out of the queue and without a veil: its `before`, its
	 * preconditions, its `beforeSend` and `after`, then its answer is applied, then its `success`, `complete` and
	 * `done`; a failure runs its `failure`, `complete` and `done`, and drops nothing. An answer that took the upload's
	 * form away aborts the upload.
	 */
	async #sendBeside(request: Request): Promise<void> {
		this.#moment('before', request);
		if (!this.#moment('precondition', request)) {
			this.#moment('done', request);
			return;
		}
		const state = meta(this.#document, STATE_FIELD);
		const token = meta(this.#document, TOKEN_FIELD);
		const body = bodyOf(this.#document, sentFields(request.attrs.ep), [state, token, this.#tabId()]);
		// The upload spent the render already: this call spends none and makes no version, so the upload's keeps all (#811).
		body.append(BESIDE_FIELD, '1');
		request.attrs.socket = false;
		this.#moment('beforeSend', request);
		const since = this.#editCount;
		const controller = new AbortController();
		const timeout = this.#timeout(request);
		const timer = timeout > 0 ? setTimeout(() => controller.abort(), timeout) : undefined;
		let status = 0;
		let answer: unknown;
		let fetching: Promise<Response>;
		try {
			fetching = this.#environment.fetch(request.url, {
				method: 'POST',
				headers: {
					[AJAX_HEADER]: '1',
					...this.#socketHeader(),
					'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8',
					Accept: 'application/json'
				},
				body: body.toString(),
				credentials: 'same-origin',
				signal: controller.signal
			});
		} catch (error) {
			fetching = Promise.reject(error);
		}
		this.#moment('after', request);
		try {
			const response = await fetching;
			status = response.status;
			if (status !== 200 || !isJson(response)) {
				throw new Error(`the answer is ${status}, not JSON`);
			}
			answer = await response.json();
			// The answer came in time: what it waits for has a timeout of its own.
			clearTimeout(timer);
			if (this.#stopped || this.#leaving) {
				return;
			}
			await this.#apply(answer, since, controller.signal, timeout);
			if (this.#stopped) {
				return;
			}
		} catch (error) {
			console.error(`Bails: the request beside the upload failed (${status})`, error);
			this.#moment('failure', request, error, status);
			this.#moment('complete', request, status);
			this.#moment('done', request);
			return;
		} finally {
			clearTimeout(timer);
		}
		this.#moment('success', request, answer, status);
		this.#moment('complete', request, status);
		this.#moment('done', request);
		const upload = this.#uploading();
		if (upload && !uploadShown(upload)) {
			this.#cancelUpload();
		}
	}

	/**
	 * `request` was aborted on its way (#804): its `failure` runs, with status 0, then its `complete` and `done`, and
	 * the requests that wait go on, with no error shown.
	 */
	#cancelled(request: Request, error: unknown): void {
		this.#current = null;
		this.#controller = null;
		this.#moment('failure', request, error, 0);
		this.#moment('complete', request, 0);
		this.#moment('done', request);
		this.#next();
	}

	/**
	 * The call of `request` failed: the requests that wait are dropped, its `failure` runs (#152), then the event
	 * `bails:error`, whose default goes to `errorPage`, the URL of the error's page (#1138), or shows the message without
	 * one, then its `complete` and `done`, then those of the calls dropped.
	 */
	#fail(request: Request, status: number, error: unknown, errorPage: unknown = null): void {
		console.error(`Bails: the request failed (${status})`, error);
		if (request.ticking) {
			request.ticking.failed = true;
		}
		const dropped = this.#queue;
		this.#queue = [];
		this.#current = null;
		this.#controller = null;
		this.#busy.stop();
		this.#moment('failure', request, error, status);
		const window = this.#environment.window;
		const event = new window.CustomEvent('bails:error', { detail: { status }, cancelable: true });
		const page = this.#document.dispatchEvent(event) ? this.#errorPage(errorPage) : null;
		if (page === null && !event.defaultPrevented) {
			this.#busy.showMessage(this.options.errorText);
		}
		this.#moment('complete', request, status);
		this.#moment('done', request);
		this.#drop(dropped, 'failure');
		if (page !== null && !this.#leaving && !this.#stopped) {
			this.#leave();
			this.#environment.assign(page);
		}
	}

	/** `url` when it is that of an error's page (#1138), under the application's own path; else `null`. */
	#errorPage(url: unknown): string | null {
		const base = this.#base();
		return typeof url === 'string' && base !== null && url.startsWith(`${base}${ERROR_PATH}?`) ? url : null;
	}

	/** Applies `answer`; `timeout` is how long the calls before its updates, and those after them, may take (#1604). */
	async #apply(
		answer: unknown,
		since: number,
		signal: AbortSignal,
		timeout = this.options.timeout,
		submitted = false,
		sent: Sent | null = null
	): Promise<void> {
		if (!isAnswer(answer)) {
			this.#leave();
			this.#environment.reload();
			return;
		}
		if (typeof answer.redirect === 'string') {
			if (isProtocolRelative(answer.redirect)) {
				console.error(
					`Bails: the answer sends the browser to "${answer.redirect}", another host's URL without a scheme, so the page stays`,
				);
				return;
			}
			// Only a page's URL, `http:` or `https:`, never one that runs a script or shows data in its place (#372).
			const target = webUrl(answer.redirect, this.#document.baseURI);
			if (target === null) {
				console.error(
					`Bails: the answer sends the browser to "${answer.redirect}", which is not the URL of a page, so the page stays`,
				);
				return;
			}
			// Another site gets no Referer, as with the `303` Bails answers without the client: the page's URL, with its
			// state token, stays here.
			if (target.origin !== this.#environment.window.location.origin) {
				sendNoReferrer(this.#document);
			}
			this.#leave();
			if (answer.close === true && closeWindow(this.#environment.window)) {
				return;
			}
			// To a URL that differs only in its fragment the browser scrolls and loads nothing, while after a `303` it loads
			// the page and goes to the place (#1385): so the page left takes its version's URL first, for the back button too.
			const { location, history } = this.#environment.window;
			const [there, here] = [target.href, location.href].map((url) => url.split('#', 1)[0]);
			if (target.href.includes('#') && there === here) {
				history.replaceState(history.state, '', withState(here, versionOf(meta(this.#document, STATE_FIELD))));
			}
			this.#environment.assign(answer.redirect);
			return;
		}
		if (answer.reload === true) {
			this.#leave();
			this.#environment.reload();
			return;
		}
		if (typeof answer.state === 'string') {
			setMeta(this.#document, STATE_FIELD, answer.state);
			keepVersion(this.#document, answer.state);
		}
		// A page that subscribes only now catches up from the mark of the answer; one that had a mark keeps it (#139).
		if (typeof answer.mark === 'string' && meta(this.#document, MARK_META) === '') {
			setMeta(this.#document, MARK_META, answer.mark);
		}
		if (typeof answer.url === 'string') {
			const history = this.#environment.window.history;
			history.replaceState(history.state, '', answer.url);
		} else if (typeof answer.base === 'string' && typeof answer.state === 'string') {
			// The token is long, so the answer holds it once, in its state, with the render's id after its last `~` (#999).
			const history = this.#environment.window.history;
			history.replaceState(history.state, '', withState(answer.base, versionOf(answer.state)));
		}
		await this.#head(list<HeadItem>(answer.head), signal);
		if (signal.aborted) {
			return;
		}
		// What the answer calls first sees the page as it was, the elements the updates replace still in it (#186).
		// An animation one of them starts ends before the updates, which wait for the promise it returned (#1604).
		if (!(await this.#calls(answer.prepend, timeout)) || signal.aborted) {
			return;
		}
		const focus = saveFocus(this.#document);
		if (typeof answer.page === 'string') {
			this.#page(answer.page, since, submitted, sent);
		}
		for (const update of list<Update>(answer.updates)) {
			this.#update(update, since, submitted, sent);
		}
		syncLabels(this.#document, answer.labels);
		restoreFocus(this.#document, focus);
		this.#remove(answer);
		if (typeof answer.focus === 'string') {
			(this.#document.getElementById(answer.focus) as HTMLElement | null)?.focus();
		}
		await this.#calls(answer.append, timeout);
	}

	/**
	 * Applies the answer of a lazy panel's load (#771): its head items, updates and calls; one that sends the browser
	 * elsewhere, or reloads the page, as any answer. Then the timers, subscriptions and panels of its content start.
	 */
	async #applyLazy(answer: Answer, since: number, signal: AbortSignal): Promise<void> {
		if (this.#stopped || this.#leaving) {
			return;
		}
		if (!isAnswer(answer) || typeof answer.redirect === 'string' || answer.reload === true) {
			await this.#apply(answer, since, signal);
			return;
		}
		await this.#head(list<HeadItem>(answer.head), signal);
		if (signal.aborted || this.#leaving) {
			return;
		}
		if (!(await this.#calls(answer.prepend, this.options.timeout)) || signal.aborted || this.#leaving) {
			return;
		}
		const focus = saveFocus(this.#document);
		for (const update of list<Update>(answer.updates)) {
			this.#update(update, since);
		}
		syncLabels(this.#document, answer.labels);
		restoreFocus(this.#document, focus);
		this.#remove(answer);
		if (!(await this.#calls(answer.append, this.options.timeout))) {
			return;
		}
		this.#subscribe();
		this.#syncTimers();
		this.topics.publish(Topic.LAZY_SUCCESS, answer);
	}

	/** Sends the event of a lazy panel whose content came (#1588), when a handler hears it, without the veil. */
	#contentLoaded(element: Element): void {
		const url = eventUrlOf(element, EVENT_ATTRIBUTE_PREFIX + CONTENT_LOADED_EVENT);
		if (url && !this.#stopped && !this.#leaving) {
			this.#take(requestOf(url, element, CONTENT_LOADED_EVENT, [], { quiet: true }));
		}
	}

	/**
	 * Adds the scripts and style sheets the page lacks to its head, as the page writes them, changes the content of its
	 * `<meta>` elements and swaps its named style sheets (#1606), and waits until each has loaded or failed to; at most
	 * the request's timeout, and no longer once the client stops.
	 */
	async #head(items: HeadItem[], signal: AbortSignal): Promise<void> {
		// The last of each key: while a named style sheet loads, the one it takes the place of is before it.
		const has = new Map<string, Element>();
		for (const element of this.#document.querySelectorAll(`[${HEAD_ATTRIBUTE}]`)) {
			has.set(element.getAttribute(HEAD_ATTRIBUTE) ?? '', element);
		}
		const loading: Array<Promise<void>> = [];
		for (const item of items) {
			const key = headKey(item);
			if (item?.kind === 'importmap') {
				// The page's modules have started, so its import map stays as it is (#1386).
				if (this.#document.querySelector('script[type=importmap]')?.textContent !== item.content) {
					console.error('Bails: an Ajax answer cannot add or change the import map of the page');
				}
				continue;
			}
			if (key === null) {
				continue;
			}
			// An element the page has keeps its attributes, as its integrity (#182), but for a <meta>'s content (#1606).
			const old = has.get(key);
			if (old && !changes(item, old)) {
				continue;
			}
			if (old && item.kind === 'meta') {
				old.setAttribute('content', item.content ?? '');
				continue;
			}
			const element = headElement(this.#document, item, key, this.#nonce);
			if (!element) {
				continue;
			}
			has.set(key, element);
			if (old) {
				loading.push(swapped(old, element, key, item.url ?? ''));
				continue;
			}
			if (item.kind === 'script' || item.kind === 'style') {
				loading.push(loaded(element, item.url ?? '', signal, this.#lost));
			}
			const parent = item.body === true ? this.#document.body : this.#document.head;
			(parent ?? this.#document.documentElement).append(element);
		}
		if (loading.length === 0) {
			return;
		}
		const timeout = this.options.timeout;
		let timer: ReturnType<typeof setTimeout> | undefined;
		const late = new Promise<void>((resolve) => {
			signal.addEventListener(
				'abort',
				() => {
					clearTimeout(timer);
					resolve();
				},
				{ once: true }
			);
			if (timeout > 0) {
				timer = setTimeout(() => {
					console.error('Bails: the scripts and style sheets of the answer did not load in time');
					resolve();
				}, timeout);
			}
		});
		await Promise.race([Promise.all(loading), late]);
		clearTimeout(timer);
	}

	/** The page goes away: the requests that wait are dropped, and their calls are done (#152). */
	#leave(): void {
		this.#leaving = true;
		const held = this.#release();
		this.#stopTimers();
		this.#push?.close();
		this.#session.stop();
		const dropped = this.#queue;
		this.#queue = [];
		this.#busy.showVeil();
		this.#drop(dropped, 'leave');
		this.#dropHeld(held);
	}

	#update(update: Update, since: number, submitted = false, sent: Sent | null = null): void {
		if (typeof update?.id !== 'string' || typeof update.html !== 'string') {
			return;
		}
		const target = this.#document.getElementById(update.id);
		if (!target) {
			this.#place(update);
			return;
		}
		const next = parse(update.html, update.id, this.#document, target.parentElement);
		if (next) {
			this.#become(target, next, update.id, replaces(next, meta(this.#document, REPLACE_META) === '1'), since, submitted, sent);
		}
	}

	/** Makes the page's body that of `html`, the whole page, with its title (#1611). */
	#page(html: string, since: number, submitted: boolean, sent: Sent | null): void {
		const page = parsePage(html, this.#document);
		if (page.title !== this.#document.title) {
			this.#document.title = page.title;
		}
		this.#become(this.#document.body, page.body, page.body.id, false, since, submitted, sent);
	}

	/** Makes `target` the element `next`, that of the update `id`: morphed, or replaced `whole`. */
	#become(target: Element, next: Element, id: string, whole: boolean, since: number, submitted: boolean, sent: Sent | null): void {
		const added: Element[] = [];
		morph(
			target,
			next,
			{
				removing: (element) => this.#publish(Topic.DOM_NODE_REMOVING, element),
				added: (element) => added.push(element),
				keeps: (control) => this.#keeps(control, since, submitted, sent),
				renamed: (control) => this.#renamed(id, next, control)
			},
			whole
		);
		for (const element of added) {
			if (element.isConnected) {
				this.#publish(Topic.DOM_NODE_ADDED, element);
			}
		}
	}

	/**
	 * Warns in development mode, whose markup carries `bails:path`, once per update's id, of a control matched by its
	 * place whose `name` changed: the rows around it need ids (#857).
	 */
	#renamed(id: string, next: Element, control: Element): void {
		if (!next.hasAttribute('bails:path') || this.#renamedWarned.has(id)) {
			return;
		}
		this.#renamedWarned.add(id);
		console.warn(`Bails: an update of #${id} matched by its place a field whose name changed, from "${control.getAttribute('name') ?? ''}"; give the rows around it ids`);
	}

	/** Takes the elements an answer removes out of the page (#1393); the answer's own focus, if the page has it, goes first. */
	#remove(answer: Answer): void {
		const focus = typeof answer.focus === 'string' ? this.#document.getElementById(answer.focus) : null;
		const removing = (element: Element): void => this.#publish(Topic.DOM_NODE_REMOVING, element);
		removeElements(this.#document, list<unknown>(answer.removals), removing, focus === null);
	}

	/** Puts the element of an update that the page lacks where the update says, if it says (#409). */
	#place(update: Update): void {
		const place = update.place;
		const into = typeof place?.into === 'string' ? this.#document.getElementById(place.into) : null;
		const next = into && parse(update.html, update.id, this.#document, into);
		if (!into || !next) {
			return;
		}
		const before = typeof place?.before === 'string' ? this.#document.getElementById(place.before) : null;
		into.insertBefore(next, before?.parentElement === into ? before : null);
		remember(next);
		this.#publish(Topic.DOM_NODE_ADDED, next);
	}

	/**
	 * A control keeps its value while the user types into it, but not against the answer of the request that sent its
	 * value (#859), or when they changed it after the request went; a password, which the server never writes back
	 * (#495), until the answer of a submit. A radio button keeps its checkedness when the user changed any button of
	 * its group (#858).
	 */
	#keeps(control: Element, since: number, submitted: boolean, sent: Sent | null): boolean {
		const input = control as HTMLInputElement;
		const answered = control === sent?.control && input.value === sent.value;
		const typing = control === this.#document.activeElement && !answered && isTyped(control);
		const secret = !submitted && control.localName === 'input' && input.type === 'password';
		const changed = (element: Element): boolean => (this.#edits.get(element) ?? 0) > since;
		const radio = control.localName === 'input' && input.type === 'radio';
		return typing || secret || changed(control) || (radio && groupOf(input).some(changed));
	}

	/**
	 * Makes the calls of the page's `<meta name="bails-calls">`, which the server kept for the next page the browser
	 * shows: in order, as an answer's.
	 */
	#pageCalls(): void {
		const content = meta(this.#document, CALLS_META);
		if (content === '') {
			return;
		}
		let calls: unknown;
		try {
			calls = JSON.parse(content);
		} catch (error) {
			console.error('Bails: the calls of the page are not JSON', error);
			return;
		}
		const life = this.#life.signal;
		const settled = this.#lost.settled();
		if (settled === null) {
			void this.#calls(calls, this.options.timeout);
			return;
		}
		// The functions they call are perhaps of scripts that were lost and load now (#1713).
		void settled.then(() => {
			if (!life.aborted) {
				void this.#calls(calls, this.options.timeout);
			}
		});
	}

	/**
	 * Makes `calls` in order, each once the promise the one before returned is settled (#1604). Together they wait at
	 * most `timeout` milliseconds, zero for no limit: those left are then made without a wait.
	 *
	 * @returns whether the client still runs
	 */
	async #calls(calls: unknown, timeout: number): Promise<boolean> {
		const life = this.#life.signal;
		const ended = new AbortController();
		let timer: ReturnType<typeof setTimeout> | undefined;
		let late: Promise<void> | undefined;
		let over = false;
		let waited = '';
		for (const call of list<Call>(calls)) {
			const done = this.#call(call);
			if (!done || over) {
				continue;
			}
			waited = call.name;
			late ??= new Promise((resolve) => {
				const stopped = (): void => {
					clearTimeout(timer);
					resolve();
				};
				life.addEventListener('abort', stopped, { once: true, signal: ended.signal });
				if (timeout > 0) {
					timer = setTimeout(() => {
						over = true;
						console.error(`Bails: the function "${waited}" did not end in time`);
						resolve();
					}, timeout);
				}
			});
			await Promise.race([done, late]);
			if (life.aborted) {
				return false;
			}
		}
		clearTimeout(timer);
		ended.abort();
		return !life.aborted;
	}

	/** Makes `call`; the promise its function returned, if it did, settles with it and never rejects. */
	#call(call: Call): Promise<void> | undefined {
		const name = call?.name;
		const fn = typeof name === 'string' ? this.#functions.get(name) : undefined;
		if (!fn) {
			console.error(`Bails: no function is registered as "${String(name)}"`);
			return undefined;
		}
		const failed = (error: unknown): void => console.error(`Bails: the function "${name}" failed`, error);
		try {
			const result = fn(...list<unknown>(call.args)) as PromiseLike<unknown> | null | undefined;
			if (typeof result?.then === 'function') {
				return Promise.resolve(result).then(() => undefined, failed);
			}
		} catch (error) {
			failed(error);
		}
		return undefined;
	}
}

/** Gives the labels of each control of `labels` the classes its state has now, and takes the others away (#1158). */
function syncLabels(document: Document, labels: Record<string, string> | undefined): void {
	if (typeof labels !== 'object' || labels === null) {
		return;
	}
	for (const label of document.querySelectorAll('label[for]')) {
		const control = label.getAttribute('for') ?? '';
		const classes = Object.hasOwn(labels, control) ? labels[control] : undefined;
		if (typeof classes !== 'string') {
			continue;
		}
		const now = classes.split(' ');
		for (const name of LABEL_CLASSES) {
			label.classList.toggle(name, now.includes(name));
		}
	}
}

/** What the browser tells of itself (#186), as the fields of the event `client-info`; what it does not tell is left out. */
function clientInfo(window: Window): Array<[string, string]> {
	const fields: Array<[string, string]> = [];
	try {
		const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
		if (typeof zone === 'string' && zone !== '') {
			fields.push([ClientInfoField.timeZone, zone]);
		}
	} catch {
		// A browser without the time zone's name sends its offset alone.
	}
	fields.push([ClientInfoField.utcOffset, String(-new Date().getTimezoneOffset())]);
	const navigator = window.navigator;
	const languages = navigator.languages?.length ? navigator.languages : [navigator.language];
	for (const language of languages.slice(0, CLIENT_INFO_LANGUAGES)) {
		if (language) {
			fields.push([ClientInfoField.language, language]);
		}
	}
	const sides = (width: number | undefined, height: number | undefined, names: [string, string]): void => {
		if (Number.isFinite(width) && Number.isFinite(height)) {
			fields.push([names[0], String(Math.round(width!))], [names[1], String(Math.round(height!))]);
		}
	};
	sides(window.screen?.width, window.screen?.height, [ClientInfoField.screenWidth, ClientInfoField.screenHeight]);
	sides(window.innerWidth, window.innerHeight, [ClientInfoField.windowWidth, ClientInfoField.windowHeight]);
	if (Number.isFinite(window.devicePixelRatio)) {
		fields.push([ClientInfoField.pixelRatio, String(window.devicePixelRatio)]);
	}
	if (typeof window.matchMedia === 'function') {
		fields.push(
			[ClientInfoField.dark, String(window.matchMedia('(prefers-color-scheme: dark)').matches)],
			[ClientInfoField.reducedMotion, String(window.matchMedia('(prefers-reduced-motion: reduce)').matches)]
		);
	}
	fields.push([ClientInfoField.touch, String((navigator.maxTouchPoints ?? 0) > 0)]);
	return fields;
}

/** The fields of `fields`, in order, a list's values under its name; refuses the client's own fields. */
function fieldsOf(fields: Fields | undefined): Array<[string, string]> {
	const sent: Array<[string, string]> = [];
	for (const [name, value] of Object.entries(fields ?? {})) {
		if (name === STATE_FIELD || name === TOKEN_FIELD) {
			throw new TypeError(`Bails: the field ${name} is the client's own`);
		}
		for (const item of Array.isArray(value) ? value : [value]) {
			if (item !== null && item !== undefined) {
				sent.push([name, String(item)]);
			}
		}
	}
	return sent;
}

function isRequest(item: Request | Pushed | null | undefined): item is Request {
	return item !== null && item !== undefined && !('push' in item);
}

/** Whether `item` marks the page busy while it waits or is on its way: a call without an indicator, quiet or nv. */
function marksBusy(item: Request | Pushed | null | undefined): item is Request {
	return isRequest(item) && !item.quiet && !item.indicated && item.attrs.nv !== true;
}

/** The value of the first field `name` of `request`. */
function fieldOf(request: Request, name: string): unknown {
	return request.attrs.ep.find((field) => field?.name === name)?.value;
}

/**
 * The request of the call of `event` from `source` to `url`, with `fields`, read when the event happened, and its
 * attributes (#152): `cause` is the browser's event that made it.
 */
function requestOf(
	url: string,
	source: Element,
	event: string,
	fields: Array<[string, string | File]>,
	more: { form?: HTMLFormElement; control?: Element; quiet?: boolean; cause?: Event } = {}
): Request {
	// The form's id, which the fields of `f` come from, takes the place of the attribute's `true`.
	const { ep = [], f: whole, ...call } = callOf(source, event);
	const attrs: Attributes = {
		u: url,
		e: event,
		c: source.id,
		...(more.form ? { f: more.form.id } : {}),
		ep: [...fields, ...ep].map(([name, value]) => ({ name, value })),
		element: source,
		...(more.cause ? { event: more.cause } : {}),
		...call
	};
	return {
		url,
		source,
		event,
		form: more.form ?? null,
		control: more.control ?? null,
		quiet: more.quiet === true,
		attrs,
		listeners: listenersOf(source)
	};
}

/**
 * The attributes of `element`'s calls of `event` (#186), from its `data-bails-ajax`, each of its type; none for an
 * element without them. One that is not JSON is logged.
 */
function callOf(element: Element, event: string): CallAttributes {
	const json = element.getAttribute(AJAX_ATTRIBUTE);
	if (!json) {
		return {};
	}
	let own: Record<string, unknown>;
	try {
		own = Object(Object(JSON.parse(json))[event]) as Record<string, unknown>;
	} catch (error) {
		console.error('Bails: the Ajax attributes of an element are not JSON', error);
		return {};
	}
	const call: CallAttributes = {};
	const { ch, tr, pd, sp, rt, sel, ep, dep, f, sr, i, nv, v, cu, bu } = own;
	if (typeof ch === 'string') {
		call.ch = ch;
	}
	if (typeof tr === 'object' && tr !== null && typeof (tr as Throttle).d === 'number') {
		const { id, d, p } = tr as Throttle;
		call.tr = { ...(typeof id === 'string' ? { id } : {}), d, p: p === true };
	}
	if (pd === true) {
		call.pd = true;
	}
	if (typeof sp === 'string') {
		call.sp = sp;
	}
	if (typeof rt === 'number') {
		call.rt = rt;
	}
	if (typeof sel === 'string') {
		call.sel = sel;
	}
	if (Array.isArray(ep)) {
		call.ep = ep.filter(
			(pair): pair is [string, string] =>
				Array.isArray(pair) && typeof pair[0] === 'string' && typeof pair[1] === 'string'
		);
	}
	if (Array.isArray(dep)) {
		call.dep = dep.filter((name): name is string => typeof name === 'string');
	}
	if (f === true || (typeof f === 'string' && f !== '')) {
		call.f = f;
	}
	if (sr === true) {
		call.sr = true;
	}
	if (typeof i === 'string') {
		call.i = i;
	}
	if (nv === true) {
		call.nv = true;
	}
	if (Array.isArray(v)) {
		call.v = v.filter((id): id is string => typeof id === 'string' && id !== '').slice(0, VEILS_LIMIT);
	}
	if (cu === true) {
		call.cu = true;
	}
	if (bu === true) {
		call.bu = true;
	}
	return call;
}

/** The name and the kind of the channel `ch` (#186): `queue` when it says none; no name for the page's queue. */
function channelOf(ch: unknown): [string, string] {
	if (typeof ch !== 'string' || ch === '') {
		return ['', 'queue'];
	}
	const at = ch.lastIndexOf('|');
	return at < 0 ? [ch, 'queue'] : [ch.slice(0, at), ch.slice(at + 1)];
}

/**
 * The child of `source` whose event it takes through its selector (#186): the closest element that matches it, from
 * `target` up, inside `source`; for an event that does not bubble, `target` alone. One that is no CSS selector matches
 * none, which is logged.
 */
function childOf(target: Element, source: Element, selector: string, bubbles: boolean): Element | null {
	try {
		const child = bubbles ? target.closest(selector) : target.matches(selector) ? target : null;
		return child && child !== source && source.contains(child) ? child : null;
	} catch (error) {
		console.error(`Bails: "${selector}" is no CSS selector`, error);
		return null;
	}
}

/** An event's name (#1632). */
const EVENT_NAME = /^[\w.:-]+$/;

/** The selector of the elements with `attribute`, an event's, whose name may hold a dot or a colon. */
function having(attribute: string): string {
	return `[${attribute.replace(/[.:]/g, '\\$&')}]`;
}

/** A key of `element` of its own, for the throttle of its events (#186). */
const KEYS = new WeakMap<Element, number>();
let lastKey = 0;
/**
 * The URL `element` sends the event of its `attribute` to: the attribute's, or, when it has no value, on an `<a>` whose
 * `href` is of the page's own origin, the event's URL that `href` holds, a link of the page with its key (#140). `null`
 * for none: the client leaves the event to the browser, which follows such a link without the client (#131).
 */
function eventUrlOf(element: Element, attribute: string): string | null {
	const url = element.getAttribute(attribute);
	if (url !== '' || element.localName !== 'a') {
		return url || null;
	}
	const href = element.getAttribute('href');
	return href && isSameOrigin(element.ownerDocument, href) ? linkEventUrl(href) : null;
}

/** Whether `url`, as `document` resolves it, is of the page's own origin. */
function isSameOrigin(document: Document, url: string): boolean {
	try {
		return new URL(url, document.baseURI).origin === document.location?.origin;
	} catch {
		return false;
	}
}

function keyOf(element: Element): number {
	let key = KEYS.get(element);
	if (key === undefined) {
		key = ++lastKey;
		KEYS.set(element, key);
	}
	return key;
}

/** The names of the Ajax call listeners `element` names (#152). */
function listenersOf(element: Element): string[] {
	return (element.getAttribute(CALL_LISTENERS_ATTRIBUTE) ?? '').split(/\s+/).filter((name) => name !== '');
}

/**
 * The fields of a call's `ep` it sends, in order: text, and files (#66). One without a name, or whose value is null or
 * undefined, sends nothing; one of the client's own names is left out, which is logged.
 */
function sentFields(ep: unknown): Array<[string, string | Blob]> {
	const sent: Array<[string, string | Blob]> = [];
	for (const field of list<Field>(ep)) {
		const name = field?.name;
		const value = field?.value;
		if (typeof name !== 'string' || value === null || value === undefined) {
			continue;
		}
		if (name === STATE_FIELD || name === TOKEN_FIELD) {
			console.error(`Bails: the field ${name} is the client's own, so the call does not send another`);
			continue;
		}
		sent.push([name, isBlob(value) ? value : String(value)]);
	}
	return sent;
}

/** Whether `value` is a file, or a blob, of whatever window. */
function isBlob(value: unknown): value is Blob {
	const kind = Object.prototype.toString.call(value);
	return kind === '[object File]' || kind === '[object Blob]';
}

/** The tokens of an element's subscriptions. */
function tokensOf(element: Element): string[] {
	return (element.getAttribute(PUSH_ATTRIBUTE) ?? '').split(/\s+/).filter((token) => token !== '');
}

function isElement(target: EventTarget | null): target is Element {
	return (target as Node | null)?.nodeType === 1;
}

function isForm(target: EventTarget | null): target is HTMLFormElement {
	return isElement(target) && target.localName === 'form';
}

/**
 * The element with the event's attribute that `target` sends `event` to: the closest one around it. A submit goes to
 * the one around the button that submitted the form, which may be a form inside it, rendered as a `<div>` (#142).
 */
function sourceOf(event: Event, target: Element, sends: string): Element | null {
	const submitter = event.type === 'submit' ? (event as SubmitEvent).submitter : null;
	const inner = submitter?.closest(sends);
	if (inner && target.contains(inner)) {
		return inner;
	}
	return target.closest(sends);
}

/** Whether `event` is the submit of a button that posts the page whole (#471), which the browser makes. */
function postsPage(event: Event): boolean {
	const submitter = event.type === 'submit' ? (event as SubmitEvent).submitter : null;
	return !!submitter?.hasAttribute(PAGE_SUBMIT_ATTRIBUTE);
}

/** The features a popup's attribute may hold: what `Popup` writes, and nothing else. */
const POPUP_FEATURES =
	/^popup(?:,(?:width|height|left|top)=-?\d{1,5}|,(?:location|menubar|resizable|scrollbars|status|toolbar))*$/;

/** The topics of a popup's closing: what `Popup` writes, and nothing else (#1395). */
const POPUP_TOPIC = /^[\w.:/-]{1,128}$/;

/** The milliseconds between two looks at whether a popup closed (#1395). */
const POPUP_INTERVAL = 250;

/** Whether a click opens its link elsewhere, as the browser does with a key or another button. */
function isModified(event: MouseEvent): boolean {
	return event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey;
}

/** Closes the window when a script opened it (#1395); whether it did. */
function closeWindow(window: Window): boolean {
	// Some browsers let a script close a tab of the user's too, while its history is short.
	if (!window.opener) {
		return false;
	}
	window.close();
	return window.closed;
}

/** Closes the popup window a clicked link with the attribute is in (#1395); the browser follows the link in any other. */
function closePopup(window: Window, event: MouseEvent): void {
	const link = isElement(event.target) ? event.target.closest(`a[href][${POPUP_CLOSE_ATTRIBUTE}]`) : null;
	if (link && !isModified(event) && !event.defaultPrevented && closeWindow(window)) {
		event.preventDefault();
	}
}

/**
 * Opens the page of a clicked link with the attribute of a popup in the window its `target` names, and brings that to the
 * front (#1143). The browser follows the link itself, to a tab, when its URL is of another origin, a key says where it
 * opens, or it blocked the popup.
 *
 * @returns the window, its name and the topic of its closing (#1395); `null` when none opened
 */
function openPopup(window: Window, event: MouseEvent): [Window, string, string | null] | null {
	const link = isElement(event.target) ? event.target.closest<HTMLAnchorElement>(`a[href][${POPUP_ATTRIBUTE}]`) : null;
	if (!link || isModified(event) || event.defaultPrevented) {
		return null;
	}
	const features = link.getAttribute(POPUP_ATTRIBUTE)!;
	if (!/^[A-Za-z0-9][\w-]*$/.test(link.target) || !POPUP_FEATURES.test(features) || !isSameOrigin(link.ownerDocument, link.href)) {
		return null;
	}
	const opened = window.open(link.href, link.target, features);
	if (!opened) {
		return null;
	}
	event.preventDefault();
	opened.focus();
	return [opened, link.target, link.getAttribute(POPUP_CLOSED_ATTRIBUTE)];
}

/** Whether the element submits its form. */
function isSubmitButton(element: Element): boolean {
	const tag = element.localName;
	if (tag === 'button') {
		return (element as HTMLButtonElement).type === 'submit';
	}
	return tag === 'input' && ['submit', 'image'].includes((element as HTMLInputElement).type);
}

function isLinkOrButton(element: Element): boolean {
	const tag = element.localName;
	if (tag === 'a' || tag === 'area' || tag === 'button') {
		return true;
	}
	return tag === 'input' && ['submit', 'button', 'image', 'reset'].includes((element as HTMLInputElement).type);
}

function isNamedControl(target: EventTarget | null): target is Element {
	if (!isElement(target) || !['input', 'select', 'textarea'].includes(target.localName)) {
		return false;
	}
	return (target as HTMLInputElement).name !== '';
}

/** Whether the user types the control's value, so that its caret matters. */
/** The focused field whose value a request sent, which its answer may write while the field still holds it (#859). */
interface Sent {
	control: Element;
	value: string;
}

function sentControl(document: Document, fields: Array<[string, string | Blob]>): Sent | null {
	const control = document.activeElement;
	if (!control || !isTyped(control)) {
		return null;
	}
	const { name, value } = control as HTMLInputElement;
	return name !== '' && fields.some(([key, sent]) => key === name && sent === value) ? { control, value } : null;
}

function isTyped(control: Element): boolean {
	return (
		control.localName === 'textarea' ||
		(control.localName === 'input' && !NOT_TYPED.has((control as HTMLInputElement).type))
	);
}

/**
 * A form's fields as the browser would send them, the files its file inputs hold among them (#66), and the button that
 * submitted it. A file input that holds no file sends nothing. The hidden inputs of the page's tokens, which the form
 * holds for a post without the client (#131), are left out: the client sends its own, from the page's meta elements,
 * which an answer keeps up to date.
 */
function formFields(form: HTMLFormElement, submitter: HTMLElement | null): Array<[string, string | File]> {
	const fields: Array<[string, string | File]> = [];
	const window = form.ownerDocument.defaultView;
	const data = window ? new window.FormData(form) : new FormData(form);
	for (const [name, value] of data) {
		if (name === STATE_FIELD || name === TOKEN_FIELD) {
			continue;
		}
		if (typeof value === 'string') {
			fields.push([name, value]);
		} else if (value.name !== '' || value.size > 0) {
			fields.push([name, value]);
		}
	}
	const button = submitter as HTMLButtonElement | null;
	if (button?.name && !button.disabled) {
		fields.push([button.name, button.value]);
	}
	return fields;
}

/** The fields of the controls inside `element`, itself among them, as a form would send them, but its files (#1595). */
function elementFields(element: Element): Array<[string, string]> {
	const fields: Array<[string, string]> = [];
	for (const control of [element, ...element.querySelectorAll('input, select, textarea')]) {
		if (!isNamedControl(control) || control.matches(':disabled') || control.closest('datalist')) {
			continue;
		}
		const { name, type, value, checked } = control as HTMLInputElement;
		if (name === STATE_FIELD || name === TOKEN_FIELD) {
			continue;
		}
		if (control.localName === 'select') {
			for (const option of (control as HTMLSelectElement).selectedOptions) {
				if (!option.matches(':disabled')) {
					fields.push([name, option.value]);
				}
			}
		} else if (type === 'checkbox' || type === 'radio' ? checked : type !== 'file' && !isLinkOrButton(control)) {
			fields.push([name, value]);
		}
	}
	return fields;
}

/** A control's name and value, as a form would send them. */
function controlFields(control: Element): Array<[string, string]> {
	const name = (control as HTMLInputElement).name;
	if (control.localName === 'select') {
		return Array.from((control as HTMLSelectElement).selectedOptions, (option) => [name, option.value]);
	}
	const input = control as HTMLInputElement;
	if (control.localName === 'input' && (input.type === 'checkbox' || input.type === 'radio')) {
		// The boxes of a group share its name: every one that is checked goes, as with a submit (#211).
		return groupOf(input)
			.filter((box) => box.checked)
			.map((box) => [name, box.value]);
	}
	return [[name, input.value]];
}

/**
 * The enabled check boxes or radio buttons of `input`'s name, in its form, or in its document when it is in none:
 * those of its group, or itself alone when it has no name.
 */
function groupOf(input: HTMLInputElement): HTMLInputElement[] {
	if (input.name === '') {
		return [input];
	}
	const all = input.form ? Array.from(input.form.elements) : Array.from(input.ownerDocument.querySelectorAll('input'));
	return all.filter(
		(other): other is HTMLInputElement =>
			other.localName === 'input' &&
			(other as HTMLInputElement).type === input.type &&
			(other as HTMLInputElement).name === input.name &&
			!(other as HTMLInputElement).disabled
	);
}

/** The types of a JSON block (#1386): data, never one the browser runs. */
const JSON_TYPE = /^((application|text)\/json|[a-z0-9+._-]+\/[a-z0-9+._-]*\+json)$/;

/**
 * The key of a head item, as the page writes it in `data-bails-head` (#182); `null` for an item the client does not
 * know.
 */
function headKey(item: HeadItem): string | null {
	const text = (value: unknown): value is string => typeof value === 'string' && value !== '';
	switch (item?.kind) {
		case 'style':
			if (text(item.url) && text(item.name)) {
				return `style ${item.name}`;
			}
			return text(item.url) ? item.url : null;
		case 'script':
			return text(item.url) ? item.url : null;
		case 'link':
			if (!text(item.url) || !text(item.rel)) {
				return null;
			}
			return text(item.hreflang) ? `${item.rel} ${item.url} ${item.hreflang}` : `${item.rel} ${item.url}`;
		case 'meta':
			if (text(item.name)) {
				return `name ${item.name}`;
			}
			return text(item.property) ? `property ${item.property}` : null;
		case 'json':
			return text(item.type) && JSON_TYPE.test(item.type) && text(item.name) ? `${item.type} ${item.name}` : null;
		case 'speculationrules':
			return text(item.name) ? `speculationrules ${item.name}` : null;
		default:
			return null;
	}
}

/**
 * The element of a head item, as the page writes it, with its key and the page's nonce (#183) on a script, a style
 * sheet or a preload link; `null` for a kind the client does not know, or a URL not of the web.
 */
function headElement(document: Document, item: HeadItem, key: string, nonce: string): HTMLElement | null {
	let element: HTMLElement;
	let fetches = true;
	if (item.kind === 'meta') {
		const meta = document.createElement('meta');
		if (typeof item.name === 'string') {
			meta.name = item.name;
		} else {
			meta.setAttribute('property', item.property ?? '');
		}
		meta.content = item.content ?? '';
		element = meta;
		fetches = false;
	} else if (item.kind === 'json' || item.kind === 'speculationrules') {
		const script = document.createElement('script');
		script.type = item.kind === 'json' ? (item.type ?? '') : item.kind;
		script.text = trustedData(document, item.content ?? '');
		element = script;
		fetches = item.kind !== 'json';
	} else {
		const url = item.url ?? '';
		if (!isWebUrl(document, url)) {
			console.error(`Bails: the head item ${url} is not of the web`);
			return null;
		}
		if (item.kind === 'script') {
			const script = document.createElement('script');
			if (item.classic !== true) {
				script.type = 'module';
			}
			// Added scripts run in the order they were added, as the page's own do, unless asked otherwise.
			script.async = item.async === true;
			script.defer = item.defer === true;
			script.src = trustedScriptUrl(document, url);
			element = script;
		} else if (item.kind === 'style' || item.kind === 'link') {
			const link = document.createElement('link');
			link.rel = item.kind === 'style' ? 'stylesheet' : (item.rel ?? '');
			link.href = url;
			if (typeof item.as === 'string') {
				link.setAttribute('as', item.as);
			}
			for (const name of ['hreflang', 'type', 'title', 'sizes'] as const) {
				const value = item[name];
				if (item.kind === 'link' && typeof value === 'string') {
					link.setAttribute(name, value);
				}
			}
			fetches = item.kind === 'style' || item.rel === 'preload' || item.rel === 'modulepreload';
			element = link;
		} else {
			return null;
		}
	}
	if (typeof item.media === 'string') {
		element.setAttribute('media', item.media);
	}
	if (typeof item.integrity === 'string') {
		element.setAttribute('integrity', item.integrity);
	}
	if (typeof item.crossorigin === 'string') {
		element.setAttribute('crossorigin', item.crossorigin);
	}
	element.setAttribute(HEAD_ATTRIBUTE, key);
	if (fetches && nonce !== '') {
		// Set as the browser keeps it, not as an attribute, which a style sheet's selectors could read.
		element.nonce = nonce;
	}
	return element;
}

/**
 * Whether `item` changes `old`, the page's element of its key (#1606): another content of a `<meta>` that is not Bails'
 * own, or another URL of a named style sheet; never one that is only for a page that lacks it.
 */
function changes(item: HeadItem, old: Element): boolean {
	if (item.keep === true) {
		return false;
	}
	if (item.kind === 'meta') {
		return !/^bails-/i.test(item.name ?? '') && old.localName === 'meta' && old.getAttribute('content') !== (item.content ?? '');
	}
	return item.kind === 'style' && typeof item.name === 'string' && item.name !== '' && old.getAttribute('href') !== item.url;
}

/**
 * Puts the style sheet `element` after `old`, the page's of its `key`, and takes those before it away once it has
 * loaded, so the page is never without style; one that fails to load goes instead (#1606). It settles with it. No
 * signal takes its listeners away: a page left with both would keep the old style.
 */
function swapped(old: Element, element: HTMLElement, key: string, url: string): Promise<void> {
	const done = loaded(element, url);
	element.addEventListener(
		'load',
		() => {
			// Another one took its place before it loaded.
			if (!element.isConnected) {
				return;
			}
			for (const other of element.ownerDocument.querySelectorAll(`link[${HEAD_ATTRIBUTE}]`)) {
				if (other === element) {
					break;
				}
				if (other.getAttribute(HEAD_ATTRIBUTE) === key) {
					other.remove();
					// One still loading has nothing to wait for.
					other.dispatchEvent(new Event('load'));
				}
			}
		},
		{ once: true }
	);
	element.addEventListener('error', () => element.remove(), { once: true });
	old.after(element);
	return done;
}

/** Settles once `element` has loaded, or failed to, which is logged; `signal` takes the listeners away. */
function loaded(element: HTMLElement, url: string, signal?: AbortSignal, lost?: LostScripts): Promise<void> {
	return new Promise((resolve) => {
		element.addEventListener('load', () => resolve(), { once: true, signal });
		element.addEventListener(
			'error',
			() => {
				// One the network lost is asked for again, which logs its failure itself (#1713).
				const again = lost?.again(element);
				if (again) {
					void again.then(() => resolve());
					return;
				}
				console.error(`Bails: ${url} did not load`);
				resolve();
			},
			{ once: true, signal }
		);
	});
}

/** Whether a page of the tab may load again for a refused connection, which it notes; not without storage (#139). */
function mayLoadAgain(window: Window): boolean {
	try {
		const storage = window.sessionStorage;
		const now = Date.now();
		const then = Number(storage.getItem(REFUSED_KEY));
		if (then > 0 && now - then < REFUSED_WAIT) {
			return false;
		}
		storage.setItem(REFUSED_KEY, String(now));
		return true;
	} catch {
		return false;
	}
}

/**
 * Whether a browser takes `url` for another host's URL without a scheme (#339): it starts with two of `/` and `\`, once
 * the tabs and line breaks a browser drops from a URL, and the controls and spaces before it, are left out, as
 * `//evil.example/` and `/\evil.example/`. The server never sends one: another site's URL is written whole, `https://…`.
 */
function isProtocolRelative(url: string): boolean {
	let start = '';
	for (const character of url) {
		if (character === '\t' || character === '\n' || character === '\r' || (start === '' && character <= ' ')) {
			continue;
		}
		start += character;
		if (start.length === 2) {
			break;
		}
	}
	return start === '//' || start === '/\\' || start === '\\/' || start === '\\\\';
}

/** `url` made whole against the page's, when it is of the page's origin; `null` otherwise. */
/** `url` resolved against `base`, when it is a page's URL, `http:` or `https:`; else `null`. */
function webUrl(url: string, base: string): URL | null {
	try {
		const whole = new URL(url, base);
		return whole.protocol === 'https:' || whole.protocol === 'http:' ? whole : null;
	} catch {
		return null;
	}
}

/**
 * Makes the page send no `Referer` from now on, as it leaves for another site (#372): a `<meta name="referrer">` in its
 * head, which browsers apply as soon as it is added. `no-referrer` is the only policy that never sends more than the
 * page's own did.
 */
function sendNoReferrer(document: Document): void {
	const meta = document.createElement('meta');
	meta.name = 'referrer';
	meta.content = 'no-referrer';
	document.head.append(meta);
}

function sameOrigin(window: Window, url: string): string | null {
	try {
		const whole = new URL(url, window.location.href);
		return whole.origin === window.location.origin ? whole.href : null;
	} catch {
		return null;
	}
}

function meta(document: Document, name: string): string {
	return document.querySelector(`meta[name="${name}"]`)?.getAttribute('content') ?? '';
}

/**
 * Keeps the links and forms that work without the client at the page's version `state` (#131), so the page is the one
 * the server renders for it: the `s` of the URL of each link with a key, which a new tab or a copied link opens, and
 * the forms' hidden `bails-state`.
 */
function keepVersion(document: Document, state: string): void {
	for (const input of document.querySelectorAll<HTMLInputElement>(`input[type="hidden"][name="${STATE_FIELD}"]`)) {
		input.value = state;
	}
	const link = new RegExp(`[?&]${EVENT_PARAM}=[^&#]*${LINK_KEY_SEPARATOR}`);
	const version = new RegExp(`([?&]${STATE_PARAM}=)[^&#]*`);
	for (const element of document.querySelectorAll(`a[href][${EVENT_ATTRIBUTE_PREFIX}click]`)) {
		const href = element.getAttribute('href')!;
		if (link.test(href) && version.test(href)) {
			element.setAttribute('href', href.replace(version, (_, start: string) => start + queryValue(state)));
		}
	}
}

/** The URL of a link to a component's resource whose state, last, is the client's to give (#1014). */
const RESOURCE_LINK = new RegExp(`[?&]${RESOURCE_PARAM}=[^&#]+&${STATE_PARAM}=[^&#]*(?:#|$)`);

/** The links {@link addState} gave the page's state. */
const STATED = new WeakSet<Element>();

/**
 * Gives the link around `target` the page's state, when it is a link with a key that the server wrote without it, as it
 * does a long one, which holds the state itself (#999): the browser is about to follow it, open it in a new tab or copy
 * it. One that has it since an earlier version gets the state the page has now. So does a link to a component's
 * resource, which names the version alone (#1014).
 */
function addState(target: Element): void {
	const link = target.closest<HTMLAnchorElement>('a[href]');
	const href = link?.getAttribute('href');
	if (!link || !href || !isSameOrigin(link.ownerDocument, href)) {
		return;
	}
	const version = new RegExp(`&${STATE_PARAM}=[^&#]*`);
	if (RESOURCE_LINK.test(href)) {
		const shown = versionOf(meta(link.ownerDocument, STATE_FIELD));
		if (shown !== '') {
			link.setAttribute('href', withState(href.replace(version, ''), shown));
		}
		return;
	}
	if (linkEventUrl(href) === null) {
		return;
	}
	if (!STATED.has(link) && new RegExp(`[?&]${STATE_PARAM}=`).test(href)) {
		return;
	}
	const state = meta(link.ownerDocument, STATE_FIELD);
	if (state !== '') {
		link.setAttribute('href', withState(href.replace(version, ''), state));
		STATED.add(link);
	}
}

/** The state token `state` without the render's id, after its last `~`. */
function versionOf(state: string): string {
	const end = state.lastIndexOf('~');
	return end < 0 ? state : state.slice(0, end);
}

/** `url` with the state token `state` as the last parameter of its query. */
function withState(url: string, state: string): string {
	const end = url.indexOf('#');
	const [start, hash] = end < 0 ? [url, ''] : [url.slice(0, end), url.slice(end)];
	return `${start}${start.includes('?') ? '&' : '?'}${STATE_PARAM}=${queryValue(state)}${hash}`;
}

/**
 * `text` as the server writes a value of its own query parameters: little percent-encoded, the bytes of controls, of
 * what is not ASCII, and of space, `"`, `#`, `%`, `&`, `+`, `<`, `=`, `>` and `` ` ``.
 */
function queryValue(text: string): string {
	let value = '';
	for (const byte of new TextEncoder().encode(text)) {
		const char = String.fromCharCode(byte);
		value +=
			byte < 0x20 || byte >= 0x7f || ' "#%&+<=>`'.includes(char)
				? `%${byte.toString(16).toUpperCase().padStart(2, '0')}`
				: char;
	}
	return value;
}

function setMeta(document: Document, name: string, content: string): void {
	let element = document.querySelector(`meta[name="${name}"]`);
	if (!element) {
		element = document.createElement('meta');
		element.setAttribute('name', name);
		(document.head ?? document.documentElement).append(element);
	}
	element.setAttribute('content', content);
}

/** The bars of `form` that show how much of its files went (#177). */
function progressBars(form: HTMLFormElement | null): HTMLProgressElement[] {
	if (!form) {
		return [];
	}
	return [...form.querySelectorAll(`[${UPLOAD_PROGRESS_ATTRIBUTE}]`)].filter(
		(element): element is HTMLProgressElement => element.localName === 'progress'
	);
}

/** Shows `bars`, which know nothing yet. */
function showBars(bars: HTMLProgressElement[]): void {
	for (const bar of bars) {
		bar.removeAttribute('value');
		bar.hidden = false;
	}
}

/** `bars` show that `loaded` bytes of `total` went; nothing yet while `total` is unknown. */
function fillBars(bars: HTMLProgressElement[], loaded: number, total: number): void {
	if (total <= 0) {
		return;
	}
	for (const bar of bars) {
		bar.max = total;
		bar.value = Math.min(loaded, total);
	}
}

/** Hides `bars` again, as the server wrote them. */
function hideBars(bars: HTMLProgressElement[]): void {
	for (const bar of bars) {
		bar.hidden = true;
		bar.removeAttribute('value');
	}
}

/**
 * The body of a call that sends `fields` after the page's `tokens`, its state, its token and its tab's id when it has
 * one, and the id of the focused element, when that has one (#1164). One with a file goes as multipart/form-data (#66), the tokens first, so the server knows where it comes from
 * before the files' bytes; the browser writes its Content-Type, with the boundary.
 */
function bodyOf(
	document: Document,
	fields: Array<[string, string | Blob]>,
	[state, token, tab]: [string, string, string]
): URLSearchParams | FormData {
	const files = fields.some(([, value]) => typeof value !== 'string');
	const window = document.defaultView;
	const body = files ? (window ? new window.FormData() : new FormData()) : new URLSearchParams();
	body.append(STATE_FIELD, state);
	body.append(TOKEN_FIELD, token);
	if (tab !== '') {
		body.append(TAB_FIELD, tab);
	}
	const focused = saveFocus(document)?.element.id ?? '';
	if (focused !== '' && focused.length <= FOCUS_ID_LIMIT) {
		body.append(FOCUS_FIELD, focused);
	}
	for (const [name, value] of fields) {
		if (body instanceof URLSearchParams) {
			body.append(name, value as string);
		} else {
			body.append(name, value);
		}
	}
	return body;
}

/** Whether the element of `request`, and its form, are still in the page. */
function uploadShown(request: Request): boolean {
	return request.source.isConnected && (request.form === null || request.form.isConnected);
}

/** Whether `request` sends a file. */
function hasFiles(request: Request): boolean {
	return request.attrs.ep.some((field) => isBlob(field.value));
}

function isJson(response: Response): boolean {
	const type = response.headers.get('Content-Type') ?? '';
	return type.split(';')[0].trim().toLowerCase() === 'application/json';
}

function isAnswer(answer: unknown): answer is Answer {
	return typeof answer === 'object' && answer !== null && (answer as Answer).v === PROTOCOL_VERSION;
}

function list<T>(value: unknown): T[] {
	return Array.isArray(value) ? (value as T[]) : [];
}

/** Whether a field that took another's place is of its kind, whose caret it can take. */
function ofKind(was: Element, now: Element): boolean {
	const type = (element: Element) => (element as HTMLInputElement).type;
	return was === now || (was.localName === now.localName && type(was) === type(now));
}

function saveFocus(document: Document): Focus | null {
	const element = document.activeElement;
	if (!element || element === document.body || element === document.documentElement) {
		return null;
	}
	const input = element as HTMLInputElement;
	let start: number | null = null;
	let end: number | null = null;
	try {
		start = typeof input.selectionStart === 'number' ? input.selectionStart : null;
		end = typeof input.selectionEnd === 'number' ? input.selectionEnd : null;
	} catch {
		// The control has no caret.
	}
	return { element, start, end };
}

/**
 * Gives the focus back to the element that had it, or to the one with its id that took its place, with its caret where
 * that is a field of the same kind (#852).
 */
function restoreFocus(document: Document, focus: Focus | null): void {
	if (!focus) {
		return;
	}
	const element = focus.element.isConnected
		? focus.element
		: focus.element.id
			? document.getElementById(focus.element.id)
			: null;
	if (!element) {
		return;
	}
	if (document.activeElement !== element) {
		(element as HTMLElement).focus({ preventScroll: true });
	}
	const caret = focus.start !== null && focus.end !== null && ofKind(focus.element, element);
	if (caret && document.activeElement === element) {
		const length = (element as HTMLInputElement).value.length;
		try {
			(element as HTMLInputElement).setSelectionRange(
				Math.min(focus.start as number, length),
				Math.min(focus.end as number, length)
			);
		} catch {
			// The control has no caret.
		}
	}
}
