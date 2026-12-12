import { type Adapter, type Unsubscribe } from './adapter.js';
/** The attribute of an upload field's element, whose value is its endpoint, where its uploads start. */
export declare const FIELD = "data-antilia-upload";
/** How many uploads go at once, of all the page's fields that do not say how many of their own (data-at-once). */
export declare const AT_ONCE = 3;
/** The functions an answer calls, each with the id of a field: start or resume, pause, resume, cancel its uploads. */
export declare const UPLOAD_CALLS: Readonly<{
    start: "antilia.upload.start";
    pause: "antilia.upload.pause";
    resume: "antilia.upload.resume";
    cancel: "antilia.upload.cancel";
}>;
/** How many times an upload is tried again after a broken connection or a server's error before it fails. */
export declare const MOST_TRIES = 6;
/** How many unfinished uploads are remembered for a field's place, the latest. */
export declare const MOST_REMEMBERED = 20;
/** What the remembered uploads are kept under in localStorage, before the field's place. */
export declare const STORAGE = "antilia-upload:";
/**
 * Takes over the upload fields of the document, those an update of the page brings too; once for a document.
 *
 * @param adapter the server's: the elements an update brings, the end of its calls, the URL and the headers of the
 *        uploads' first requests
 * @param document the document
 * @returns stops them: their requests and timers, and the listeners
 */
export declare function startUploader(adapter: Adapter, document?: Document): Unsubscribe;
