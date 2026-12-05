/*
 * The resumable uploader: draws an upload field (bails_widgets::upload::UploadField) with @antilia/core's
 * ResumableUploader, which sends its files in pieces to the Bails tus server, with the field's grant in the query of
 * each request and the session's request token in Bails-Token. Each file finished gets a hidden input in the field's
 * element, under the field's name, holding the upload's id, which the form sends; a file taken out of the list loses
 * it, and is deleted on the server. The uploads a refused form kept, which the server lists in the element, get a
 * button that takes them out the same way.
 */

import { type ResumableItem, resumableUploader, terminate } from '@antilia/core/resumable-upload';

import { define, type Started } from '../mount.ts';

/** What the name of the hidden input that holds the field's grant ends with, after the field's name. */
export const GRANT_SUFFIX = '.grant';

/** The options of an uploader, as bails_widgets::upload::UploaderOptions writes them. */
export interface UploaderOptions {
	/** Where uploads start. */
	endpoint: string;
	/** The name of the hidden inputs of the uploads finished. */
	name: string;
	multiple: boolean;
	maxFiles: number;
	accept?: string;
	fileMaxSize: number;
	chunkSize: number;
	rememberedAs: string;
	disabled: boolean;
	locale: string;
	texts: Record<string, string>;
	pickerTexts: Record<string, string>;
	errorTexts: Record<string, string>;
}

/**
 * @returns the id of an upload: the last segment of its address
 */
export function idOf(url: string): string {
	const path = new URL(url, document.baseURI).pathname;
	return decodeURIComponent(path.slice(path.lastIndexOf('/') + 1));
}

/**
 * Draws an uploader into an upload field's element.
 *
 * @param element the field's element
 * @param options where its files go, how, and what it says
 * @returns what stops it
 */
export function startUploader(element: HTMLElement, options: UploaderOptions): Started {
	const document = element.ownerDocument;
	const token = document.querySelector('meta[name="bails-token"]')?.getAttribute('content') ?? '';
	const grant =
		element.querySelector<HTMLInputElement>(`input[type="hidden"][name="${options.name}${GRANT_SUFFIX}"]`)?.value ??
		'';
	const requests = { headers: { 'Bails-Token': token }, query: `grant=${encodeURIComponent(grant)}` };
	const input = element.querySelector<HTMLInputElement>('input[type="file"]');
	// The uploader sends the files: the form sends their ids.
	input?.removeAttribute('name');

	/** The hidden inputs of the files the uploader finished, by their ids in the uploader. */
	const finished = new Map<string, { input: HTMLInputElement; url: string }>();
	const keep = (item: ResumableItem) => {
		if (!item.url || finished.has(item.id)) {
			return;
		}
		const hidden = document.createElement('input');
		hidden.type = 'hidden';
		hidden.name = options.name;
		hidden.value = idOf(item.url);
		element.append(hidden);
		finished.set(item.id, { input: hidden, url: item.url });
	};

	const uploader = resumableUploader(element, {
		endpoint: options.endpoint,
		...requests,
		multiple: options.multiple,
		accept: options.accept,
		fileMaxSize: options.fileMaxSize,
		chunkSize: options.chunkSize,
		rememberedAs: options.rememberedAs,
		disabled: options.disabled,
		locale: options.locale,
		texts: options.texts,
		pickerTexts: options.pickerTexts,
		errorTexts: options.errorTexts,
		input: input ?? undefined,
		onComplete: keep,
		onChange(items) {
			for (const [id, kept] of finished) {
				const item = items.find((item) => item.id === id);
				if (!item || item.state !== 'done') {
					kept.input.remove();
					finished.delete(id);
					if (!item) {
						void terminate(kept.url, requests);
					}
				}
			}
		}
	});

	// The uploads a refused form kept, with a button each that takes them out.
	const buttons: HTMLButtonElement[] = [];
	element.querySelectorAll<HTMLLIElement>('.antilia-upload-kept > li[data-upload-id]').forEach((item) => {
		const id = item.getAttribute('data-upload-id') ?? '';
		const name = item.firstChild?.textContent?.replace(/ \([^)]*\)$/, '') ?? id;
		const remove = document.createElement('button');
		remove.type = 'button';
		remove.className = 'antilia-upload-kept-remove';
		remove.textContent = '×';
		remove.setAttribute('aria-label', (options.texts.remove ?? 'Remove {0}').replace('{0}', name));
		remove.addEventListener('click', () => {
			item.remove();
			void terminate(`${options.endpoint.replace(/\/$/, '')}/${encodeURIComponent(id)}`, requests);
		});
		item.append(remove);
		buttons.push(remove);
	});

	return {
		destroy() {
			uploader.destroy();
			buttons.forEach((button) => button.remove());
		}
	};
}

define('uploader', startUploader);
