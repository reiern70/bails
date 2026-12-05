/*
 * The Ajax protocol, version 1, as docs/ajax-protocol.md describes it: the names the client shares with the server
 * (bails::ajax) and the answer it applies.
 */

/** The version of the protocol, the `v` of every answer. */
export const PROTOCOL_VERSION = 1;

/** The request header that marks an Ajax request, with the value `1`. */
export const AJAX_HEADER = 'Bails-Ajax';

/** The prefix of the attributes that send events: `data-bails-on-click="<url>"`. */
export const EVENT_ATTRIBUTE_PREFIX = 'data-bails-on-';

/** The meta element, and the request's field, of the page's state token. */
export const STATE_FIELD = 'bails-state';

/** The meta element, and the request's field, of the session's request token. */
export const TOKEN_FIELD = 'bails-token';

/** The query parameter of the page's state token: `/counter?s=7f3a.4`. */
export const STATE_PARAM = 's';

/** The query parameter of an event: `?e=form:save.submit`, and in a link's URL with its key, `?e=more.click~<key>`. */
export const EVENT_PARAM = 'e';

/** What parts the event of a link's URL from its key (#131). */
export const LINK_KEY_SEPARATOR = '~';

/** The attribute of an element that names the Ajax call listeners of its calls, separated by spaces (#152). */
export const CALL_LISTENERS_ATTRIBUTE = 'data-bails-call-listeners';

/**
 * The attribute of a form's `<progress>` elements that show how much of the files of its Ajax submit went (#177): the
 * client shows them while the files go, and hides them again.
 */
export const UPLOAD_PROGRESS_ATTRIBUTE = 'data-bails-upload-progress';

/** The meta element of the calls a page makes once it has loaded, as JSON: those kept for the next page shown. */
export const CALLS_META = 'bails-calls';

/** The attribute of an element whose content a component draws itself: `data-bails-widget="<version>"`. */
export const WIDGET_ATTRIBUTE = 'data-bails-widget';

/** The attribute of the head's scripts and style sheets that components asked for: `data-bails-head="<url>"`. */
export const HEAD_ATTRIBUTE = 'data-bails-head';

/** A script (an ES module) or a style sheet the components an answer updates need; its key is its URL. */
export interface HeadItem {
	kind: 'script' | 'style';
	url: string;
}

/** A component's new HTML. */
export interface Update {
	id: string;
	html: string;
}

/** A call of a function the page's scripts registered. */
export interface Call {
	name: string;
	args?: unknown[];
}

/** The answer to an Ajax request. */
export interface Answer {
	v: number;
	redirect?: string;
	reload?: boolean;
	state?: string;
	url?: string;
	/** The page's push mark (#139), which a page without one takes. */
	mark?: string;
	head?: HeadItem[];
	updates?: Update[];
	focus?: string;
	calls?: Call[];
}

/** The path of the connection a page receives its pushes through, as server-sent events (#13). */
export const PUSH_PATH = '/_bails/push';

/** The attribute of an element subscribed to topics: `data-bails-push="<token> <token>"`, a token per topic. */
export const PUSH_ATTRIBUTE = 'data-bails-push';

/** The event an element subscribed with a handler sends when a push fires one of its topics. */
export const PUSH_EVENT = 'push';

/** The field of a push event that names the topic fired. */
export const TOPIC_FIELD = 'topic';

/** The field of a push event that holds the data the push gave the topic, as JSON. */
export const DATA_FIELD = 'data';

/** The query parameter of the push connection that holds a subscription's token. */
export const TOKEN_PARAM = 't';

/** The query parameter of the push connection that holds the id of the last push the page got. */
export const LAST_PARAM = 'last';

/** The query parameter of the push connection that holds the page's push mark (#139), the content of its `MARK_META`. */
export const MARK_PARAM = 'mark';

/** The meta element whose content is the page's push mark (#139): where the server's pushes stood when it rendered. */
export const MARK_META = 'bails-push-mark';

/** The most tokens a push connection takes. */
export const MAX_PUSH_TOKENS = 64;

/** The meta element whose content is the path of the page's WebSocket, when the application takes them (#14). */
export const SOCKET_META = 'bails-socket';

/** The path that sets the cookies the answer to an event sent over a socket set, sealed in the field `c` (#14). */
export const COOKIE_PATH = '/_bails/cookie';

/** The field of a request to the cookie path that holds the sealed cookies. */
export const COOKIE_FIELD = 'c';

/** A topic a push fires, with its data. */
export interface Fire {
	topic: string;
	data?: unknown;
}

/** What the server pushes: an answer without state and URL, messages for the page's scripts, and topics to fire. */
export interface Push extends Omit<Answer, 'state' | 'url' | 'mark'> {
	messages?: unknown[];
	fire?: Fire[];
	end?: boolean;
}
