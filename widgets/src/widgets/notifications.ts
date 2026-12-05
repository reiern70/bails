/*
 * The notifications: messages that come and go in a corner of the window, with @antilia/core's Notifications. The
 * element of bails_widgets::Notifications holds their stacks; it shows the page's feedback messages its options
 * give when it starts, and the handlers' notifications through antilia.notifications.show, a call of an Ajax answer
 * or of the next page the browser shows (EventContext::call_on_next_page).
 */

import { getHost } from '@antilia/core/host';
import {
	Notifications,
	type NotificationOptions,
	type NotificationPosition,
	type NotificationType
} from '@antilia/core/notifications';

import { define, register, type Started } from '../mount.ts';

/** A notification, as bails_widgets::Notification writes it. */
export interface Notification {
	/** The level: success, error, warning or info. */
	type: NotificationType;
	/** The title; the level's when left out. */
	title?: string;
	/** The text, shown as text, never as markup. */
	body: string;
	/** How long it stays, in milliseconds, 0 until the user closes it; the notifications' when left out. */
	timeout?: number;
}

/** The options of the notifications, as bails_widgets::NotificationsOptions writes them. */
export interface NotificationsSettings {
	position?: NotificationPosition;
	timeout?: number;
	errorTimeout?: number;
	max?: number;
	pauseOnHover?: boolean;
	closeLabel?: string;
	label?: string;
	/** The titles of the levels, for the notifications without one. */
	titles?: Partial<Record<string, string>>;
	/** The notifications to show at once: the page's feedback messages. */
	show?: Notification[];
}

/** The notifications started, the last one first: those a call shows in. */
const started: Shown[] = [];

/** Notifications started on an element, with the titles of their levels. */
class Shown implements Started {
	readonly notifications: Notifications;
	private readonly titles: Partial<Record<string, string>>;

	constructor(element: HTMLElement, settings: NotificationsSettings) {
		const { titles = {}, show = [], ...options } = settings;
		this.notifications = new Notifications(element, options);
		this.titles = titles;
		started.unshift(this);
		show.forEach((notification) => this.show(notification));
	}

	/** Shows a notification, as text, with its level's title when it has none of its own. */
	show(notification: Notification): void {
		const { type, title, body, timeout } = notification;
		const options: NotificationOptions = { type, title: title ?? this.titles[type], body: String(body), html: false };
		if (typeof timeout === 'number') {
			options.timeout = timeout;
		}
		this.notifications.show(options);
	}

	destroy(): void {
		const index = started.indexOf(this);
		if (index >= 0) {
			started.splice(index, 1);
		}
		this.notifications.destroy();
	}
}

/**
 * Starts the notifications on an element.
 *
 * @param element the element, which holds their stacks
 * @param settings where they go, how long they stay, their texts, and those to show at once
 * @returns what stops them
 */
export function startNotifications(element: HTMLElement, settings: NotificationsSettings | null): Shown {
	return new Shown(element, settings ?? {});
}

/**
 * Shows a notification in the notifications of the page, the last ones started if it has several; logs an error
 * when it has none.
 *
 * @param notification the notification
 */
export function showNotification(notification: Notification): void {
	const shown = started.find((candidate) => candidate.notifications.element.isConnected) ?? started[0];
	if (!shown) {
		getHost().log.error(
			'antilia.notifications.show: the page has no notifications to show it in, bails_widgets::Notifications'
		);
		return;
	}
	shown.show(notification);
}

define('notifications', startNotifications);
register('notifications', 'show', showNotification);
