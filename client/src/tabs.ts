/*
 * Which browser tab a page instance belongs to (#180): each tab keeps a random id, and the public ids of the page
 * instances it opened, in its sessionStorage, and the tabs of the application's origin speak on a BroadcastChannel, or
 * through localStorage's storage events where there is none. A page that a second tab shows, a duplicated tab or the
 * page's ?s= URL opened in a new tab, is found out as it loads, before it sends any event.
 *
 * - A duplicated tab copies its sessionStorage, the tab's id with it: the newer of two live documents that hold one id
 *   is the copy, and takes an id of its own.
 * - A ?s= URL opened in a new tab or window starts with empty storage, so its instance is not among the tab's; it is a
 *   duplicate when a live tab has it among its own. A page the server made for this tab, after one of its events, is
 *   no other's, and becomes this tab's.
 * - A reload, or the back and forward buttons, show the page again in its own tab, whose earlier document is gone, or
 *   frozen in the browser's cache with its channel closed: no live document answers for it.
 *
 * What the tabs tell each other is random ids and the pages' public ids, never a token of a page or of the session. A
 * script of the same origin could send pages away with messages of its own; it controls the page already.
 */

/** The key of the session's storage that holds the tab's id and the public ids of the page instances it opened. */
export const TAB_KEY = 'bails-tab';

/** The name of the channel the tabs of the application's origin speak on, after which the origin follows. */
export const TABS_CHANNEL = 'bails-tabs';

/** The key of the local storage the tabs speak through, by its storage events, where there is no BroadcastChannel. */
export const TABS_KEY = 'bails-tabs';

/**
 * The milliseconds a page loaded with its state token (`?s=`) waits for another tab to say it is theirs before it is
 * this tab's. Its events, its connection for pushes and its timers wait meanwhile, then go. A live tab of the same
 * browser answers in a few milliseconds; one that answers later still sends the page away, after it may have sent an
 * event, which the renders' ids (#176) keep from running twice.
 */
export const TAB_CHECK_WAIT = 150;

/** The most page instances a tab remembers as its own, the last it opened. */
export const TAB_PAGES = 64;

/** What a tab tells the others. */
export interface TabMessage {
	/** The version of the messages. */
	v: 1;
	/** `hello`, a document that starts, or comes back from the browser's cache; `here`, one that answers it. */
	t: 'hello' | 'here';
	/** The id of the sender's tab. */
	tab: string;
	/** The sender document's id. */
	doc: string;
	/** When the sender document was made, its `performance.timeOrigin`: the older of two answers. */
	born: number;
	/**
	 * A `hello`'s page: the public id of the instance it shows; a `here`'s, that page again, when the answering tab has
	 * it, or shows it too.
	 */
	page?: string;
	/** A `here`'s `hello`: the id of the document it answers. */
	to?: string;
}

/** A line the tabs speak on. */
export interface TabLine {
	post(message: TabMessage): void;
	close(): void;
}

/** Opens a line, on which `receive` gets what the other documents post. */
export type OpenTabLine = (receive: (data: unknown) => void) => TabLine | null;

/** What a page instance is to this tab: its own, or a second tab's copy of another's. */
export type Verdict = 'own' | 'duplicate';

/** What the guard needs of the browser; the tests give their own. */
export interface TabEnvironment {
	/** The tab's storage: `sessionStorage`. */
	storage: Storage;
	/** Opens the line to the other tabs. */
	open: OpenTabLine;
	/** When the document was made: `performance.timeOrigin`. */
	born: number;
	/** A random id. */
	random(): string;
}

/** The ids and public ids the tabs tell each other: URL-safe base64, as the client and the server make them. */
const ID = /^[A-Za-z0-9_-]{1,64}$/;

/** What the tab's storage keeps. */
interface Record {
	/** The tab's id. */
	id: string;
	/** The public ids of the page instances it opened, the last last. */
	pages: string[];
	/**
	 * The id of the tab's document that started last. A document whose own it no longer is was followed by another in
	 * its tab, a reload or a link followed, which the browser may show before it took the first away: it answers no more.
	 */
	doc?: string;
}

/**
 * The guard of one document's page instance: it tells the other tabs which page it shows, answers them for its own,
 * and says whether the page is the tab's own or a duplicate.
 */
export class TabGuard {
	readonly #environment: TabEnvironment;
	readonly #page: string;
	#fresh: boolean;
	readonly #verdict: (verdict: Verdict) => void;
	readonly #doc: string;
	#line: TabLine | null = null;
	#timer: ReturnType<typeof setTimeout> | null = null;
	/** Whether it waits for the other tabs to answer. */
	#checking = false;
	/** What it said: nothing yet, own, or duplicate. */
	#said: Verdict | null = null;

	/**
	 * The guard of the page instance of public id `page`, `fresh` when the page was opened without its state token, so
	 * its instance is new; `verdict` hears what it is, `own` once, and `duplicate` once, even after `own`.
	 */
	constructor(environment: TabEnvironment, page: string, fresh: boolean, verdict: (verdict: Verdict) => void) {
		this.#environment = environment;
		this.#page = page;
		this.#fresh = fresh;
		this.#verdict = verdict;
		this.#doc = environment.random();
	}

	/**
	 * Tells the other tabs the page is shown. A fresh visit's page is the tab's own at once; another waits
	 * {@link TAB_CHECK_WAIT} for an answer, and is the tab's own without one.
	 */
	start(): void {
		this.#enter();
		this.#line = this.#environment.open((data) => this.#receive(data));
		if (this.#fresh) {
			this.#claim();
			this.#say('own');
		} else {
			this.#wait();
		}
		this.#post({ t: 'hello', page: this.#page });
	}

	/** The browser hides the page, and may keep it in its cache: the line closes, so a message never wakes it there. */
	pause(): void {
		this.#stopTimer();
		this.#checking = false;
		this.#line?.close();
		this.#line = null;
	}

	/**
	 * The browser shows the page again from its cache: it asks again whether another tab took it meanwhile, as after a
	 * load with its state token, and says `own` again when none did.
	 */
	resume(): void {
		if (this.#said === 'duplicate') {
			return;
		}
		this.#said = null;
		// The page is no longer new: another tab may have taken it meanwhile.
		this.#fresh = false;
		this.#enter();
		this.#line?.close();
		this.#line = this.#environment.open((data) => this.#receive(data));
		this.#wait();
		this.#post({ t: 'hello', page: this.#page });
	}

	/** Waits {@link TAB_CHECK_WAIT} for an answer: without one, the page is the tab's own. */
	#wait(): void {
		this.#stopTimer();
		this.#checking = true;
		this.#timer = setTimeout(() => {
			this.#timer = null;
			this.#checking = false;
			if (this.#said === null) {
				this.#claim();
				this.#say('own');
			}
		}, TAB_CHECK_WAIT);
	}

	/** Stops: no message is sent or answered, and nothing more is said. */
	stop(): void {
		this.pause();
		this.#said = 'duplicate';
	}

	#receive(data: unknown): void {
		if (!isMessage(data) || data.doc === this.#doc) {
			return;
		}
		if (data.t === 'hello') {
			this.#answer(data);
		} else if (data.to === this.#doc) {
			this.#answered(data);
		}
	}

	/**
	 * Answers the `hello` of another document that holds this tab's id, or shows one of this tab's pages, or, while both
	 * wait, the page this one shows. Of two that wait and hold the same id or show the same page, the older wins: it
	 * answers, and the newer, which hears it, is the copy, whichever of them opened its line first.
	 */
	#answer(hello: TabMessage): void {
		const record = this.#read();
		if (record.doc !== this.#doc) {
			// Another document of this tab followed this one, which is going.
			return;
		}
		const sameTab = hello.tab === record.id;
		const owned = hello.page !== undefined && record.pages.includes(hello.page);
		const samePage = this.#checking && hello.page === this.#page;
		if (!sameTab && !owned && !samePage) {
			return;
		}
		if (this.#checking && (sameTab || samePage) && !older(this.#environment.born, this.#doc, hello)) {
			this.#lost(sameTab, hello.page === this.#page);
			return;
		}
		this.#post(owned || samePage ? { t: 'here', to: hello.doc, page: hello.page } : { t: 'here', to: hello.doc });
	}

	/** Another document answered this one's `hello`: for its tab's id, and for its page when it named it. */
	#answered(here: TabMessage): void {
		this.#lost(here.tab === this.#read().id, here.page === this.#page);
	}

	/**
	 * Another document holds this tab's id, `sameTab`, and has the page or shows it before this one, `samePage`. A tab of
	 * the same id is a copy, which takes an id of its own and none of the other's pages; a page another has is a
	 * duplicate, but a fresh visit's, whose instance is new, which is the tab's whatever the others hold.
	 */
	#lost(sameTab: boolean, samePage: boolean): void {
		const record = this.#read();
		if (sameTab) {
			this.#write({ id: this.#environment.random(), pages: this.#fresh ? [this.#page] : [], doc: this.#doc });
		}
		if (this.#fresh || !samePage) {
			return;
		}
		if (!sameTab) {
			this.#write({ ...record, pages: record.pages.filter((page) => page !== this.#page) });
		}
		this.#stopTimer();
		this.#checking = false;
		this.#say('duplicate');
	}

	/** The page is this tab's: its public id goes last among the tab's. */
	#claim(): void {
		const record = this.#read();
		const pages = record.pages.filter((page) => page !== this.#page);
		pages.push(this.#page);
		this.#write({ ...record, pages: pages.slice(-TAB_PAGES) });
	}

	/** This document is the tab's last. */
	#enter(): void {
		this.#write({ ...this.#read(), doc: this.#doc });
	}

	#say(verdict: Verdict): void {
		if (this.#said === verdict || this.#said === 'duplicate') {
			return;
		}
		this.#said = verdict;
		this.#verdict(verdict);
	}

	#post(message: Omit<TabMessage, 'v' | 'tab' | 'doc' | 'born'>): void {
		try {
			this.#line?.post({
				v: 1,
				tab: this.#read().id,
				doc: this.#doc,
				born: this.#environment.born,
				...message
			});
		} catch (error) {
			console.error('Bails: the other tabs could not be told', error);
		}
	}

	#read(): Record {
		return readRecord(this.#environment);
	}

	#write(record: Record): void {
		writeRecord(this.#environment, record);
	}

	#stopTimer(): void {
		if (this.#timer !== null) {
			clearTimeout(this.#timer);
			this.#timer = null;
		}
	}
}

/**
 * The tab's id (#576), which its events bring when the application keeps their state per tab: the one its storage
 * keeps, and the guard changes for a copy of the tab.
 */
export function tabId(environment: Pick<TabEnvironment, 'storage' | 'random'>): string {
	return readRecord(environment).id;
}

/** The tab's record; a new one, with a new id, when the storage holds none, or one it cannot read. */
function readRecord(environment: Pick<TabEnvironment, 'storage' | 'random'>): Record {
	let record: Record | null = null;
	try {
		record = parseRecord(environment.storage.getItem(TAB_KEY));
	} catch {
		// Unreadable: a new one.
	}
	if (!record) {
		record = { id: environment.random(), pages: [] };
		writeRecord(environment, record);
	}
	return record;
}

function writeRecord(environment: Pick<TabEnvironment, 'storage'>, record: Record): void {
	try {
		environment.storage.setItem(TAB_KEY, JSON.stringify(record));
	} catch (error) {
		console.error('Bails: the tab could not keep its pages', error);
	}
}

/** Whether the document `doc`, made at `born`, is older than the one that sent `message`; the lower id when as old. */
function older(born: number, doc: string, message: TabMessage): boolean {
	return born < message.born || (born === message.born && doc < message.doc);
}

/** `data` as a message of the tabs, when it is one. */
export function isMessage(data: unknown): data is TabMessage {
	if (typeof data !== 'object' || data === null) {
		return false;
	}
	const message = data as TabMessage;
	return (
		message.v === 1 &&
		(message.t === 'hello' || message.t === 'here') &&
		typeof message.tab === 'string' &&
		ID.test(message.tab) &&
		typeof message.doc === 'string' &&
		ID.test(message.doc) &&
		typeof message.born === 'number' &&
		Number.isFinite(message.born) &&
		(message.page === undefined || (typeof message.page === 'string' && ID.test(message.page))) &&
		(message.to === undefined || (typeof message.to === 'string' && ID.test(message.to)))
	);
}

/** The record the storage holds as `text`, when it is one. */
function parseRecord(text: string | null): Record | null {
	if (text === null) {
		return null;
	}
	const value = JSON.parse(text) as Partial<Record> | null;
	if (
		typeof value !== 'object' ||
		value === null ||
		typeof value.id !== 'string' ||
		!ID.test(value.id) ||
		!Array.isArray(value.pages)
	) {
		return null;
	}
	return {
		id: value.id,
		pages: value.pages.filter((page): page is string => typeof page === 'string' && ID.test(page)).slice(-TAB_PAGES),
		doc: typeof value.doc === 'string' && ID.test(value.doc) ? value.doc : undefined
	};
}

/** A random id: 16 random bytes in URL-safe base64. */
export function randomId(crypto: Crypto): string {
	const bytes = crypto.getRandomValues(new Uint8Array(16));
	let binary = '';
	for (const byte of bytes) {
		binary += String.fromCharCode(byte);
	}
	return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/**
 * The line of `window`'s tabs: a BroadcastChannel named after the origin, or, without one, the storage events of a key
 * of the local storage, which the line writes and takes out again; `null` with neither.
 */
export function openLine(window: Window & typeof globalThis, receive: (data: unknown) => void): TabLine | null {
	if (typeof window.BroadcastChannel === 'function') {
		const channel = new window.BroadcastChannel(`${TABS_CHANNEL} ${window.location.origin}`);
		channel.onmessage = (event: MessageEvent) => receive(event.data);
		return {
			post: (message) => channel.postMessage(message),
			close: () => channel.close()
		};
	}
	let local: Storage;
	try {
		local = window.localStorage;
	} catch {
		return null;
	}
	const heard = (event: StorageEvent): void => {
		if (event.storageArea !== local || event.key !== TABS_KEY || event.newValue === null) {
			return;
		}
		try {
			receive(JSON.parse(event.newValue));
		} catch {
			// Not a message.
		}
	};
	window.addEventListener('storage', heard);
	return {
		post: (message) => {
			// A nonce, so a message the same as the last still changes the value, and the others hear it.
			local.setItem(TABS_KEY, JSON.stringify({ ...message, n: randomId(window.crypto) }));
			local.removeItem(TABS_KEY);
		},
		close: () => window.removeEventListener('storage', heard)
	};
}

/**
 * The guard's environment in `window`: its session's storage, the line of {@link openLine}, or `open` in its place, and
 * the document's `performance.timeOrigin`; `null` in a frame, where the page shares the tab with the one around it, or
 * without session storage.
 */
export function tabEnvironment(window: Window & typeof globalThis, open?: OpenTabLine): TabEnvironment | null {
	try {
		if (window.parent !== window) {
			return null;
		}
		const storage = window.sessionStorage;
		if (!storage) {
			return null;
		}
		return {
			storage,
			open: open ?? ((receive) => openLine(window, receive)),
			born: window.performance.timeOrigin,
			random: () => randomId(window.crypto)
		};
	} catch {
		return null;
	}
}
