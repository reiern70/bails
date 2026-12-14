/*
 * The session guard's warning (#793): a modal dialog over the page with a count-down of the time the session has left
 * and a button that keeps it. It is built with the DOM, its texts set as text, and its look set through the CSSOM,
 * which a strict Content Security Policy allows; a page restyles it by its classes with !important.
 */

const WARNING_CLASS = 'bails-session-warning';
const COUNT_CLASS = 'bails-session-count';
const KEEP_CLASS = 'bails-session-keep';
const WARNING_TOP = '2147483647';

/** The longest text the warning shows, in characters. */
const MAX_WARNING_TEXT = 500;

/** What the page's meta tells of the warning. */
export interface WarningTexts {
	/** The seconds before the session's end the warning shows. */
	seconds: number;
	title: string;
	message: string;
	keep: string;
}

/** The warning of the page's meta `content`; `null` when it holds none, or none that reads. */
export function readWarning(content: string | null): WarningTexts | null {
	if (content === null || content === '') {
		return null;
	}
	let told: unknown;
	try {
		told = JSON.parse(content);
	} catch {
		return null;
	}
	if (told === null || typeof told !== 'object') {
		return null;
	}
	const { seconds, title, message, keep } = told as Record<string, unknown>;
	if (typeof seconds !== 'number' || !Number.isInteger(seconds) || seconds < 1) {
		return null;
	}
	const text = (value: unknown): string => (typeof value === 'string' ? value.slice(0, MAX_WARNING_TEXT) : '');
	return { seconds, title: text(title), message: text(message), keep: text(keep) };
}

/** `seconds` as minutes and seconds, `1:05`. */
export function warningClock(seconds: number): string {
	const left = Math.max(0, Math.floor(seconds));
	return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`;
}

/** The warning over the page, shown once at most. */
export class SessionWarning {
	readonly #document: Document;
	#dialog: HTMLDialogElement | null = null;
	#count: HTMLElement | null = null;
	#status: HTMLElement | null = null;
	#button: HTMLButtonElement | null = null;
	#timer: ReturnType<typeof setInterval> | null = null;
	#focused: Element | null = null;
	#end = 0;
	#told = -1;

	constructor(document: Document) {
		this.#document = document;
	}

	get shown(): boolean {
		return this.#dialog !== null;
	}

	/** Shows `texts` with a count-down from `seconds`; `keep` hears the button. */
	show(texts: WarningTexts, seconds: number, keep: () => void): void {
		if (this.#dialog !== null) {
			this.#start(seconds);
			return;
		}
		const document = this.#document;
		const dialog = document.createElement('dialog');
		dialog.className = WARNING_CLASS;
		dialog.setAttribute('role', 'alertdialog');
		dialog.setAttribute('aria-modal', 'true');
		const id = `${WARNING_CLASS}-${Math.random().toString(36).slice(2)}`;
		const title = document.createElement('h2');
		title.id = `${id}-title`;
		title.textContent = texts.title;
		const message = document.createElement('p');
		message.id = `${id}-message`;
		message.textContent = texts.message;
		dialog.setAttribute('aria-labelledby', title.id);
		dialog.setAttribute('aria-describedby', message.id);
		const count = document.createElement('p');
		count.className = COUNT_CLASS;
		count.setAttribute('role', 'timer');
		count.setAttribute('aria-hidden', 'true');
		const status = document.createElement('p');
		status.setAttribute('role', 'status');
		status.setAttribute('aria-live', 'polite');
		hideFromEye(status);
		const button = document.createElement('button');
		button.type = 'button';
		button.className = KEEP_CLASS;
		button.textContent = texts.keep;
		button.addEventListener('click', () => {
			button.disabled = true;
			keep();
		});
		dialog.append(title, message, count, status, button);
		// The warning stays until the session is kept or ends: Escape does not close it, and Tab stays on its button.
		dialog.addEventListener('cancel', (event) => event.preventDefault());
		dialog.addEventListener('keydown', (event) => {
			if (event.key === 'Tab') {
				event.preventDefault();
				button.focus();
			}
		});
		lookOfWarning(dialog, count, button);
		this.#focused = document.activeElement;
		document.body.append(dialog);
		if (typeof dialog.showModal === 'function') {
			try {
				dialog.showModal();
			} catch {
				dialog.setAttribute('open', '');
			}
		} else {
			dialog.setAttribute('open', '');
		}
		this.#dialog = dialog;
		this.#count = count;
		this.#status = status;
		this.#button = button;
		button.focus();
		this.#start(seconds);
	}

	/** The session could not be kept: the button may be pressed again. */
	failed(): void {
		if (this.#button !== null) {
			this.#button.disabled = false;
			this.#button.focus();
		}
	}

	hide(): void {
		if (this.#timer !== null) {
			clearInterval(this.#timer);
			this.#timer = null;
		}
		const dialog = this.#dialog;
		if (dialog === null) {
			return;
		}
		this.#dialog = null;
		this.#count = null;
		this.#status = null;
		this.#button = null;
		this.#told = -1;
		if (typeof dialog.close === 'function' && dialog.open) {
			try {
				dialog.close();
			} catch {
				// Removed below in any case.
			}
		}
		dialog.remove();
		const focused = this.#focused;
		this.#focused = null;
		if (focused instanceof HTMLElement && focused.isConnected) {
			focused.focus();
		}
	}

	#start(seconds: number): void {
		this.#end = Date.now() + seconds * 1_000;
		this.#tick();
		if (this.#timer === null) {
			this.#timer = setInterval(() => this.#tick(), 1_000);
		}
	}

	/** Shows the time left, and tells it to a screen reader when the warning shows, each half minute, and at ten seconds. */
	#tick(): void {
		const left = Math.max(0, Math.ceil((this.#end - Date.now()) / 1_000));
		if (this.#count !== null) {
			this.#count.textContent = warningClock(left);
		}
		const tell = this.#told < 0 || (left % 30 === 0 && left !== this.#told) || (left === 10 && this.#told !== 10);
		if (tell && this.#status !== null) {
			this.#status.textContent = warningClock(left);
			this.#told = left;
		}
		if (left === 0 && this.#timer !== null) {
			clearInterval(this.#timer);
			this.#timer = null;
		}
	}
}

function lookOfWarning(dialog: HTMLElement, count: HTMLElement, button: HTMLElement): void {
	const style = dialog.style;
	style.setProperty('color-scheme', 'light dark');
	style.setProperty('background', 'Canvas');
	style.setProperty('color', 'CanvasText');
	style.setProperty('border', '1px solid GrayText');
	style.setProperty('border-radius', '8px');
	style.setProperty('padding', '1.5em');
	style.setProperty('max-width', '28em');
	style.setProperty('font', '16px/1.4 system-ui, sans-serif');
	style.setProperty('z-index', WARNING_TOP);
	style.setProperty('box-shadow', '0 8px 32px rgba(0, 0, 0, 0.35)');
	count.style.setProperty('font-size', '2em');
	count.style.setProperty('font-variant-numeric', 'tabular-nums');
	count.style.setProperty('margin', '0.5em 0');
	button.style.setProperty('font', 'inherit');
	button.style.setProperty('padding', '0.5em 1.2em');
	button.style.setProperty('cursor', 'pointer');
}

/** Hides `element` from the eye, not from a screen reader. */
function hideFromEye(element: HTMLElement): void {
	const style = element.style;
	style.setProperty('position', 'absolute');
	style.setProperty('width', '1px');
	style.setProperty('height', '1px');
	style.setProperty('overflow', 'hidden');
	style.setProperty('clip', 'rect(0 0 0 0)');
	style.setProperty('white-space', 'nowrap');
	style.setProperty('margin', '-1px');
}
