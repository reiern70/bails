/*
 * The debug bar's panel of the page's components (#1394), as Wicket's InspectorPage and RenderPerformanceListener: their
 * tree, or the slowest of the last render first, each with its type, its place in the template and what it took. A row
 * marks its component's elements in the page, and an element picked in the page shows its row. All of it is text the
 * server wrote for development: nothing of what the components show.
 */

/** The class of the panel, within the debug bar. */
export const PANEL_CLASS = 'bails-debug-panel';

/** The class of the elements a row marks in the page. */
export const MARK_CLASS = 'bails-debug-mark';

/** The class of what covers the page while an element is picked. */
export const PICK_CLASS = 'bails-debug-pick';

/** The attribute that holds a component's path, in development. */
const PATH_ATTRIBUTE = 'bails:path';

/** A component rendered. */
export interface Rendered {
	path: string;
	type: string;
	location: string;
	visible: boolean;
	enabled: boolean;
	/** The microseconds it took, with the components inside it. */
	time: number;
	/** The microseconds it took without them. */
	own: number;
}

/** What a page or an answer rendered. */
export interface Render {
	components: Rendered[];
	leftOut: number;
}

/** What the panel shows: the page's tree, or the last render by the time taken, with or without the components inside. */
type View = 'tree' | 'time' | 'own';

/** The render `value` holds, an answer's `rendered` or the JSON of the page's `<meta>`; `null` when it holds none. */
export function renderOf(value: unknown): Render | null {
	let render = value;
	if (typeof value === 'string') {
		try {
			render = JSON.parse(value);
		} catch {
			return null;
		}
	}
	const { components, left_out: leftOut } = (render ?? {}) as { components?: unknown; left_out?: unknown };
	if (!Array.isArray(components)) {
		return null;
	}
	return { components: components.filter(isRendered), leftOut: isCount(leftOut) ? leftOut : 0 };
}

function isCount(value: unknown): value is number {
	return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}

function isRendered(value: unknown): value is Rendered {
	const { path, type, location, visible, enabled, time, own } = (value ?? {}) as Partial<Rendered>;
	return (
		[path, type, location].every((text) => typeof text === 'string') &&
		typeof visible === 'boolean' &&
		typeof enabled === 'boolean' &&
		isCount(time) &&
		isCount(own)
	);
}

/** Whether the component at `path` is inside the one at `around`; every one is inside the root, whose path is empty. */
function isInside(path: string, around: string): boolean {
	return path !== around && (around === '' || path.startsWith(`${around}:`));
}

/**
 * The page's components after an answer that rendered `rendered`: each component it rendered takes the place of the one
 * at its path, with all inside it; a new one goes last in the nearest component around it.
 */
export function merged(page: readonly Rendered[], rendered: readonly Rendered[]): Rendered[] {
	const next = [...page];
	for (let from = 0; from < rendered.length; ) {
		const { path } = rendered[from]!;
		let to = from + 1;
		while (to < rendered.length && isInside(rendered[to]!.path, path)) {
			to++;
		}
		const endOf = (at: number): number => {
			let end = at + 1;
			while (end < next.length && isInside(next[end]!.path, next[at]!.path)) {
				end++;
			}
			return end;
		};
		let at = next.findIndex((component) => component.path === path);
		let count = 0;
		if (at >= 0) {
			count = endOf(at) - at;
		} else {
			// The nearest component around it has the longest path.
			const around = next.reduce(
				(nearest, component, index) =>
					isInside(path, component.path) && (nearest < 0 || component.path.length > next[nearest]!.path.length) ? index : nearest,
				-1
			);
			at = around < 0 ? next.length : endOf(around);
		}
		next.splice(at, count, ...rendered.slice(from, to));
		from = to;
	}
	return next;
}

/** The most characters of a type's name a row shows; its title has the rest. */
const MAX_TYPE = 60;

/** A type's name without the modules of its parts: `Label<Count>` of `bails::components::Label<shop::Count>`; cut when long. */
export function shortType(name: string): string {
	const short = name.replace(/(?:[\w#]+::)+(?=[\w{])/g, '');
	return short.length > MAX_TYPE ? `${short.slice(0, MAX_TYPE)}…` : short;
}

/** `micros` microseconds, as people read them: `85 µs`, `1.25 ms`. */
export function formatTime(micros: number): string {
	return micros < 1000 ? `${micros} µs` : `${(micros / 1000).toFixed(2)} ms`;
}

/** The elements of the component at `path`; of one that writes none, the outermost of the components inside it. */
export function elementsOf(document: Document, path: string): Element[] {
	const all = [...document.getElementsByTagName('*')].filter((element) => element.hasAttribute(PATH_ATTRIBUTE));
	const pathOf = (element: Element): string => element.getAttribute(PATH_ATTRIBUTE) ?? '';
	const own = all.filter((element) => pathOf(element) === path);
	if (own.length > 0) {
		return own;
	}
	const inside = new Set(all.filter((element) => isInside(pathOf(element), path)));
	return [...inside].filter((element) => {
		for (let around = element.parentElement; around; around = around.parentElement) {
			if (inside.has(around)) {
				return false;
			}
		}
		return true;
	});
}

/** The panel, and the button of the debug bar that opens it. */
export class Inspector {
	readonly toggle: HTMLButtonElement;
	readonly panel: HTMLElement;
	readonly #document: Document;
	readonly #views = new Map<View, HTMLButtonElement>();
	readonly #pick: HTMLButtonElement;
	readonly #note: HTMLElement;
	readonly #rows: HTMLElement;
	readonly #shield: HTMLElement;
	#page: Rendered[];
	#last: Render;
	#view: View = 'tree';

	constructor(document: Document, render: Render) {
		this.#document = document;
		this.#page = render.components;
		this.#last = render;
		this.toggle = this.#button('Components', "Show the page's components", () => this.#open(this.panel.hidden !== false));
		this.toggle.setAttribute('aria-expanded', 'false');
		this.panel = document.createElement('div');
		this.panel.className = PANEL_CLASS;
		this.panel.hidden = true;
		this.panel.setAttribute('role', 'region');
		this.panel.setAttribute('aria-label', "The page's components");
		const tools = document.createElement('div');
		const views: Array<[View, string, string]> = [
			['tree', 'Tree', "The page's components, as they are in one another"],
			['time', 'Slowest', 'What rendered last, the slowest first, with the components inside each'],
			['own', 'Slowest alone', 'What rendered last, the slowest first, without the components inside each']
		];
		for (const [view, text, title] of views) {
			const button = this.#button(text, title, () => this.#show(view));
			this.#views.set(view, button);
			tools.append(button);
		}
		this.#pick = this.#button('Pick', 'Pick an element of the page to find its component; Escape stops', () => this.#picking(!this.#shield.isConnected));
		this.#pick.setAttribute('aria-pressed', 'false');
		this.#note = document.createElement('small');
		tools.append(this.#pick, this.#note);
		const table = document.createElement('table');
		const head = document.createElement('thead');
		head.append(this.#row('th', ['component', 'type', 'template', 'time', 'alone', '']));
		this.#rows = document.createElement('tbody');
		table.append(head, this.#rows);
		this.panel.append(tools, table);
		this.#shield = document.createElement('div');
		this.#shield.className = PICK_CLASS;
		this.#shield.addEventListener('mousemove', (event) => this.#mark(this.#at(event)));
		this.#shield.addEventListener('click', (event) => {
			const path = this.#at(event);
			this.#picking(false);
			if (path !== null) {
				this.#reveal(path);
			}
		});
	}

	/** Shows what an answer rendered, in its place among the page's components. */
	update(render: Render): void {
		this.#page = merged(this.#page, render.components);
		this.#last = render;
		if (!this.panel.hidden) {
			this.#show(this.#view);
		}
	}

	/** Takes the marks out of the page, as the bar goes. */
	stop(): void {
		this.#picking(false);
		this.#mark(null);
	}

	#button(text: string, title: string, click: () => void): HTMLButtonElement {
		const button = this.#document.createElement('button');
		button.type = 'button';
		button.textContent = text;
		button.title = title;
		button.addEventListener('click', click);
		return button;
	}

	#row(cell: 'td' | 'th', texts: readonly string[]): HTMLTableRowElement {
		const row = this.#document.createElement('tr');
		for (const text of texts) {
			const element = this.#document.createElement(cell);
			element.textContent = text;
			row.append(element);
		}
		return row;
	}

	#open(open: boolean): void {
		this.stop();
		this.panel.hidden = !open;
		this.toggle.setAttribute('aria-expanded', String(open));
		if (open) {
			this.#show(this.#view);
		}
	}

	#show(view: View): void {
		this.#view = view;
		this.#mark(null);
		for (const [other, button] of this.#views) {
			button.setAttribute('aria-pressed', String(other === view));
		}
		const { components, leftOut } = this.#last;
		this.#note.textContent = leftOut > 0 ? `the last render left out its ${leftOut} fastest` : '';
		const shown = view === 'tree' ? this.#page : [...components].sort((one, other) => other[view] - one[view]);
		const last = new Set(components);
		this.#rows.replaceChildren(...shown.map((component) => this.#component(component, last.has(component))));
	}

	/** The row of `component`, told apart when the last render was `latest` to it. */
	#component(component: Rendered, latest: boolean): HTMLTableRowElement {
		const { path, type, location, visible, enabled, time, own } = component;
		const state = [visible ? '' : 'hidden', enabled ? '' : 'disabled'].filter(Boolean).join(', ');
		const row = this.#row('td', ['', shortType(type), location, formatTime(time), formatTime(own), state]);
		const segments = path === '' ? [] : path.split(':');
		const name = this.#button(this.#view === 'tree' ? (segments.at(-1) ?? 'page') : path || 'page', path || 'The page', () =>
			elementsOf(this.#document, path)[0]?.scrollIntoView({ block: 'center' })
		);
		row.cells[0]!.append(this.#view === 'tree' ? '  '.repeat(segments.length) : '', name);
		row.cells[1]!.title = type;
		row.classList.toggle('bails-debug-latest', latest);
		row.classList.toggle('bails-debug-off', !visible);
		row.dataset.path = path;
		row.addEventListener('mouseenter', () => this.#mark(path));
		row.addEventListener('mouseleave', () => this.#mark(null));
		name.addEventListener('focus', () => this.#mark(path));
		name.addEventListener('blur', () => this.#mark(null));
		return row;
	}

	/** Marks the elements of the component at `path`, and no other; none for `null`. */
	#mark(path: string | null): void {
		const marked = new Set(path === null ? [] : elementsOf(this.#document, path));
		for (const element of this.#document.querySelectorAll(`.${MARK_CLASS}`)) {
			if (!marked.has(element)) {
				element.classList.remove(MARK_CLASS);
				if (element.classList.length === 0) {
					element.removeAttribute('class');
				}
			}
		}
		for (const element of marked) {
			element.classList.add(MARK_CLASS);
		}
	}

	/** Covers the page while an element is picked, so that the page hears nothing of it, and hides the panel over it. */
	#picking(picking: boolean): void {
		if (picking === this.#shield.isConnected) {
			return;
		}
		this.panel.hidden = picking;
		this.#pick.setAttribute('aria-pressed', String(picking));
		if (picking) {
			this.panel.after(this.#shield);
			this.#document.addEventListener('keydown', this.#escape, true);
		} else {
			this.#shield.remove();
			this.#document.removeEventListener('keydown', this.#escape, true);
			this.#show(this.#view);
		}
	}

	readonly #escape = (event: KeyboardEvent): void => {
		if (event.key === 'Escape') {
			event.preventDefault();
			event.stopPropagation();
			this.#picking(false);
		}
	};

	/** The path of the component whose element is under the pointer, below the bar, of those the panel has; `null` for none. */
	#at({ clientX, clientY }: MouseEvent): string | null {
		const under = this.#document.elementsFromPoint(clientX, clientY).find((element) => !this.#shield.parentElement?.contains(element));
		const known = new Set(this.#page.map(({ path }) => path));
		for (let element = under ?? null; element; element = element.parentElement) {
			const path = element.getAttribute(PATH_ATTRIBUTE);
			if (path !== null && known.has(path)) {
				return path;
			}
		}
		return null;
	}

	/** Shows the row of the component at `path` in the tree. */
	#reveal(path: string): void {
		this.#show('tree');
		for (const row of this.#rows.children) {
			if (row instanceof this.#document.defaultView!.HTMLElement && row.dataset.path === path) {
				row.scrollIntoView({ block: 'center' });
				row.querySelector('button')?.focus();
			}
		}
	}
}
