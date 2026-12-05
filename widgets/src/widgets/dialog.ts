/*
 * The dialog: a panel of the page over the rest of it, with @antilia/core's ModalDialog. The element of
 * bails_widgets::Dialog holds the markup of Wicket's ModalDialog while the dialog is open; the server opens and closes
 * it, writing it again with its new state. When the user closes it in the browser, with Escape, the close button or a
 * click around it, it goes at once, and the element fires the event close, so the server's state follows.
 */

import { getHost } from '@antilia/core/host';
import { MODAL_CLASSES, ModalDialog, type ModalSize } from '@antilia/core/modal';

import { define, type Started } from '../mount.ts';

/** The event the element fires when the user closes the dialog, as bails_widgets::dialog::CLOSE_EVENT names it. */
export const CLOSE_EVENT = 'close';

/** The options of a dialog, as bails_widgets::dialog::DialogOptions writes them. */
export interface DialogSettings {
	/** Whether the dialog is open, its markup inside the element. */
	open: boolean;
	closeOnEscape?: boolean;
	closeOnClick?: boolean;
	trapFocus?: boolean;
	draggable?: boolean;
	foldable?: boolean;
	size?: ModalSize;
	width?: string;
	/** The title of the close buttons the template gives none: the widget text antilia-dialog-close. */
	closeLabel?: string;
}

/** The ids given to titles, in this page. */
let titles = 0;

/**
 * Names a dialog by its title, as Wicket's ModalDialog does, unless it has a name.
 *
 * @param dialog the element of the class modal-dialog
 */
function labelByTitle(dialog: HTMLElement): void {
	if (dialog.hasAttribute('aria-labelledby') || dialog.hasAttribute('aria-label')) {
		return;
	}
	const title = dialog.querySelector<HTMLElement>(`.${MODAL_CLASSES.title}`);
	if (!title) {
		return;
	}
	if (!title.id) {
		title.id = `antilia-dialog-title-${++titles}`;
	}
	dialog.setAttribute('aria-labelledby', title.id);
}

/**
 * Titles the close buttons of a dialog, not of one in it, that have no title, as Wicket's ModalContent does.
 *
 * @param dialog the element of the class modal-dialog
 * @param label the title
 */
function titleCloseButtons(dialog: HTMLElement, label: string): void {
	for (const close of dialog.querySelectorAll<HTMLElement>(`.${MODAL_CLASSES.close}`)) {
		if (close.closest(`.${MODAL_CLASSES.dialog}`) !== dialog || close.hasAttribute('title')) {
			continue;
		}
		close.title = label;
		if (!close.hasAttribute('aria-label')) {
			close.setAttribute('aria-label', label);
		}
	}
}

/**
 * Starts a dialog on its element, if it is open.
 *
 * @param element the element of the dialog
 * @param settings whether it is open, and how it behaves
 * @returns what stops it, gives the focus back and lets the dialogs below it have Escape
 */
export function startDialog(element: HTMLElement, settings: DialogSettings | null): Started | void {
	const { open, closeLabel, ...options } = settings ?? { open: false };
	if (!open) {
		return;
	}
	const overlay = element.querySelector<HTMLElement>(`:scope > .${MODAL_CLASSES.overlay}`);
	if (!overlay) {
		getHost().log.error('antilia: an open dialog has no overlay, .modal-dialog-overlay, in its element');
		return;
	}
	const dialog = overlay.querySelector<HTMLElement>(`:scope > .${MODAL_CLASSES.dialog}`);
	if (dialog) {
		labelByTitle(dialog);
		if (closeLabel) {
			titleCloseButtons(dialog, closeLabel);
		}
	}
	let closed = false;
	const modal = new ModalDialog(overlay, {
		...options,
		onClose: () => {
			if (closed) {
				return;
			}
			closed = true;
			overlay.hidden = true;
			modal.destroy();
			window.Bails?.fire(element, CLOSE_EVENT);
		}
	});
	// an update of the content, such as a form refused, brings parts the dialog takes in, its body's scroll bars
	const stopWatching = window.Bails?.onNodeAdded((added) => {
		if (!closed && overlay.contains(added)) {
			modal.refresh();
		}
	});
	return {
		destroy() {
			closed = true;
			stopWatching?.();
			modal.destroy();
		}
	};
}

define('dialog', startDialog);
