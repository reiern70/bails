/*
 * The theme editors of antilia-widgets (#479), Bails' own module: an edit that starts from a theme whose values the
 * server does not read, the browser's, Bootstrap's or an application's own, renders a hidden element under that theme;
 * the module reads the values the browser computes for it, each a color as #rrggbb or rgba(…), and sends them to the
 * editor, once for each start an element is under, as the page starts and after each update. It writes no markup and
 * no style.
 */

/** The element under the start, whose attribute names the start. */
const PROBE_ATTRIBUTE = 'data-antilia-theme-probe';

/** The names of the values to read, apart by spaces. */
const NAMES_ATTRIBUTE = 'data-antilia-theme-names';

/** The event the editor takes the values with, and the field that names the start. */
const EVENT = 'computed';
const START_FIELD = 'start';

/** The prefix of the theme's custom properties. */
const PREFIX = '--antilia-theme-';

/** A name the module reads, as the server writes them. */
const NAME_PATTERN = /^[a-z][a-z-]{0,31}$/;

/** A start's name, as a theme's. */
const START_PATTERN = /^[a-z0-9-]{1,64}$/;

/** The most names read, and the longest value sent: the editor's grammar takes no longer one. */
const MOST_NAMES = 40;
const LONGEST_VALUE = 240;

/** A color as the canvas writes one of sRGB's: #rrggbb, or rgba(…) for one seen through. */
const WRITTEN_COLOR = /^(#[0-9a-f]{6}|rgba\(\d{1,3}, \d{1,3}, \d{1,3}, (0|1|0?\.\d+)\))$/;

/** The probes read, each with the start it was under, which an update may change. */
const sent = new Map<Element, string>();

let painter: CanvasRenderingContext2D | null | undefined;

/** A canvas of one pixel, which writes and paints colors. */
function canvas(): CanvasRenderingContext2D | null {
	if (painter === undefined) {
		const element = document.createElement('canvas');
		element.width = 1;
		element.height = 1;
		painter = element.getContext('2d', { willReadFrequently: true });
	}
	return painter;
}

/** `value` as the color the editor reads, #rrggbb or rgba(…), or null when it is no color. */
function color(value: string): string | null {
	const context = canvas();
	if (!context || !value) {
		return null;
	}
	context.fillStyle = '#000000';
	context.fillStyle = value;
	const onBlack = String(context.fillStyle);
	context.fillStyle = '#ffffff';
	context.fillStyle = value;
	if (String(context.fillStyle) !== onBlack) {
		return null;
	}
	if (WRITTEN_COLOR.test(onBlack)) {
		return onBlack;
	}
	// A color of another space, such as color-mix()'s: painted, and read back as sRGB.
	context.clearRect(0, 0, 1, 1);
	context.fillRect(0, 0, 1, 1);
	const [red, green, blue, alpha] = context.getImageData(0, 0, 1, 1).data;
	const opacity = Math.round((alpha / 255) * 1000) / 1000;
	return opacity === 1 ? `rgb(${red}, ${green}, ${blue})` : `rgba(${red}, ${green}, ${blue}, ${opacity})`;
}

function send(probe: Element): void {
	const start = probe.getAttribute(PROBE_ATTRIBUTE) ?? '';
	if (sent.get(probe) === start || !START_PATTERN.test(start)) {
		return;
	}
	sent.set(probe, start);
	const style = window.getComputedStyle(probe);
	const fields: Record<string, string> = { [START_FIELD]: start };
	const names = (probe.getAttribute(NAMES_ATTRIBUTE) ?? '').split(' ').filter((name) => NAME_PATTERN.test(name));
	for (const name of names.slice(0, MOST_NAMES)) {
		const value = style.getPropertyValue(PREFIX + name).trim();
		if (value && value.length <= LONGEST_VALUE) {
			fields[name] = color(value) ?? value;
		}
	}
	window.Bails?.fire(probe, EVENT, fields);
}

function scan(): void {
	for (const [probe, start] of sent) {
		if (!probe.isConnected || probe.getAttribute(PROBE_ATTRIBUTE) !== start) {
			sent.delete(probe);
		}
	}
	document.querySelectorAll(`[${PROBE_ATTRIBUTE}]`).forEach(send);
}

function start(): void {
	const bails = window.Bails;
	bails?.onNodeAdded(() => scan());
	bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE ?? '/ajax/call/done', () => scan());
	scan();
}

if (document.readyState === 'loading') {
	document.addEventListener('DOMContentLoaded', start, { once: true });
} else {
	start();
}
