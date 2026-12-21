/*
 * Where a preview of a text scrolls to keep in step with the text's editor (#1238): each height of the editor's
 * content has one of the preview's, as far between the blocks around it, the starts of both and their ends matching.
 */

/** A part of the text and the element it was rendered as. */
export interface Block {
	from: number;
	element: HTMLElement;
}

export interface Contents {
	/** The end of the line at a height of the editor's content, in the text. */
	lineEndAt(height: number): number;
	/** The top of the line of a place in the text, in the editor's content. */
	lineTop(position: number): number;
	/** The top of a block's element in the preview's content. */
	blockTop(element: HTMLElement): number;
	editorHeight: number;
	previewHeight: number;
}

/** What an editor shows of its content, and the top of its cursor in that content. */
export interface Shown {
	scrollTop: number;
	height: number;
	cursor: number;
}

function between(value: number, least: number, most: number): number {
	return Math.max(least, Math.min(value, most));
}

/** The index of the last of the blocks, in the order of the text, starting at `position` or before it; -1 for none. */
export function lastBlockAt(blocks: readonly Block[], position: number): number {
	let from = 0;
	let to = blocks.length;
	while (from < to) {
		const middle = (from + to) >> 1;
		if ((blocks[middle] as Block).from <= position) {
			from = middle + 1;
		} else {
			to = middle;
		}
	}
	return from - 1;
}

/** The height of the preview's content matching one of the editor's. */
export function matchingHeight(blocks: readonly Block[], contents: Contents, height: number): number {
	const start = { editor: 0, preview: 0 };
	const at = (index: number): { editor: number; preview: number } => {
		const block = blocks[index];
		if (block) {
			return { editor: contents.lineTop(block.from), preview: contents.blockTop(block.element) };
		}
		return index < 0 ? start : { editor: contents.editorHeight, preview: contents.previewHeight };
	};
	const index = lastBlockAt(blocks, contents.lineEndAt(height));
	let above = at(index);
	let below = at(index + 1);
	if (height < above.editor) {
		below = above;
		above = start;
	}
	const room = below.editor - above.editor;
	const share = room > 0 ? between((height - above.editor) / room, 0, 1) : 0;
	return above.preview + share * Math.max(0, below.preview - above.preview);
}

/**
 * How far down what the editor shows the preview is held to it, from 0, the top, to 1, the bottom: at the cursor, or,
 * once it is out of sight, at the edge it left by, turning within a page to the share of the content scrolled past.
 */
function holdOf(shown: Shown, contentHeight: number): number {
	if (shown.height <= 0) {
		return 0;
	}
	const cursor = (shown.cursor - shown.scrollTop) / shown.height;
	const room = contentHeight - shown.height;
	const scrolled = room > 0 ? between(shown.scrollTop / room, 0, 1) : 0;
	if (cursor < 0) {
		return scrolled * Math.min(1, -cursor);
	}
	if (cursor > 1) {
		return 1 - (1 - scrolled) * Math.min(1, cursor - 1);
	}
	return cursor;
}

/** How far a preview showing `height` of its content scrolls to be in step with its editor. */
export function stepTop(blocks: readonly Block[], contents: Contents, shown: Shown, height: number): number {
	const top = matchingHeight(blocks, contents, shown.scrollTop);
	const bottom = matchingHeight(blocks, contents, shown.scrollTop + shown.height) - height;
	const hold = holdOf(shown, contents.editorHeight);
	return between(top + hold * (bottom - top), 0, Math.max(0, contents.previewHeight - height));
}
