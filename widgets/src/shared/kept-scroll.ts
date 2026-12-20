/*
 * Where the text of an editor is scrolled to, kept while a tab or a pane hides the editor (#1222): hidden, its scroller
 * reads as at its start.
 */

export interface Scroll {
	top: number;
	left: number;
}

export interface KeptScroll {
	/** Where the text is scrolled to, or was before the editor was hidden. */
	at(): Scroll;
	/** Whether the scroller is shown, so what it reads is where the text is. */
	shown(): boolean;
	/** Scrolls the text where it was, if it is shown. */
	restore(): void;
	end(): void;
}

/**
 * Keeps where `scroller` is, from `start` on, and scrolls it there each time it shows again; `after` does it once more
 * when the text is laid out.
 */
export function keepScroll(scroller: HTMLElement, start: Scroll, after: (restore: () => void) => void): KeptScroll {
	let kept = { ...start };
	const shown = (): boolean => scroller.clientHeight > 0;
	const read = (): void => {
		if (shown()) {
			kept = { top: scroller.scrollTop, left: scroller.scrollLeft };
		}
	};
	const to = ({ top, left }: Scroll): void => {
		if (shown()) {
			scroller.scrollTop = top;
			scroller.scrollLeft = left;
			read();
		}
	};
	let was = shown();
	const observer = new ResizeObserver(() => {
		const now = shown();
		if (now && !was) {
			const before = kept;
			to(before);
			after(() => to(before));
		}
		was = now;
	});
	observer.observe(scroller);
	scroller.addEventListener('scroll', read, { passive: true });
	return {
		at: () => kept,
		shown,
		restore: () => to(kept),
		end: () => {
			observer.disconnect();
			scroller.removeEventListener('scroll', read);
		}
	};
}
