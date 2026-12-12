/* The palettes of antilia-widgets in the browser: the module of Advanced Widgets' @antilia/rendered with Bails' adapter. */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { paletteMatchers, startPalettes } from '@antilia/rendered/palette';

declare global {
	interface Window {
		/** The matchers of the page's own, by name, each a function `(label, text)` giving the matched ranges or `null`. */
		antiliaPaletteMatchers?: Map<string, unknown>;
	}
}

/** The event a page's script dispatches on the document once it added a matcher to window.antiliaPaletteMatchers. */
const MATCHERS_ADDED = 'antilia-palette-matchers';

/** A matcher's name, as the contract's data-match has it. */
const NAME = /^[A-Za-z][A-Za-z0-9_-]{0,63}$/;

/** The most ranges of a label a matcher of the page's own underlines. */
const MOST_RANGES = 64;

type Range = [number, number];

/** A matcher of the page's own, whose answer is kept to ranges of whole numbers within the label, and to null when it throws. */
function guarded(matcher: (label: string, text: string) => unknown): (label: string, text: string) => Range[] | null {
	return (label, text) => {
		let found: unknown;
		try {
			found = matcher(label, text);
		} catch {
			return null;
		}
		if (!Array.isArray(found)) {
			return null;
		}
		const ranges: Range[] = [];
		for (const range of found.slice(0, MOST_RANGES)) {
			if (Array.isArray(range) && Number.isInteger(range[0]) && Number.isInteger(range[1])) {
				const from = Math.max(0, Math.min(range[0], label.length));
				const to = Math.max(from, Math.min(range[1], label.length));
				ranges.push([from, to]);
			}
		}
		return ranges;
	};
}

/** Takes the matchers the page added so far. */
function takeMatchers(): void {
	for (const [name, matcher] of window.antiliaPaletteMatchers ?? []) {
		if (typeof name === 'string' && NAME.test(name) && typeof matcher === 'function') {
			paletteMatchers[name] = guarded(matcher as (label: string, text: string) => unknown);
		}
	}
}

takeMatchers();
document.addEventListener(MATCHERS_ADDED, takeMatchers);
startPalettes(bailsAdapter());
