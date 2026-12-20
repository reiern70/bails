/*
 * What makes the code editor and the rich text editor send their state, after how long, and the events of theirs the
 * page hears in the browser (#1220).
 */

/** The longest wait, in milliseconds. */
const LONGEST_WAIT = 3_600_000;

/** How long the editor waits after each before it sends, in milliseconds; `null` for not sending for it. */
export interface Sends {
	text: number | null;
	selection: number | null;
	scroll: number | null;
	/** Whether what the server has not heard goes as the page is left. */
	leave: boolean;
}

/** What the server says makes an editor send, `usual` the wait where it says nothing. */
export function sendsOf(value: unknown, usual: number): Sends {
	const raw = typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {};
	const wait = (given: unknown): number | null => {
		if (given === null) {
			return null;
		}
		return typeof given === 'number' && given >= 0 ? Math.min(given, LONGEST_WAIT) : usual;
	};
	return { text: wait(raw.text), selection: wait(raw.selection), scroll: wait(raw.scroll), leave: raw.leave !== false };
}

/** Fires the event `type` at an editor's element, which the page hears there or on what holds it. */
export function announce(host: HTMLElement, type: string, detail: Record<string, unknown> = {}): void {
	host.dispatchEvent(new CustomEvent(type, { bubbles: true, detail }));
}

/** Tells, as a text area does, that its text changed since the editor took the focus; `before` is the text then. */
export function tellChange(area: HTMLTextAreaElement, before: string | null): void {
	if (before !== null && area.value !== before) {
		area.dispatchEvent(new Event('change', { bubbles: true }));
	}
}
