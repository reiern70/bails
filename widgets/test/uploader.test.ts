import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

import type { BailsApi } from '../src/host.ts';
import type { UploaderOptions } from '../src/widgets/uploader.ts';

/** A request the uploader sent. */
interface Sent {
	method: string;
	url: string;
	headers: Record<string, string>;
}

/** The requests sent, and the uploads the fake tus server holds: their sizes and the bytes they got. */
let sent: Sent[];
let held: Map<string, { length: number; offset: number }>;
let next: number;

/** An XMLHttpRequest to a fake tus server, answering in a microtask. */
class FakeXhr {
	upload = new EventTarget();
	status = 0;
	responseText = '';
	withCredentials = false;
	timeout = 0;
	onload: (() => void) | null = null;
	onerror: (() => void) | null = null;
	onabort: (() => void) | null = null;
	ontimeout: (() => void) | null = null;
	private method = '';
	private url = '';
	private headers: Record<string, string> = {};
	private answered: Record<string, string> = {};

	open(method: string, url: string): void {
		this.method = method;
		this.url = url;
	}

	setRequestHeader(name: string, value: string): void {
		this.headers[name.toLowerCase()] = value;
	}

	getResponseHeader(name: string): string | null {
		return this.answered[name.toLowerCase()] ?? null;
	}

	abort(): void {
		this.onabort?.();
	}

	send(body: Blob | null): void {
		sent.push({ method: this.method, url: this.url, headers: this.headers });
		const path = new URL(this.url, 'http://bails.test').pathname;
		const id = path.slice('/uploads/'.length);
		let status = 404;
		let headers: Record<string, string> = {};
		if (this.method === 'POST' && path === '/uploads') {
			const name = `${(next++).toString(16).padStart(32, '0')}`;
			held.set(name, { length: Number(this.headers['upload-length']), offset: 0 });
			status = 201;
			headers = { Location: `/uploads/${name}`, 'Upload-Offset': '0' };
		} else if (held.has(id)) {
			const upload = held.get(id)!;
			if (this.method === 'PATCH') {
				upload.offset += body?.size ?? 0;
				status = 204;
				headers = { 'Upload-Offset': String(upload.offset) };
			} else if (this.method === 'HEAD') {
				status = 200;
				headers = { 'Upload-Offset': String(upload.offset), 'Upload-Length': String(upload.length) };
			} else if (this.method === 'DELETE') {
				held.delete(id);
				status = 204;
			}
		}
		void Promise.resolve().then(() => {
			this.status = status;
			this.answered = Object.fromEntries(Object.entries(headers).map(([name, value]) => [name.toLowerCase(), value]));
			this.onload?.();
		});
	}
}

/** Lets the microtasks and the promises waiting on them run. */
async function settle(): Promise<void> {
	for (let index = 0; index < 40; index++) {
		await Promise.resolve();
	}
}

const OPTIONS: UploaderOptions = {
	endpoint: '/uploads',
	name: 'photos',
	multiple: true,
	maxFiles: 2,
	fileMaxSize: 1000,
	chunkSize: 4,
	rememberedAs: 'form:photos',
	disabled: false,
	locale: 'en',
	texts: { remove: 'Remove {0} from the list' },
	pickerTexts: {},
	errorTexts: {}
};

/** Puts an upload field's element into a form of the page, and gives it. */
function field(inside = ''): HTMLElement {
	document.head.innerHTML = '<meta name="bails-token" content="t0k3n">';
	document.body.innerHTML =
		'<form><div id="photos">' +
		'<input type="hidden" name="photos.grant" value="g.r+a=nt">' +
		'<input type="file" name="photos" multiple>' +
		inside +
		'</div></form>';
	return document.getElementById('photos')!;
}

/** Chooses `files` in the uploader's file input, which the uploader empties once it took them. */
function choose(element: HTMLElement, ...files: File[]): void {
	const input = element.querySelector<HTMLInputElement>('input[type="file"]')!;
	let chosen = files;
	Object.defineProperty(input, 'files', { get: () => chosen, configurable: true });
	Object.defineProperty(input, 'value', {
		get: () => (chosen.length ? 'x' : ''),
		set: () => {
			chosen = [];
		},
		configurable: true
	});
	input.dispatchEvent(new Event('change', { bubbles: true }));
}

/** The values of the hidden inputs the form sends for the field. */
function ids(element: HTMLElement): string[] {
	return Array.from(element.querySelectorAll<HTMLInputElement>('input[type="hidden"][name="photos"]')).map(
		(input) => input.value
	);
}

beforeEach(() => {
	const bails: BailsApi = {
		register: vi.fn(),
		fire: vi.fn(() => true),
		onNodeAdded: () => () => undefined,
		onNodeRemoving: () => () => undefined,
		onMessage: () => () => undefined
	};
	window.Bails = bails;
	sent = [];
	held = new Map();
	next = 1;
	vi.stubGlobal('XMLHttpRequest', FakeXhr);
	localStorage.clear();
});

afterEach(() => {
	delete window.Bails;
	vi.unstubAllGlobals();
	localStorage.clear();
	document.body.innerHTML = '';
});

describe('the uploader', () => {
	test('starts on the page from its attributes, the first time its module loads', async () => {
		const element = field();
		element.setAttribute('data-antilia', 'uploader');
		element.setAttribute('data-antilia-options', JSON.stringify(OPTIONS));

		await import('../src/widgets/uploader.ts');

		await vi.waitFor(() => expect(element.querySelector('.antilia-resumable-upload')).not.toBeNull());
	});

	test('takes the file input, and the id of a file sent whole goes with the form under the field name', async () => {
		const { startUploader } = await import('../src/widgets/uploader.ts');
		const element = field();
		startUploader(element, OPTIONS);

		const input = element.querySelector<HTMLInputElement>('input[type="file"]')!;
		expect(input.hasAttribute('name')).toBe(false);
		expect(input.closest('.antilia-resumable-upload')).not.toBeNull();

		choose(element, new File(['0123456789'], 'beach.png', { type: 'image/png' }));
		await settle();

		const id = '00000000000000000000000000000001';
		expect(ids(element)).toEqual([id]);
		expect(held.get(id)).toEqual({ length: 10, offset: 10 });
		expect(sent.map((request) => request.method)).toEqual(['POST', 'PATCH', 'PATCH', 'PATCH']);
		for (const request of sent) {
			expect(request.url).toContain('grant=g.r%2Ba%3Dnt');
			expect(request.headers['bails-token']).toBe('t0k3n');
			expect(request.headers['tus-resumable']).toBe('1.0.0');
		}
	});

	test('takes the id out, and deletes the upload, when its file is taken out of the list', async () => {
		const { startUploader } = await import('../src/widgets/uploader.ts');
		const element = field();
		startUploader(element, OPTIONS);
		choose(element, new File(['0123'], 'beach.png', { type: 'image/png' }));
		await settle();
		expect(ids(element)).toHaveLength(1);

		element.querySelector<HTMLButtonElement>('button[aria-label="Remove beach.png from the list"]')!.click();
		await settle();

		expect(ids(element)).toEqual([]);
		expect(sent.at(-1)?.method).toBe('DELETE');
		expect(held.size).toBe(0);
	});

	test('gives each upload a refused form kept a button that takes it out and deletes it', async () => {
		const { startUploader } = await import('../src/widgets/uploader.ts');
		const id = 'abcdef0123456789abcdef0123456789';
		held.set(id, { length: 4, offset: 4 });
		const element = field(
			`<ul class="antilia-upload-kept"><li data-upload-id="${id}">sea (1).png (4 B)` +
				`<input type="hidden" name="photos" value="${id}"></li></ul>`
		);
		const started = startUploader(element, OPTIONS);
		expect(ids(element)).toEqual([id]);

		const remove = element.querySelector<HTMLButtonElement>('.antilia-upload-kept-remove')!;
		expect(remove.getAttribute('aria-label')).toBe('Remove sea (1).png from the list');
		remove.click();
		await settle();

		expect(ids(element)).toEqual([]);
		expect(sent).toHaveLength(1);
		expect(sent[0].method).toBe('DELETE');
		expect(sent[0].url).toContain(`/uploads/${id}?grant=`);
		expect(held.size).toBe(0);

		started.destroy();
		expect(element.querySelector('.antilia-resumable-upload')).toBeNull();
	});

	test('an id is the last segment of the upload URL', async () => {
		const { idOf } = await import('../src/widgets/uploader.ts');
		expect(idOf('/uploads/abc')).toBe('abc');
		expect(idOf('http://bails.test/app/uploads/abc?x=1')).toBe('abc');
	});
});
