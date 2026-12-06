/*
 * The notifications of antilia-widgets in the browser (#229): Bails' own module, with no code of Advanced Widgets.
 *
 * The server writes the notifications, in the markup Advanced Widgets' style sheet draws. Each host, the element of a
 * `Notifications` component, holds:
 *
 * - its live stack, `[data-antilia-notifications-live]`, which the server writes empty and the client's updates leave
 *   alone (`data-bails-widget`): the notifications the user sees are there, and stay while the page is updated;
 * - its incoming stack, `[data-antilia-notifications-incoming]`, with the notifications of the render that wrote it,
 *   which this module moves into the live stack as soon as it sees them, when the page loads or an update brings them;
 *   without JavaScript they stay there, where the user sees them too;
 * - a `<template data-antilia-notification="<level>">` for each level, the markup of a notification of that level in
 *   the page's language, from which this module shows those an answer's calls send (`antilia.notifications.show`).
 *
 * This module does what only the browser can: it closes a notification after its time, when the user closes it, by
 * its button or with Escape, and when a stack shows too many; it waits while the pointer is over a notification or the
 * focus is in it; and it moves the focus on when the notification that had it goes. It writes no markup of its own and
 * no text as markup: it moves the server's elements, clones its templates and sets texts with `textContent`.
 */

/** The attribute of a host, whose value is where its notifications stack: `top-right`, `bottom-center`. */
const HOST = 'data-antilia-notifications';

/** The attribute of a host's live stack. */
const LIVE = 'data-antilia-notifications-live';

/** The attribute of a host's incoming stack. */
const INCOMING = 'data-antilia-notifications-incoming';

/** The attribute of a host's template of a notification, whose value is its level. */
const TEMPLATE = 'data-antilia-notification';

/** The classes of the parts this module reads and sets, Advanced Widgets' own. */
const NOTIFICATION = 'antilia-notification';
const CLOSE = 'antilia-notification-close';
const TITLE = 'antilia-notification-title';
const BODY = 'antilia-notification-body';
const COUNTDOWN = 'antilia-notification-countdown';
const TIMED = 'antilia-notification-timed';
const PAUSED = 'antilia-notification-paused';
const LEAVING = 'antilia-notification-leaving';

/** The custom property the countdown's animation lasts. */
const DURATION = '--antilia-notification-timeout';

/** How long a notification takes to leave, its style sheet's animation, before it is taken out of the page. */
const LEAVE = 200;

/** The levels, each with a template; a call of another shows as information. */
const LEVELS = new Set(['success', 'info', 'warning', 'error']);

/** How many notifications a stack shows at most when its host does not say. */
const MAX = 5;

/** How many notifications of calls may wait to be shown at once; the oldest go first past that. */
const PENDING = 50;

/** The name of the function that shows a notification. */
const SHOW = 'antilia.notifications.show';

/** A notification on the page, and its countdown. */
interface Shown {
	element: HTMLElement;
	/** The milliseconds left before it closes; 0 for one that stays until the user closes it. */
	remaining: number;
	/** When its countdown last started. */
	started: number;
	timer: number | undefined;
	hovered: boolean;
	focused: boolean;
	closed: boolean;
}

/** A notification a call sends, as the server writes it: `{ type, title, body, timeout }`. */
interface Sent {
	level: string;
	title: string;
	body: string;
	timeout: number | undefined;
}

/** The notifications on the page, by their elements. */
const shown = new WeakMap<Element, Shown>();

/** The live stacks whose events this module listens for. */
const listened = new WeakSet<Element>();

/** The hosts, in the order this module first saw them: a call shows its notification in the last still on the page. */
let hosts: HTMLElement[] = [];

/** The notifications of calls not shown yet. */
let pending: Sent[] = [];

/** Whether showing them is planned. */
let flushing = false;

/** The number of the last notification made from a template, for its id. */
let made = 0;

/** The notification that `node` is, or is in. */
function notificationOf(node: EventTarget | null): HTMLElement | null {
	return node instanceof Element ? node.closest<HTMLElement>(`.${NOTIFICATION}`) : null;
}

/** The live stack of `host`. */
function liveOf(host: HTMLElement): HTMLElement | null {
	return host.querySelector<HTMLElement>(`:scope > [${LIVE}]`);
}

/** Whether the notifications of `host` stack at the bottom of the window, the newest last. */
function atBottom(host: HTMLElement): boolean {
	return (host.getAttribute(HOST) ?? '').startsWith('bottom');
}

/** How many notifications a stack of `host` shows at most. */
function maxOf(host: HTMLElement): number {
	const max = Number(host.dataset.max);
	return Number.isInteger(max) && max > 0 ? max : MAX;
}

/** Whether the countdowns of `host` wait while the pointer is over their notifications. */
function pausesOnHover(host: HTMLElement): boolean {
	return host.dataset.pauseOnHover !== 'false';
}

/** The host `element` is in. */
function hostOf(element: Element): HTMLElement | null {
	return element.closest<HTMLElement>(`[${HOST}]`);
}

/** Starts the hosts in `root`, and the one `root` is in: their new notifications go into their live stacks. */
function start(root: ParentNode): void {
	const found = new Set<HTMLElement>();
	if (root instanceof Element) {
		const around = hostOf(root);
		if (around) {
			found.add(around);
		}
	}
	root.querySelectorAll<HTMLElement>(`[${HOST}]`).forEach((host) => found.add(host));
	found.forEach((host) => {
		const live = liveOf(host);
		if (!live) {
			return;
		}
		if (!hosts.includes(host)) {
			hosts.push(host);
		}
		listen(live);
		const incoming = Array.from(host.querySelectorAll<HTMLElement>(`[${INCOMING}] > .${NOTIFICATION}`));
		place(host, live, incoming);
	});
}

/**
 * Puts `notifications`, in the order the server wrote them, the newest first at the top and last at the bottom, into
 * the live stack of `host`, and starts them.
 */
function place(host: HTMLElement, live: HTMLElement, notifications: HTMLElement[]): void {
	if (notifications.length === 0) {
		return;
	}
	if (atBottom(host)) {
		live.append(...notifications);
	} else {
		live.prepend(...notifications);
	}
	notifications.forEach((element) => begin(element, host));
	trim(host, live);
}

/** Starts the countdown of a notification put into a live stack, once. */
function begin(element: HTMLElement, host: HTMLElement): void {
	if (shown.has(element)) {
		return;
	}
	// In the live stack the button closes it here; its submit is for a page without JavaScript.
	element.querySelectorAll<HTMLButtonElement>(`button.${CLOSE}`).forEach((button) => {
		button.type = 'button';
	});
	const time = Number(element.dataset.timeout);
	const remaining = Number.isFinite(time) && time > 0 ? time : 0;
	const notification: Shown = {
		element,
		remaining,
		started: 0,
		timer: undefined,
		hovered: false,
		focused: element.contains(document.activeElement),
		closed: false
	};
	shown.set(element, notification);
	if (remaining > 0) {
		element.classList.add(TIMED);
		element.style.setProperty(DURATION, `${remaining}ms`);
		element.querySelector<HTMLElement>(`.${COUNTDOWN}`)?.removeAttribute('hidden');
	}
	run(notification, host);
}

/** The notifications of a live stack that are not leaving, from the oldest. */
function staying(host: HTMLElement, live: HTMLElement): HTMLElement[] {
	const all = Array.from(live.children).filter(
		(child): child is HTMLElement => child instanceof HTMLElement && shown.has(child) && !shown.get(child)?.closed
	);
	return atBottom(host) ? all : all.reverse();
}

/** Closes the oldest notifications of a live stack past its maximum. */
function trim(host: HTMLElement, live: HTMLElement): void {
	const all = staying(host, live);
	all.slice(0, Math.max(0, all.length - maxOf(host))).forEach((element) => {
		const notification = shown.get(element);
		if (notification) {
			close(notification);
		}
	});
}

/** Starts or goes on with the countdown of `notification`, unless it stays, is closed or waits. */
function run(notification: Shown, host: HTMLElement | null): void {
	const waits = notification.focused || (notification.hovered && host !== null && pausesOnHover(host));
	if (notification.closed || notification.remaining <= 0 || notification.timer !== undefined || waits) {
		return;
	}
	notification.element.classList.remove(PAUSED);
	notification.started = Date.now();
	notification.timer = window.setTimeout(() => close(notification), notification.remaining);
}

/** Stops the countdown of `notification` while the user is in it. */
function pause(notification: Shown, host: HTMLElement | null): void {
	const waits = notification.focused || (notification.hovered && host !== null && pausesOnHover(host));
	if (notification.timer === undefined || !waits) {
		return;
	}
	window.clearTimeout(notification.timer);
	notification.timer = undefined;
	notification.remaining = Math.max(0, notification.remaining - (Date.now() - notification.started));
	notification.element.classList.add(PAUSED);
}

/** Forgets the countdown of `notification`, which is closing or leaving the page. */
function stop(notification: Shown): void {
	notification.closed = true;
	if (notification.timer !== undefined) {
		window.clearTimeout(notification.timer);
		notification.timer = undefined;
	}
}

/**
 * Closes `notification`: it leaves with its animation and is then taken out of the page. When it had the focus, the
 * next notification's close button gets it, or the one before, or else the focus leaves it.
 */
function close(notification: Shown): void {
	if (notification.closed) {
		return;
	}
	stop(notification);
	const element = notification.element;
	const focused = element.contains(document.activeElement);
	element.classList.add(LEAVING);
	element.removeAttribute('role');
	if (focused) {
		focusAfter(element);
	}
	window.setTimeout(() => element.remove(), LEAVE);
}

/** Moves the focus from `element`, which leaves, to the close button of a notification next to it. */
function focusAfter(element: HTMLElement): void {
	const siblings = Array.from(element.parentElement?.children ?? []);
	const at = siblings.indexOf(element);
	const button = (sibling: Element) =>
		sibling.classList.contains(LEAVING) ? null : sibling.querySelector<HTMLElement>(`.${CLOSE}`);
	const next =
		siblings.slice(at + 1).map(button).find((found) => found !== null) ??
		siblings.slice(0, Math.max(0, at)).reverse().map(button).find((found) => found !== null);
	if (next) {
		next.focus();
	} else if (document.activeElement instanceof HTMLElement && element.contains(document.activeElement)) {
		document.activeElement.blur();
	}
}

/** Listens, once, for what the user does with the notifications of a live stack. */
function listen(live: HTMLElement): void {
	if (listened.has(live)) {
		return;
	}
	listened.add(live);
	const of = (event: Event) => {
		const element = notificationOf(event.target);
		const notification = element && live.contains(element) ? shown.get(element) : undefined;
		return notification && !notification.closed ? notification : undefined;
	};
	live.addEventListener('click', (event) => {
		const notification = of(event);
		if (notification && event.target instanceof Element && event.target.closest(`.${CLOSE}`)) {
			event.preventDefault();
			close(notification);
		}
	});
	live.addEventListener('keydown', (event) => {
		const notification = of(event);
		if (notification && event.key === 'Escape') {
			// Escape closes the notification the focus is in, and nothing around it, as a dialog.
			event.preventDefault();
			event.stopPropagation();
			close(notification);
		}
	});
	live.addEventListener('focusin', (event) => {
		const notification = of(event);
		if (notification) {
			notification.focused = true;
			pause(notification, hostOf(live));
		}
	});
	live.addEventListener('focusout', (event) => {
		const notification = of(event);
		if (notification && !notification.element.contains(event.relatedTarget as Node | null)) {
			notification.focused = false;
			run(notification, hostOf(live));
		}
	});
	live.addEventListener('pointerover', (event) => {
		const notification = of(event);
		if (notification && !notification.element.contains(event.relatedTarget as Node | null)) {
			notification.hovered = true;
			pause(notification, hostOf(live));
		}
	});
	live.addEventListener('pointerout', (event) => {
		const notification = of(event);
		if (notification && !notification.element.contains(event.relatedTarget as Node | null)) {
			notification.hovered = false;
			run(notification, hostOf(live));
		}
	});
}

/** Forgets the countdowns of the notifications in `element`, which an update takes out of the page. */
function removing(element: Element): void {
	const notifications = element.classList.contains(NOTIFICATION)
		? [element]
		: Array.from(element.querySelectorAll(`.${NOTIFICATION}`));
	notifications.forEach((node) => {
		const notification = shown.get(node);
		if (notification) {
			stop(notification);
		}
	});
	if (element.hasAttribute(HOST) || element.querySelector(`[${HOST}]`)) {
		hosts = hosts.filter((host) => !element.contains(host));
	}
}

/** The notification a call sends, read as data: `null` for one with neither a title nor a text. */
function read(sent: unknown): Sent | null {
	if (typeof sent !== 'object' || sent === null) {
		return null;
	}
	const { type, title, body, timeout } = sent as Record<string, unknown>;
	const text = (value: unknown) => (value === undefined || value === null ? '' : String(value));
	const notification: Sent = {
		level: typeof type === 'string' && LEVELS.has(type) ? type : 'info',
		title: text(title),
		body: text(body),
		timeout: typeof timeout === 'number' && Number.isFinite(timeout) && timeout >= 0 ? Math.round(timeout) : undefined
	};
	return notification.title === '' && notification.body === '' ? null : notification;
}

/** Shows the notification an answer's call sends, `{ type, title, body, timeout }`, with the others sent with it. */
function show(sent: unknown): void {
	const notification = read(sent);
	if (!notification) {
		return;
	}
	pending.push(notification);
	if (pending.length > PENDING) {
		pending = pending.slice(-PENDING);
	}
	if (!flushing) {
		flushing = true;
		queueMicrotask(flush);
	}
}

/** Shows the notifications of calls that wait, in the host shown last; those past its maximum would go at once. */
function flush(): void {
	flushing = false;
	const sent = pending;
	pending = [];
	hosts = hosts.filter((host) => host.isConnected);
	const host = hosts.at(-1);
	const live = host ? liveOf(host) : null;
	if (!host || !live) {
		console.error(`${SHOW}: the page has no notifications to show it in, antilia_widgets::Notifications`);
		return;
	}
	const elements = sent
		.slice(-maxOf(host))
		.map((notification) => fromTemplate(host, notification))
		.filter((element): element is HTMLElement => element !== null);
	// The newest goes on top at the top, last at the bottom.
	place(host, live, atBottom(host) ? elements : elements.reverse());
}

/** A notification made from the template of its level in `host`, with its texts and its time. */
function fromTemplate(host: HTMLElement, sent: Sent): HTMLElement | null {
	const template = host.querySelector<HTMLTemplateElement>(`:scope > template[${TEMPLATE}="${sent.level}"]`);
	const copy = template?.content.firstElementChild?.cloneNode(true);
	if (!(copy instanceof HTMLElement)) {
		console.error(`${SHOW}: the notifications have no template of the level ${sent.level}`);
		return null;
	}
	made += 1;
	copy.id = `${host.id || 'antilia-notifications'}~${made}`;
	const title = copy.querySelector<HTMLElement>(`.${TITLE}`);
	if (title) {
		if (sent.title !== '') {
			title.textContent = sent.title;
		}
		title.id = `${copy.id}-title`;
		copy.setAttribute('aria-labelledby', title.id);
	}
	const body = copy.querySelector<HTMLElement>(`.${BODY}`);
	if (sent.body === '') {
		body?.remove();
	} else if (body) {
		body.textContent = sent.body;
	}
	if (sent.timeout !== undefined) {
		copy.dataset.timeout = String(sent.timeout);
	}
	return copy;
}

// The client is loaded before the widgets' modules; a page without it still gets the countdowns of its notifications.
const client = window.Bails;
if (client) {
	client.register(SHOW, show);
	client.onNodeAdded(start);
	client.onNodeRemoving(removing);
}
start(document);
