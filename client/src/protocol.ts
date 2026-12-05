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
	head?: HeadItem[];
	updates?: Update[];
	focus?: string;
	calls?: Call[];
}
