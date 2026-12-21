/*
 * What puts another text into an editor from outside (#1218): the page, which writes into its text area and fires
 * `input` there, and the desktop, whose window closed with its changes dropped.
 */

/** The event of a window of the desktop closed with its changes dropped, its fields put back. */
const DISCARD_EVENT = 'antilia-desktop:discard';

/** Calls `write` once the page wrote into `area` a text other than `shown`, the one its editor last put there. */
export function onWritten(area: HTMLTextAreaElement, shown: () => string, write: () => void): void {
	area.addEventListener('input', () => {
		if (area.value !== shown()) {
			write();
		}
	});
}

/** Calls `restore` with each of `hosts` within a window whose changes the user dropped. */
export function onDiscard(hosts: () => Iterable<HTMLElement>, restore: (host: HTMLElement) => void): void {
	document.addEventListener(DISCARD_EVENT, (event) => {
		const window = event.target;
		if (window instanceof Element) {
			Array.from(hosts())
				.filter((host) => window.contains(host))
				.forEach(restore);
		}
	});
}
