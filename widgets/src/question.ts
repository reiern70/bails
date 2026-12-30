/*
 * The questions of antilia-widgets before an action (#1858), Bails' own module. A click on an element with
 * data-antilia-question goes nowhere until the user confirms it in a dialog of the browser's, made here from the texts
 * and the classes of the attribute, each as text alone; then the element is clicked again, for whatever its click does:
 * a link's event, a form's submit, a page's address. Escape, a click outside and the other button leave it undone, and
 * the browser gives the focus back.
 */

/** The attribute of an element that asks first: a {@link Question} as JSON. */
const QUESTION = 'data-antilia-question';

/** The parts of the dialog, those of the widget Dialog. */
type Part = 'theme' | 'overlay' | 'dialog' | 'content' | 'header' | 'title' | 'body' | 'footer' | 'confirm' | 'cancel' | 'label';

/** What an element asks: its texts, and the classes the look gives the parts of the dialog. */
interface Question {
	title: string;
	message: string;
	confirm: string;
	cancel: string;
	classes: Record<Part, string>;
}

/** The element whose click the user just confirmed, while it goes. */
let confirmed: Element | null = null;

/** The question asked now. */
let asked: HTMLDialogElement | null = null;

function questionOf(element: Element): Question | null {
	try {
		const question = JSON.parse(element.getAttribute(QUESTION) ?? '') as Question;
		return typeof question?.message === 'string' && typeof question.classes === 'object' ? question : null;
	} catch {
		return null;
	}
}

function part(name: string, classes: string, text?: string): HTMLElement {
	const element = document.createElement(name);
	element.className = classes;
	if (text !== undefined) {
		element.textContent = text;
	}
	return element;
}

function button(classes: string, label: string, text: string, click: () => void): HTMLButtonElement {
	const element = part('button', classes) as HTMLButtonElement;
	element.type = 'button';
	element.append(part('span', label, text));
	element.addEventListener('click', click);
	return element;
}

/** Asks the question of `source` and clicks it once the user confirmed. */
function ask(source: HTMLElement, { title, message, confirm, cancel, classes }: Question): void {
	const dialog = part('dialog', `antilia-question ${classes.theme}`) as HTMLDialogElement;
	const overlay = part('div', classes.overlay);
	const frame = part('div', classes.dialog);
	const content = part('div', classes.content);
	const body = part('div', classes.body, message);
	body.id = 'antilia-question-message';
	dialog.setAttribute('role', 'alertdialog');
	dialog.setAttribute('aria-describedby', body.id);
	dialog.setAttribute('aria-labelledby', body.id);
	if (title) {
		const header = part('div', classes.header);
		const heading = part('h2', classes.title, title);
		heading.id = 'antilia-question-title';
		dialog.setAttribute('aria-labelledby', heading.id);
		header.append(heading);
		content.append(header);
	}
	const footer = part('div', classes.footer);
	const close = (): void => dialog.close();
	const no = button(classes.cancel, classes.label, cancel, close);
	const yes = button(classes.confirm, classes.label, confirm, () => {
		close();
		// An update may have put another element in its place meanwhile, which has its id.
		const now = source.isConnected ? source : source.id ? document.getElementById(source.id) : null;
		if (now?.hasAttribute(QUESTION)) {
			confirmed = now;
			try {
				now.click();
			} finally {
				confirmed = null;
			}
		}
	});
	no.autofocus = true;
	footer.append(no, yes);
	content.append(body, footer);
	frame.append(content);
	overlay.append(frame);
	dialog.append(overlay);
	dialog.addEventListener('click', (event) => {
		if (event.target === overlay || event.target === dialog) {
			close();
		}
	});
	dialog.addEventListener('close', () => {
		dialog.remove();
		asked = null;
	});
	// In the theme and the look around the element, whose colors its descendants have.
	(source.closest('.antilia-theme, [class*="antilia-look-"]') ?? document.body).append(dialog);
	asked = dialog;
	dialog.showModal();
}

/** Holds a click, or a submit by a button no click pressed, until the user confirmed it. */
function hold(event: Event): void {
	const from = event.type === 'submit' ? (event as SubmitEvent).submitter : event.target;
	const source = from instanceof Element ? from.closest<HTMLElement>(`[${QUESTION}]`) : null;
	const question = source && questionOf(source);
	if (!source || !question || source === confirmed) {
		return;
	}
	event.preventDefault();
	event.stopImmediatePropagation();
	// An update of the page may have taken the dialog away.
	if (!asked?.isConnected) {
		ask(source, question);
	}
}

// Before the listeners of the client, which are the document's; a middle click opens a link in another tab.
for (const type of ['click', 'auxclick', 'submit']) {
	window.addEventListener(type, hold, true);
}
