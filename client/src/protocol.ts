/*
 * The Ajax protocol, version 1, as docs/ajax-protocol.md describes it: the names the client shares with the server
 * (bails::ajax) and the answer it applies.
 */

/** The version of the protocol, the `v` of every answer. */
export const PROTOCOL_VERSION = 1;

/** The request header that marks an Ajax request, with the value `1`. */
export const AJAX_HEADER = 'Bails-Ajax';

/** The header of an event sent by Ajax while the page's socket is open, with the value `1` (#1118). */
export const SOCKET_HEADER = 'Bails-Socket';

/** The prefix of the attributes that send events: `data-bails-on-click="<url>"`. */
export const EVENT_ATTRIBUTE_PREFIX = 'data-bails-on-';

/** The meta element, and the request's field, of the page's state token. */
export const STATE_FIELD = 'bails-state';

/** The meta element, and the request's field, of the session's request token. */
export const TOKEN_FIELD = 'bails-token';

/** The query parameter of the page's state token: `/counter?s=7f3a.4`. */
export const STATE_PARAM = 's';

/** The query parameter of a component's resource: `?r=<path>.<name>`. */
export const RESOURCE_PARAM = 'r';

/** The query parameter of an event: `?e=form:save.submit`, and in a link's URL with its key, `?e=more.click~<key>`. */
export const EVENT_PARAM = 'e';

/** What parts the event of a link's URL from its key (#131). */
export const LINK_KEY_SEPARATOR = '~';

/** The query parameter of the URL of an event in a form with limits of its own (#1584): the grant of what it may bring. */
export const LIMITS_PARAM = 'bails-limits';

/**
 * The URL of the event of a link with a key (#140): its `href`, `/counter?s=7f3a.4~<render>&e=more.click~<key>`,
 * without its `s` and with its `e` cut at the key's `~`, `/counter?e=more.click`, byte for byte the URL the server gives
 * the event, as `bails::ajax::link_event_url` makes it. The page's other query parameters stay as they are, in their
 * order. `null` when `href` has no query, no `e`, more than one, or one without a key.
 */
export function linkEventUrl(href: string): string | null {
	const at = href.indexOf('?');
	if (at < 0) {
		return null;
	}
	let url = href.slice(0, at);
	let first = true;
	let events = 0;
	for (const pair of href.slice(at + 1).split('&')) {
		const equals = pair.indexOf('=');
		const name = equals < 0 ? pair : pair.slice(0, equals);
		let kept = pair;
		if (name === STATE_PARAM) {
			continue;
		}
		if (name === EVENT_PARAM) {
			const key = pair.indexOf(LINK_KEY_SEPARATOR);
			if (key < 0) {
				return null;
			}
			kept = pair.slice(0, key);
			events += 1;
		}
		url += (first ? '?' : '&') + kept;
		first = false;
	}
	return events === 1 ? url : null;
}

/** The attribute of an element that names the Ajax call listeners of its calls, separated by spaces (#152). */
export const CALL_LISTENERS_ATTRIBUTE = 'data-bails-call-listeners';

/**
 * The attribute of an element whose Ajax calls have attributes (#186): JSON of an object that holds, under each event's
 * name, the {@link CallAttributes} of its calls that are not at the client's default.
 */
export const AJAX_ATTRIBUTE = 'data-bails-ajax';

/** The field of a call that holds the id of the child an element's child selector matched (#186). */
export const CHILD_FIELD = 'bails-child';

/** The field of the key of a `keydown`, `keyup` or `keypress` (#1857), its `KeyboardEvent.key`. */
export const KEY_FIELD = 'bails-key';

/** The field of the modifiers held with that key (#1857): `ctrl`, `shift`, `alt` and `meta`, separated by spaces. */
export const MODIFIERS_FIELD = 'bails-modifiers';

/**
 * The attribute of an element that names the events the client listens for besides those it always does (#1605),
 * separated by spaces: `data-bails-listens="toggle scroll"`. Without it a script fires the event.
 */
export const LISTENS_ATTRIBUTE = 'data-bails-listens';

/** The event a component's first timer sends (#186), from an element with its attribute and {@link TIMER_ATTRIBUTE}. */
export const TIMER_EVENT = 'timer';

/**
 * The attribute of an element whose component has timers (#186, #1442), separated by spaces: the interval of each, in
 * milliseconds, after its event and a colon from the second on, as `1000 timer-2:5000`.
 */
export const TIMER_ATTRIBUTE = 'data-bails-timer';

/** A timer of {@link TIMER_ATTRIBUTE}: its event, but for the first, and its interval. */
export const TIMER_TOKEN = /^(?:(timer-\d+):)?(\d+)$/;

/**
 * The event of an element whose component asks what the browser tells of itself (#186): sent once the page shows the
 * element, with the fields of {@link ClientInfoField}.
 */
export const CLIENT_INFO_EVENT = 'client-info';

/** The fields of the event `client-info` (#186), each what the browser tells of itself. */
export const ClientInfoField = {
	timeZone: 'time-zone',
	utcOffset: 'utc-offset',
	language: 'language',
	screenWidth: 'screen-width',
	screenHeight: 'screen-height',
	windowWidth: 'window-width',
	windowHeight: 'window-height',
	pixelRatio: 'pixel-ratio',
	dark: 'dark',
	reducedMotion: 'reduced-motion',
	touch: 'touch',
} as const;

/** The most languages the event `client-info` sends (#186), the first preferred first. */
export const CLIENT_INFO_LANGUAGES = 8;

/** The shortest interval of a timer (#186), in milliseconds: the client starts none shorter. */
export const SHORTEST_TIMER_INTERVAL = 100;

/** The most bytes of a value of a call's parameter that a function of the page's script gives (#186). */
export const PARAM_VALUE_LIMIT = 4096;

/** The most values the functions of the page's script add to one call (#186). */
export const DYNAMIC_PARAMS_LIMIT = 32;

/**
 * Whether `name` is the client's own, no name for a parameter (#186): one that starts with `bails-`, one of the URL's and
 * the socket's, or one that holds the `~` of a file field's grant.
 */
export function isReservedParam(name: string): boolean {
	return name.startsWith('bails-') || ['e', 's', 'k', 'r', 't', 'c'].includes(name) || name.includes(LINK_KEY_SEPARATOR);
}

/** How the client holds an element's events before it sends them (#186). */
export interface Throttle {
	/** The id the events are held under; absent for the element and its event. */
	id?: string;
	/** The milliseconds an event is held. */
	d: number;
	/** Whether each event starts the delay again: a debounce. */
	p?: boolean;
}

/** The attributes of an element's Ajax calls of one event (#186), with the short names of a call's `attrs`. */
export interface CallAttributes {
	/** The channel, `<name>|<queue|drop|active>`; absent for the page's queue, in order. */
	ch?: string;
	/** The throttle; absent to send each event at once. */
	tr?: Throttle;
	/** Whether the client prevents the browser's default action of the event. */
	pd?: boolean;
	/** How far the event goes: `bubble`, `stop` or `stop-immediate`; absent for the closest element's call alone. */
	sp?: string;
	/** The milliseconds after which the call, with no answer, is an error, in place of the option; 0 for none. */
	rt?: number;
	/** The CSS selector of the children whose events the element takes. */
	sel?: string;
	/** The parameters the calls send after the event's fields, each a name and a value. */
	ep?: Array<[string, string]>;
	/** The names of the functions registered with `Bails.parameters` whose parameters the calls send. */
	dep?: string[];
	/**
	 * Whether the calls send the fields of the form the element is in, or is, but its files (#186); or the id of the
	 * form they submit, whose files they send too (#1154).
	 */
	f?: boolean | string;
	/** Whether the calls send the fields of the controls inside the element, but their files (#1595). */
	sr?: boolean;
	/** The id of the element, `hidden` meanwhile, that shows the calls wait or are on their way, in place of the veil. */
	i?: string;
	/** Whether the calls neither mark the page busy nor show a veil, the page's or a region's (#487). */
	nv?: boolean;
	/** The ids of the elements the calls veil in place of the page (#784), at most {@link VEILS_LIMIT}. */
	v?: string[];
	/** Whether a call aborts the form's upload on its way, then goes first (#804). */
	cu?: boolean;
	/** Whether a call goes beside a form's upload on its way, without waiting or a veil (#804). */
	bu?: boolean;
}

/** The most elements a call veils by id (#784). */
export const VEILS_LIMIT = 16;

/**
 * The attribute of a form's `<progress>` elements that show how much of the files of its Ajax submit went (#177): the
 * client shows them while the files go, and hides them again.
 */
export const UPLOAD_PROGRESS_ATTRIBUTE = 'data-bails-upload-progress';

/** The meta element of the calls a page makes once it has loaded, as JSON: those kept for the next page shown. */
export const CALLS_META = 'bails-calls';

/**
 * The meta element of the page instance's public id (#180), the same over its versions, which the tab keeps among its
 * own; a page whose duplicates stay has none.
 */
export const PAGE_META = 'bails-page';

/** The meta element of where the page goes when a second tab shows it (#180): a URL of the page's own origin. */
export const AWAY_META = 'bails-away';

/** The meta element, with the content `1`, of a page a second tab gets a copy of (#318), asked for at {@link AWAY_META}. */
export const FORK_META = 'bails-fork';

/** The field, with the value `1`, of the request for a copy of the page (#318). */
export const FORK_FIELD = 'bails-fork';

/**
 * The meta element of the page's veil (#462): the milliseconds before it shows while a request waits, or `none` for a
 * page that shows none; without it, the `veilDelay` option.
 */
export const VEIL_META = 'bails-veil';

/** The meta element, with the content `1`, of a page whose events bring the tab's id, in {@link TAB_FIELD} (#576). */
export const TAB_STATE_META = 'bails-tab-state';

/** The field of an event that holds the id of the tab it comes from (#576), the one the tab's storage keeps (#180). */
export const TAB_FIELD = 'bails-tab';

/** The field of a call that holds the id of the element that has the focus as it goes (#1164); none when that has no id. */
export const FOCUS_FIELD = 'bails-focus';

/** The most characters of an id sent in {@link FOCUS_FIELD}: a longer one is not sent. */
export const FOCUS_ID_LIMIT = 1024;

/** The field, with the value `1`, of a call sent beside an upload on its way (#811): it spends no render, makes no version. */
export const BESIDE_FIELD = 'bails-beside';

/** The field, with the value `1`, of an event sent as the page is left (#1219): it spends no render and saves the page's version in place. */
export const LEAVING_FIELD = 'bails-leaving';

/** The field of such an event that holds its random id (#1704), which {@link LEAVING_COOKIE} names until it is answered. */
export const LEAVING_ID_FIELD = 'bails-leaving-id';

/**
 * The cookie that names the events sent as the page is left that no answer came for yet (#1704), their ids with a `.`
 * between them: the page, asked for again, brings it, and the server waits for those it has not got.
 */
export const LEAVING_COOKIE = 'bails-leaving';

/** How long that cookie lasts, in seconds: a page asked for again right after. */
export const LEAVING_COOKIE_AGE = 10;

/** The most ids it names, the newest. */
export const LEAVING_COOKIE_IDS = 16;

/** The most bytes the browser lets the requests that outlive a page hold together, with room for their headers. */
export const LEAVING_LIMIT = 60_000;

/**
 * The attribute of a form that says what becomes of a submit made while another of it waits or is on its way (#1043):
 * `refuse`, the server is sent it and tells the user, or `run`, it runs too. Without it, the client drops it.
 */
export const SENT_TWICE_ATTRIBUTE = 'data-bails-sent-twice';

/** The field, with the value `1`, of a submit the form refuses as sent twice (#1043). */
export const SENT_TWICE_FIELD = 'bails-sent-twice';

/** The attribute of a form's button whose submit the client leaves to the browser, which posts the page whole (#471). */
export const PAGE_SUBMIT_ATTRIBUTE = 'data-bails-page-submit';

/** The attribute of an `<a>` that opens a popup window, with the window's features (#1143). */
export const POPUP_ATTRIBUTE = 'data-bails-popup';

/** The attribute of an `<a>` that opens a popup window, with the topic to publish once the window closed (#1395). */
export const POPUP_CLOSED_ATTRIBUTE = 'data-bails-popup-closed';

/** The attribute of an `<a>` that closes the popup window it is in (#1395). */
export const POPUP_CLOSE_ATTRIBUTE = 'data-bails-popup-close';

/**
 * The attribute of the control of an open editable label (#1133), which sends {@link SAVE_EVENT} with its value once it
 * is left or Enter is pressed, and {@link CANCEL_EVENT} at Escape.
 */
export const EDITOR_ATTRIBUTE = 'data-bails-editor';

/** The event with the value of an editable label's editor (#1133). */
export const SAVE_EVENT = 'save';

/** The event that closes an editable label without taking its editor's value (#1133). */
export const CANCEL_EVENT = 'cancel';

/** The attribute of an element whose content a component draws itself: `data-bails-widget="<version>"`. */
export const WIDGET_ATTRIBUTE = 'data-bails-widget';

/**
 * The event of an element with {@link WIDGET_ATTRIBUTE} that an update leaves alone, as its version stays the same: its
 * detail is the element the update brings, whose attributes the widget may read. It bubbles.
 */
export const WIDGET_KEPT_EVENT = 'bails:widget-kept';

/**
 * The attribute of an element that an update replaces whole, `1`, or morphs, `0`, whatever the page's
 * {@link REPLACE_META} says (#852).
 */
export const REPLACE_ATTRIBUTE = 'data-bails-replace';

/** The meta element, with the content `1`, of a page whose updates replace their elements whole (#852). */
export const REPLACE_META = 'bails-replace';

/** The attribute of the page's head items (#60, #182), with each item's key: `data-bails-head="<key>"`. */
export const HEAD_ATTRIBUTE = 'data-bails-head';

/**
 * A head item of an answer (#60, #182): a script, an ES module unless `classic`, a style sheet, a `<link>` or a
 * `<meta>`. Its key is the URL of a script or a style sheet, `style <name>` for a named one, `<rel> <url>` for a link,
 * with ` <hreflang>` after it when it has one, `name <name>` or `property <property>` for a `<meta>`.
 */
export interface HeadItem {
	kind: 'script' | 'style' | 'link' | 'meta' | 'json' | 'importmap' | 'speculationrules';
	url?: string;
	rel?: string;
	as?: string;
	name?: string;
	property?: string;
	content?: string;
	classic?: boolean;
	defer?: boolean;
	async?: boolean;
	media?: string;
	/** A link's: the language, the content type, the name and the sizes of what it leads to (#1137). */
	hreflang?: string;
	type?: string;
	title?: string;
	sizes?: string;
	integrity?: string;
	crossorigin?: 'anonymous' | 'use-credentials';
	/** Added at the end of the `<body>`, not to the `<head>`. */
	body?: boolean;
	/** Only for a page that lacks its key: it changes none the page has (#1606). */
	keep?: boolean;
}

/** A component's new HTML. */
export interface Update {
	id: string;
	html: string;
	/** Where the element goes when the page has none with its id (#409). */
	place?: Place;
}

/** Where an update puts an element the page lacks: into the element `into`, before its child `before`, or at its end. */
export interface Place {
	into: string;
	before?: string;
}

/** A call of a function the page's scripts registered. */
export interface Call {
	name: string;
	args?: unknown[];
}

/** How the client fetches a download (#179). */
export type DownloadMode = 'blob' | 'frame' | 'new-window' | 'same-window';

/** A file an answer has the browser download without leaving the page (#179). */
export interface Download {
	/** Its one-time URL, `/_bails/download?t=<ticket>`, and `&k=<key>` for a frame or a window. */
	url: string;
	/** How the client fetches it: `blob` when absent. */
	mode?: DownloadMode;
	/** The markup id of the element whose component hears how it went. */
	id?: string;
	/** What names the cookie that tells how a download in a frame or a window went, after `DOWNLOAD_COOKIE_PREFIX`. */
	key?: string;
}

/** The classes a field's state gives its label (#1158). */
export const LABEL_CLASSES = ['bails-required', 'bails-invalid', 'bails-disabled'];

/** The answer to an Ajax request. */
export interface Answer {
	v: number;
	redirect?: string;
	/** Whether to close the window in place of going to `redirect`, when a script opened it (#1395). */
	close?: boolean;
	reload?: boolean;
	state?: string;
	url?: string;
	/** In place of `url`, the page's URL without its state token, when that is long: the client adds `state`'s (#999). */
	base?: string;
	/** The page's push mark (#139), which a page without one takes. */
	mark?: string;
	head?: HeadItem[];
	/** The functions to call before the updates are applied (#186), which wait for the promises they return (#1604). */
	prepend?: Call[];
	/** The whole page's HTML, whose body the page's becomes before the updates (#1611). */
	page?: string;
	updates?: Update[];
	/** The markup ids of the elements to take out of the page after the updates (#1393). */
	removals?: string[];
	/** The classes the labels of the controls in the updates have, of `LABEL_CLASSES`, by the control's id (#1158). */
	labels?: Record<string, string>;
	focus?: string;
	append?: Call[];
	/** The file to download once the calls are made (#179). */
	download?: Download;
}

/** The path of the error page of a failed request (#1138): `/_bails/error?e=<error>`, below `BASE_META`. */
export const ERROR_PATH = '/_bails/error';

/** The header of a failed answer that gives the URL of its error page (#1138). */
export const ERROR_PAGE_HEADER = 'bails-error-page';

/**
 * The path of a download's one-time URL (#179): `/_bails/download?t=<ticket>`, below the application's base path
 * (#199), `BASE_META`.
 */
export const DOWNLOAD_PATH = '/_bails/download';

/**
 * The prefix of the name of the cookie that tells how a download in a frame or a window went (#179):
 * `bails-download-<key>`, whose value is the status of its answer, and for a failure `:` and its text, percent-encoded.
 */
export const DOWNLOAD_COOKIE_PREFIX = 'bails-download-';

/** The event the element of the component that ordered a download sends once the file came (#179). */
export const DOWNLOADED_EVENT = 'downloaded';

/** The event the element of the component that ordered a download sends when it failed, with a status and a text. */
export const DOWNLOAD_FAILED_EVENT = 'download-failed';

/** The field of a `download-failed` event that holds the status of the download's answer, `0` for none. */
export const STATUS_FIELD = 'status';

/** The field of a `download-failed` event that holds the text of the failure. */
export const TEXT_FIELD = 'text';

/** The most bytes of a download's failure text. */
export const FAILURE_TEXT_LIMIT = 1024;

/** The path of the connection a page receives its pushes through, as server-sent events (#13), below the base path. */
export const PUSH_PATH = '/_bails/push';

/** The attribute of the placeholder of a hidden component, which sends nothing (#1607). */
export const PLACEHOLDER_ATTRIBUTE = 'data-bails-placeholder';

/** The attribute of an element subscribed to topics: `data-bails-push="<token> <token>"`, a token per topic. */
export const PUSH_ATTRIBUTE = 'data-bails-push';

/**
 * The attribute of the page's root element while its connection of pushes is open (#413), by server-sent events or a
 * WebSocket: what the page shows only without one, a style sheet hides with `[data-bails-connected]`.
 */
export const CONNECTED_ATTRIBUTE = 'data-bails-connected';

/** The event an element subscribed with a handler sends when a push fires one of its topics. */
export const PUSH_EVENT = 'push';

/** The field of a push event that names the topic fired. */
export const TOPIC_FIELD = 'topic';

/** The field of a push event that holds the data the push gave the topic, as JSON. */
export const DATA_FIELD = 'data';

/** The most push events of one element and topic that wait in the client's queue, each of its own data (#973). */
export const WAITING_PUSHES_LIMIT = 64;

/** The query parameter of the push connection that holds a subscription's token, whole or cut (#1013). */
export const TOKEN_PARAM = 't';

/** The query parameter of the push connection that holds the id of the last push the page got. */
export const LAST_PARAM = 'last';

/** The query parameter of the push connection that holds the page's push mark (#139), the content of its `MARK_META`. */
export const MARK_PARAM = 'mark';

/** The meta element whose content is the page's push mark (#139): where the server's pushes stood when it rendered. */
export const MARK_META = 'bails-push-mark';

/**
 * The meta element whose content is the session's idle timeout in seconds, when the application names a page for a
 * session that ended (#577).
 */
export const EXPIRY_META = 'bails-session-expiry';

/** The meta whose content is the session guard's warning (#793), as JSON. */
export const WARNING_META = 'bails-session-warning';

/**
 * The path a page asks, without renewing its session, how long it has left, or where to go once it ended (#577), below
 * the base path.
 */
export const SESSION_PATH = '/_bails/session';

/** The most tokens a push connection takes. */
export const MAX_PUSH_TOKENS = 64;

/**
 * The meta element whose content is the path of the page's WebSocket, when the application takes them (#14), with the
 * base path in front: `/_bails/socket`, or `/shop/_bails/socket`.
 */
export const SOCKET_META = 'bails-socket';

/**
 * The path that sets the cookies the answer to an event sent over a socket set, sealed in the field `c` (#14), below
 * the base path.
 */
export const COOKIE_PATH = '/_bails/cookie';

/** The field of a request to the cookie path that holds the sealed cookies. */
export const COOKIE_FIELD = 'c';

/**
 * The meta element whose content is the base path the application is served under (#199), `/shop`, written only when
 * it has one: the client's own paths, `PUSH_PATH`, `COOKIE_PATH` and `DOWNLOAD_PATH`, are below it.
 */
export const BASE_META = 'bails-base';

/** The most bytes of a base path. */
export const MAX_BASE_LENGTH = 256;

/**
 * The base path `content`, the content of the page's `BASE_META`, as the server checks it: empty for none, else `/`
 * and segments of ASCII letters, digits, `-` and `_`, apart by single `/`, with no `/` at its end, at most
 * `MAX_BASE_LENGTH` bytes, and not below `/_bails`, Bails' own. `null` when it is none of these: the client then sends
 * nothing to its own paths, rather than to another application's.
 */
export function basePath(content: string): string | null {
	if (content === '') {
		return '';
	}
	if (content.length > MAX_BASE_LENGTH || !/^(?:\/[A-Za-z0-9_-]+)+$/.test(content)) {
		return null;
	}
	return content === '/_bails' || content.startsWith('/_bails/') ? null : content;
}

/** The base path of the page `document` (#199), as {@link basePath} reads its `BASE_META`. */
export function basePathOf(document: Document): string | null {
	return basePath(document.querySelector(`meta[name="${BASE_META}"]`)?.getAttribute('content') ?? '');
}

/** A topic a push fires, with its data. */
export interface Fire {
	topic: string;
	data?: unknown;
}

/** What the server pushes: an answer without state and URL, messages for the page's scripts, and topics to fire. */
export interface Push extends Omit<Answer, 'state' | 'url' | 'base' | 'mark' | 'download'> {
	messages?: unknown[];
	fire?: Fire[];
	end?: boolean;
	/** The push tells that the page's session ended (#793). */
	sessionEnd?: boolean;
	/** The access rule refused the connection as it opened (#1882): the page loads again, once in a while at most. */
	refused?: boolean;
}
