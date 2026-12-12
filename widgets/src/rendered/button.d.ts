import type { Adapter, Unsubscribe } from './adapter.js';
/** The class of a busy button. */
export declare const BUSY_CLASS = "ant-button--busy";
/** The attribute of a button busy while its calls run, of the value "call". */
export declare const BUSY_ON = "data-antilia-busy";
/** The name of the function an answer calls to mark a button busy or done, its fields id and busy. */
export declare const BUSY_CALL = "antilia.button.busy";
/** The longest id an answer names, in characters. */
export declare const MAX_ID = 256;
/** Marks the button busy, or done. */
export declare function setButtonBusy(button: Element | null | undefined, busy: boolean): void;
/** @returns whether the button is busy */
export declare function isButtonBusy(button: Element | null | undefined): boolean;
/**
 * Starts the buttons of the document; once for a document.
 *
 * @param adapter the server's, which tells of the calls and calls BUSY_CALL
 * @param page the document
 * @returns stops them
 */
export declare function startButtons(adapter: Adapter, page?: Document): Unsubscribe;
