import type { Adapter, Unsubscribe } from './adapter.js';
/** @returns the parts of the label the text matches, as [start, end) pairs; null when it does not match */
export type PaletteMatcher = (label: string, text: string) => Array<[number, number]> | null;
/** The root of a palette. */
export declare const PALETTE = "[data-antilia-palette]";
/** The most items a list draws at once, whatever page size a palette names. */
export declare const MAX_PAGE_SIZE = 9999;
/** The matchers a palette's data-match names: those built in, ignoring case, and any a page adds. */
export declare const paletteMatchers: Record<string, PaletteMatcher>;
/**
 * @returns the list with the moved ones a place up or down each, those at an end and those after them that are moved
 *          too staying where they are
 */
export declare function moveBy(list: string[], moved: Set<string>, down: boolean): string[];
/** @returns the list with the moved ones taken out and put in at the index of the list without them */
export declare function insertAt(list: string[], moved: string[], index: number): string[];
/**
 * Starts the palettes of the document, and those an update of the page puts into it; once for a document.
 *
 * @param adapter the server's, which tells of the palettes an update puts into the page
 * @param page the document
 * @returns stops them
 */
export declare function startPalettes(adapter: Adapter, page?: Document): Unsubscribe;
