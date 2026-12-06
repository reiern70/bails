/*
 * The date pickers of antilia-widgets, rendered on the server (#229): Bails' own module, written anew, with no code of
 * Advanced Widgets. Apache-2.0.
 *
 * The server writes each date picker whole, [data-antilia-datepicker]: the <input> the form sends, of type date or
 * datetime-local, holding the date as ISO text; the field, the box that shows the date as the page's language writes
 * it and the button that opens the calendar; the calendar, a dialog, hidden, with its header, its body, empty, its
 * clock for a time and its buttons; and a <template> of the parts this module copies, with the names of the months
 * and the days, each the text of an <li>. The wrapper holds what the calendar needs of the language, each a data-*
 * attribute: the pattern of a date, the words of the morning and the afternoon, the first day of the week, the name
 * of a day, the titles, the labels of the header's buttons, the first and last dates, the minutes' step.
 *
 * The dates are days of the calendar, and times of them, with no time zone: this module counts them in whole days,
 * never through Date, but to read today from the user's clock. It follows the date picker dialog of the ARIA
 * Authoring Practices: the button, or Alt+ArrowDown in the box, opens the calendar with the focus on the day chosen,
 * else today, else the first that can be chosen; the arrows move by a day and a week, Home and End to the week's
 * first and last day, Page Up and Page Down by a month, and with Shift by a year; Enter and Space choose; Escape closes
 * it, giving the focus back to the box; Tab and Shift+Tab go round its buttons. The title, read as it changes, shows
 * the months of the year, then twelve years. The days out of the first and last dates are not chosen. A picker of a
 * time keeps the calendar open as a day is chosen, for its clock; Close closes it.
 *
 * What is typed into the box is read, as it is left or by Enter, as the pattern writes a date: its numbers in the
 * pattern's order, a year of two digits in this century, and the word of the afternoon; text that is no date empties
 * the field, and a date out of the range shows invalid, which the server refuses. Enter that reads typed text sends no
 * form: it does once the box shows the date. The <input> sends its input and
 * change events as the browser's own would, so a form and the server's on_update take it as from any field; the box's
 * and the clock's own events go no further than this module. The <input> is kept out of sight and out of the
 * keyboard's way, and a <label> that names it gives the box its name and the focus, and the calendar its name.
 *
 * It writes no markup: it sets attributes and classes, text with textContent, the calendar's place through the
 * CSSOM, and copies the template's parts. A MutationObserver on each date picker restores, idempotently, what an
 * update takes away: the calendar open, its view and its day, what was typed and its place. A change the server
 * refuses leaves the date picker as the server last took it. Without the client, the date pickers still open and
 * choose, and a form sends them; without script, they are their <input>s. What it shares with the other modules, the
 * build puts into it from shared/listbox.ts.
 */

import { type Changes, changed, copied, follow, named, set, settled, style } from './shared/listbox.ts';

/** The attribute of a date picker's wrapper. */
const HOST = 'data-antilia-datepicker';

/** The attributes of the wrapper that hold what the calendar needs of the language and its dates. */
const PATTERN = 'data-pattern';
const AM = 'data-am';
const PM = 'data-pm';
const STEP = 'data-step';
const FIRST_DAY = 'data-first-day';
const MIN = 'data-min';
const MAX = 'data-max';
const DAY_LABEL = 'data-day-label';
const MONTH_TITLE = 'data-month-title';
const YEARS_TITLE = 'data-years-title';
const OUTSIDE_CLASS = 'data-outside-class';

/** The classes of the parts. */
const NATIVE = 'antilia-datepicker-native';
const FIELD = 'antilia-datepicker-field';
const TEXT = 'antilia-datepicker-text';
const TOGGLE = 'antilia-datepicker-toggle';
const POPUP = 'antilia-datepicker-popup';
const PREVIOUS = 'antilia-datepicker-previous';
const TITLE = 'antilia-datepicker-title';
const NEXT = 'antilia-datepicker-next';
const BODY = 'antilia-datepicker-body';
const DAY = 'antilia-datepicker-day';
const MONTH = 'antilia-datepicker-month';
const YEAR = 'antilia-datepicker-year';
const HOUR = 'antilia-datepicker-hour';
const MINUTE = 'antilia-datepicker-minute';
const PERIOD = 'antilia-datepicker-period';
const TODAY = 'antilia-datepicker-today';
const CLEAR = 'antilia-datepicker-clear';
const CLOSE = 'antilia-datepicker-close';

/** The classes of the wrapper: a picker of a time, with its calendar open, above the field, with a refused date. */
const TIME = 'antilia-datepicker-time';
const OPEN = 'antilia-datepicker-open';
const UP = 'antilia-datepicker-up';
const INVALID = 'antilia-datepicker-invalid';

/** The class of the calendar in the top layer, placed by this module. */
const RAISED = 'antilia-datepicker-raised';

/** The parts of the template, in its order. */
const PART_DAYS = 0;
const PART_MONTHS = 1;
const PART_MONTH = 2;
const PART_YEARS = 3;
const PART_YEAR = 4;

/** The pixels kept between the calendar and the window's edges, and between the field and the calendar. */
const MARGIN = 8;
const GAP = 4;

/** The years the calendar shows at once, and the columns of its months and years. */
const YEARS = 12;
const COLUMNS = 3;

/** The weeks the calendar of a month shows: always six, so it keeps its height. */
const WEEKS = 6;

/** The first and the last day the calendar knows. */
const FIRST: Day = { year: 1, month: 1, day: 1 };
const LAST: Day = { year: 9999, month: 12, day: 31 };

/** The tokens of a pattern, the longest first. */
const TOKENS = ['yyyy', 'MM', 'dd', 'HH', 'hh', 'mm', 'a'] as const;

/** The attributes an update may change that this module sets or reads. */
const WATCHED = [
	'hidden',
	'class',
	'style',
	'value',
	'tabindex',
	'disabled',
	'aria-hidden',
	'aria-label',
	'aria-labelledby',
	'aria-expanded',
	'aria-invalid',
	'id',
	HOST,
	MIN,
	MAX
];

/** A day of the calendar. */
interface Day {
	year: number;
	month: number;
	day: number;
}

/** A day and a time of it. */
interface Moment extends Day {
	hour: number;
	minute: number;
	second: number;
}

/** What the calendar shows: the days of a month, the months of a year, or twelve years. */
type View = 'days' | 'months' | 'years';

/** The parts of a date picker. */
interface Parts {
	input: HTMLInputElement;
	field: HTMLElement;
	text: HTMLInputElement;
	toggle: HTMLButtonElement;
	popup: HTMLElement;
	previous: HTMLButtonElement;
	title: HTMLButtonElement;
	next: HTMLButtonElement;
	body: HTMLElement;
	hour: HTMLInputElement | null;
	minute: HTMLInputElement | null;
	period: HTMLButtonElement | null;
	template: HTMLTemplateElement | null;
}

/** What this module keeps of a date picker. */
interface Memory extends Changes {
	/** Whether its calendar is open, and what it shows. */
	open: boolean;
	view: View;
	/** The day that has the focus in the calendar, whose month or year it shows. */
	focus: Day;
	/** What the box holds, as typed. */
	text: string;
	/** What the box had for the date the field holds, as the server or this module wrote it: typed text is read when it
	 * differs. */
	written: string;
	/** What the clock holds, and whether it is the afternoon. */
	hour: string;
	minute: string;
	pm: boolean;
	/** Whether the date typed is out of the range. */
	outside: boolean;
	/** The value of the <input> as the server wrote it, and whether the server refused it. */
	renderedValue: string | null;
	renderedInvalid: boolean;
}

/** What this module keeps of the date pickers, by the id of their elements, or by the elements without one. */
const memories = new Map<string | HTMLElement, Memory>();

/** The bodies this module drew, each with what it drew. */
const drawn = new WeakMap<HTMLElement, string>();

/** The date picker whose calendar is open, if any: one at a time. */
let current: HTMLElement | null = null;

function keyOf(host: HTMLElement): string | HTMLElement {
	return host.id || host;
}

/** The date picker `element` is in, if any. */
function hostOf(element: Element | null): HTMLElement | null {
	return element?.closest<HTMLElement>(`[${HOST}]`) ?? null;
}

function partsOf(host: HTMLElement): Parts | null {
	const input = host.querySelector<HTMLInputElement>(`:scope > input.${NATIVE}`);
	const field = host.querySelector<HTMLElement>(`:scope > .${FIELD}`);
	const text = field?.querySelector<HTMLInputElement>(`:scope > input.${TEXT}`) ?? null;
	const toggle = field?.querySelector<HTMLButtonElement>(`:scope > button.${TOGGLE}`) ?? null;
	const popup = host.querySelector<HTMLElement>(`:scope > .${POPUP}`);
	const previous = popup?.querySelector<HTMLButtonElement>(`button.${PREVIOUS}`) ?? null;
	const title = popup?.querySelector<HTMLButtonElement>(`button.${TITLE}`) ?? null;
	const next = popup?.querySelector<HTMLButtonElement>(`button.${NEXT}`) ?? null;
	const body = popup?.querySelector<HTMLElement>(`.${BODY}`) ?? null;
	if (!input || !field || !text || !toggle || !popup || !previous || !title || !next || !body) {
		return null;
	}
	return {
		input,
		field,
		text,
		toggle,
		popup,
		previous,
		title,
		next,
		body,
		hour: popup.querySelector<HTMLInputElement>(`input.${HOUR}`),
		minute: popup.querySelector<HTMLInputElement>(`input.${MINUTE}`),
		period: popup.querySelector<HTMLButtonElement>(`button.${PERIOD}`),
		template: host.querySelector<HTMLTemplateElement>(':scope > template')
	};
}

function memoryOf(host: HTMLElement): Memory {
	const key = keyOf(host);
	let memory = memories.get(key);
	if (!memory) {
		const parts = partsOf(host);
		memory = {
			open: false,
			view: 'days',
			focus: today(),
			text: parts?.text.value ?? '',
			written: parts?.text.value ?? '',
			hour: '',
			minute: '',
			pm: false,
			outside: false,
			renderedValue: null,
			renderedInvalid: false,
			accepted: parts ? [parts.input.value] : [],
			pending: 0,
			refused: false
		};
		memories.set(key, memory);
	}
	return memory;
}

// The days, counted without Date.

/** The days of `month` of `year`. */
function daysIn(year: number, month: number): number {
	if (month === 2) {
		return year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0) ? 29 : 28;
	}
	return [4, 6, 9, 11].includes(month) ? 30 : 31;
}

/** The number of `day`: the days from 1970-01-01, as a proleptic Gregorian calendar counts them. */
function ordinal(day: Day): number {
	const year = day.year - (day.month <= 2 ? 1 : 0);
	const era = Math.floor(year / 400);
	const ofEra = year - era * 400;
	const ofYear = Math.floor((153 * ((day.month + 9) % 12) + 2) / 5) + day.day - 1;
	const days = ofEra * 365 + Math.floor(ofEra / 4) - Math.floor(ofEra / 100) + ofYear;
	return era * 146097 + days - 719468;
}

/** The day of number `number`. */
function dayOf(number: number): Day {
	const shifted = number + 719468;
	const era = Math.floor(shifted / 146097);
	const days = shifted - era * 146097;
	const ofEra = Math.floor((days - Math.floor(days / 1460) + Math.floor(days / 36524) - Math.floor(days / 146096)) / 365);
	const ofYear = days - (365 * ofEra + Math.floor(ofEra / 4) - Math.floor(ofEra / 100));
	const shiftedMonth = Math.floor((5 * ofYear + 2) / 153);
	const month = shiftedMonth < 10 ? shiftedMonth + 3 : shiftedMonth - 9;
	return {
		year: ofEra + era * 400 + (month <= 2 ? 1 : 0),
		month,
		day: ofYear - Math.floor((153 * shiftedMonth + 2) / 5) + 1
	};
}

/** The day of the week of `day`, 0 for Sunday. */
function weekday(day: Day): number {
	return (((ordinal(day) + 4) % 7) + 7) % 7;
}

/** `day` moved by `days`, kept between the first and the last day the calendar knows. */
function addDays(day: Day, days: number): Day {
	return clamp(dayOf(ordinal(day) + days), FIRST, LAST);
}

/** `day` moved by `months`, on the same day or the month's last. */
function addMonths(day: Day, months: number): Day {
	const index = day.year * 12 + (day.month - 1) + months;
	const year = Math.floor(index / 12);
	const month = index - year * 12 + 1;
	if (year < FIRST.year) {
		return FIRST;
	}
	if (year > LAST.year) {
		return LAST;
	}
	return { year, month, day: Math.min(day.day, daysIn(year, month)) };
}

/** `day`, or the first or last of `from` and `to` it is before or after. */
function clamp(day: Day, from: Day, to: Day): Day {
	if (ordinal(day) < ordinal(from)) {
		return from;
	}
	return ordinal(day) > ordinal(to) ? to : day;
}

function sameDay(one: Day, other: Day): boolean {
	return one.year === other.year && one.month === other.month && one.day === other.day;
}

/** The seconds of `moment` from 1970-01-01, to compare. */
function seconds(moment: Moment): number {
	return ordinal(moment) * 86400 + moment.hour * 3600 + moment.minute * 60 + moment.second;
}

/** `number` of two digits, or of four. */
function digits(number: number, count = 2): string {
	return String(number).padStart(count, '0');
}

/** The ISO text of `moment`, as the <input> holds it: with its time when `time`, and its seconds when they are some. */
function iso(moment: Moment, time: boolean): string {
	const date = `${digits(moment.year, 4)}-${digits(moment.month)}-${digits(moment.day)}`;
	if (!time) {
		return date;
	}
	const second = moment.second === 0 ? '' : `:${digits(moment.second)}`;
	return `${date}T${digits(moment.hour)}:${digits(moment.minute)}${second}`;
}

/** The moment of the ISO text `text`, read strictly as the server reads it, with a time when `time`; null for none. */
function parseIso(text: string, time: boolean): Moment | null {
	const found = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2})(?::(\d{2}))?)?$/.exec(text);
	if (!found || (found[4] === undefined) === time) {
		return null;
	}
	const [year, month, day, hour, minute, second] = found.slice(1).map((part) => Number(part ?? '0'));
	if (year < 1 || month < 1 || month > 12 || day < 1 || day > daysIn(year, month)) {
		return null;
	}
	if (hour > 23 || minute > 59 || second > 59) {
		return null;
	}
	return { year, month, day, hour, minute, second };
}

/** Today, by the user's clock: the one moment this module reads from Date. */
function now(): Moment {
	const clock = new Date();
	return {
		year: clock.getFullYear(),
		month: clock.getMonth() + 1,
		day: clock.getDate(),
		hour: clock.getHours(),
		minute: clock.getMinutes(),
		second: 0
	};
}

function today(): Day {
	const { year, month, day } = now();
	return { year, month, day };
}

// The texts of the language.

/** Whether the date picker picks a time too. */
function isTime(host: HTMLElement): boolean {
	return host.classList.contains(TIME);
}

/** The first and the last moment the date picker takes, if it says them. */
function boundsOf(host: HTMLElement): [Moment | null, Moment | null] {
	const time = isTime(host);
	const read = (name: string): Moment | null => {
		const text = host.getAttribute(name);
		return text === null ? null : parseIso(text, time);
	};
	return [read(MIN), read(MAX)];
}

/** The first and the last day the calendar offers. */
function rangeOf(host: HTMLElement): [Day, Day] {
	const [min, max] = boundsOf(host);
	return [min ? clamp(min, FIRST, LAST) : FIRST, max ? clamp(max, FIRST, LAST) : LAST];
}

/** Whether `day` can be chosen. */
function offered(host: HTMLElement, day: Day): boolean {
	const [from, to] = rangeOf(host);
	return ordinal(day) >= ordinal(from) && ordinal(day) <= ordinal(to);
}

/** The names the server wrote into the template's list `name`. */
function names(parts: Parts, name: string): string[] {
	const list = parts.template?.content.querySelector(`ol[${name}]`);
	return list ? Array.from(list.children, (item) => item.textContent ?? '') : [];
}

/** `text` with each `{name}` in it standing for its value in `values`. */
function filled(text: string, values: Record<string, string>): string {
	return text.replace(/\{(\w+)\}/g, (whole, name: string) => values[name] ?? whole);
}

/** Calls `each` with the tokens of `pattern`, and its other characters. */
function walk(pattern: string, each: (token: string | null, literal: string) => void): void {
	let rest = pattern;
	while (rest !== '') {
		const token = TOKENS.find((candidate) => rest.startsWith(candidate));
		if (token) {
			each(token, '');
			rest = rest.slice(token.length);
		} else {
			const literal = Array.from(rest)[0];
			each(null, literal);
			rest = rest.slice(literal.length);
		}
	}
}

/** `moment` as the date picker's pattern writes it. */
function format(host: HTMLElement, moment: Moment): string {
	let out = '';
	walk(host.getAttribute(PATTERN) ?? '', (token, literal) => {
		switch (token) {
			case 'yyyy':
				out += digits(moment.year, 4);
				break;
			case 'MM':
				out += digits(moment.month);
				break;
			case 'dd':
				out += digits(moment.day);
				break;
			case 'HH':
				out += digits(moment.hour);
				break;
			case 'hh':
				out += digits(((moment.hour + 11) % 12) + 1);
				break;
			case 'mm':
				out += digits(moment.minute);
				break;
			case 'a':
				out += host.getAttribute(moment.hour < 12 ? AM : PM) ?? '';
				break;
			default:
				out += literal;
		}
	});
	return out;
}

/** The letters of `text`, without case or anything else: `p. m.` as `pm`. */
function letters(text: string): string {
	return text.normalize('NFD').replace(/[^\p{L}]/gu, '').toLocaleLowerCase();
}

/**
 * The moment typed in `text`, read as the pattern writes a date: its numbers in the pattern's order, a year of two
 * digits or fewer in this century, the minutes left out as 0, and the word of the morning or the afternoon wherever it
 * is; null for text that is no date.
 */
function parseTyped(host: HTMLElement, text: string): Moment | null {
	const time = isTime(host);
	const order: string[] = [];
	walk(host.getAttribute(PATTERN) ?? '', (token) => {
		if (token && token !== 'a') {
			order.push(token);
		}
	});
	const numbers = text.match(/\d+/g) ?? [];
	const words = letters(text);
	const am = letters(host.getAttribute(AM) ?? '');
	const pm = letters(host.getAttribute(PM) ?? '');
	const wanted = time ? [order.length - 1, order.length] : [order.length];
	if (!wanted.includes(numbers.length) || (words !== '' && words !== am && words !== pm)) {
		return null;
	}
	const moment: Moment = { year: 0, month: 0, day: 0, hour: 0, minute: 0, second: 0 };
	order.forEach((token, at) => {
		const number = numbers[at];
		if (number === undefined) {
			return;
		}
		const value = Number(number);
		switch (token) {
			case 'yyyy':
				moment.year = number.length <= 2 ? 2000 + value : value;
				break;
			case 'MM':
				moment.month = value;
				break;
			case 'dd':
				moment.day = value;
				break;
			case 'mm':
				moment.minute = value;
				break;
			default:
				moment.hour = value;
		}
	});
	if (words !== '' && words === pm && moment.hour >= 1 && moment.hour <= 12) {
		moment.hour = (moment.hour % 12) + 12;
	} else if (words !== '' && words === am && moment.hour >= 1 && moment.hour <= 12) {
		moment.hour %= 12;
	} else if (words !== '') {
		return null;
	}
	return parseIso(iso(moment, time), time);
}

// The date picker as it shows.

/** The moment the <input> holds, if any. */
function valueOf(host: HTMLElement, parts: Parts): Moment | null {
	return parseIso(parts.input.value, isTime(host));
}

/** The minute of the clock the date picker steps by. */
function stepOf(host: HTMLElement): number {
	const step = Number(host.getAttribute(STEP) ?? '1');
	return Number.isInteger(step) && step >= 1 && step <= 59 ? step : 1;
}

/** The moment of the clock's day `day`, its hour and minute, or the time now, at the minutes' step, when it has none. */
function onClock(host: HTMLElement, memory: Memory, day: Day): Moment {
	const twelve = memory.hour !== '' && host.querySelector(`button.${PERIOD}`) !== null;
	let hour = Number(memory.hour);
	let minute = Number(memory.minute);
	if (memory.hour === '' || !Number.isInteger(hour) || !Number.isInteger(minute)) {
		const time = now();
		const step = stepOf(host);
		const rounded = Math.round(time.minute / step) * step;
		hour = time.hour + Math.floor(rounded / 60);
		minute = rounded % 60;
		if (hour > 23) {
			hour = 23;
			minute = 59 - (59 % step);
		}
	} else if (twelve) {
		hour = (hour % 12) + (memory.pm ? 12 : 0);
	}
	return { ...day, hour: Math.min(Math.max(hour, 0), 23), minute: Math.min(Math.max(minute, 0), 59), second: 0 };
}

/** Sets the clock of the memory to `moment`'s time. */
function clockOf(host: HTMLElement, memory: Memory, moment: Moment | null): void {
	const twelve = host.querySelector(`button.${PERIOD}`) !== null;
	if (!moment) {
		memory.hour = '';
		memory.minute = '';
		memory.pm = false;
		return;
	}
	memory.hour = String(twelve ? ((moment.hour + 11) % 12) + 1 : moment.hour);
	memory.minute = digits(moment.minute);
	memory.pm = moment.hour >= 12;
}

/** Whether `moment` is out of the date picker's range. */
function outOfRange(host: HTMLElement, moment: Moment): boolean {
	const [min, max] = boundsOf(host);
	return (min !== null && seconds(moment) < seconds(min)) || (max !== null && seconds(moment) > seconds(max));
}

/**
 * Writes `moment` into the <input> as ISO text, and into the box as the pattern writes it, or empties them for null;
 * the <input> sends its events when its value changed.
 */
function write(host: HTMLElement, parts: Parts, moment: Moment | null): void {
	const memory = memoryOf(host);
	const value = moment ? iso(moment, isTime(host)) : '';
	memory.text = moment ? format(host, moment) : '';
	memory.written = memory.text;
	memory.outside = moment !== null && outOfRange(host, moment);
	if (isTime(host)) {
		clockOf(host, memory, moment);
	}
	const change = parts.input.value !== value;
	if (change) {
		parts.input.value = value;
	}
	restore(host);
	if (change) {
		changed(parts.input);
	}
}

/** Shows the date picker as this module keeps it. */
function restore(host: HTMLElement): void {
	const parts = partsOf(host);
	if (!parts) {
		return;
	}
	const memory = memoryOf(host);
	const { input, text, toggle, popup } = parts;
	if (memory.renderedValue !== input.defaultValue) {
		// The server wrote the date picker: its date is the one it took, and the one a form reset gives back.
		memory.renderedValue = input.defaultValue;
		memory.renderedInvalid = host.classList.contains(INVALID) && !memory.outside;
		memory.text = text.defaultValue;
		memory.written = text.defaultValue;
		memory.outside = false;
		if (isTime(host)) {
			clockOf(host, memory, valueOf(host, parts));
		}
		if (memory.pending === 0) {
			memory.accepted = [input.value];
		}
	}
	set(input, 'tabindex', '-1');
	set(input, 'aria-hidden', 'true');
	named(Array.from(input.labels ?? []), host, [text, popup]);
	if (text.value !== memory.text) {
		text.value = memory.text;
	}
	const invalid = memory.renderedInvalid || memory.outside;
	if (host.classList.contains(INVALID) !== invalid) {
		host.classList.toggle(INVALID, invalid);
	}
	set(text, 'aria-invalid', invalid ? 'true' : null);
	const open = memory.open && !text.disabled && host.isConnected;
	if (!open && memory.open) {
		memory.open = false;
		if (current === host) {
			current = null;
		}
	}
	if (host.classList.contains(OPEN) !== open) {
		host.classList.toggle(OPEN, open);
	}
	set(toggle, 'aria-expanded', open ? 'true' : 'false');
	if (open) {
		draw(host, parts, memory);
		drawClock(host, parts, memory);
		// Today, or now, is not offered out of the range.
		const button = popup.querySelector<HTMLButtonElement>(`button.${TODAY}`);
		const off = !offered(host, today());
		if (button && button.disabled !== off) {
			button.disabled = off;
		}
		showPopup(host, parts, true);
		// The focus a redraw or an update took away goes back to the calendar's day, once a move of the focus, in which
		// a field's change comes while nothing has the focus, is over.
		queueMicrotask(() => {
			const active = document.activeElement;
			const again = partsOf(host);
			if (again && memory.open && current === host && (active === null || active === document.body)) {
				focusActive(again);
			}
		});
	} else {
		showPopup(host, parts, false);
	}
	settled(host);
}

/** Shows the calendar in the top layer and places it at the field, or hides it and takes away its place. */
function showPopup(host: HTMLElement, parts: Parts, open: boolean): void {
	const { popup } = parts;
	if (!open) {
		if (popup.hasAttribute('popover') && popup.matches(':popover-open')) {
			popup.hidePopover();
		}
		if (!popup.hidden) {
			popup.hidden = true;
		}
		if (popup.classList.contains(RAISED)) {
			popup.classList.remove(RAISED);
		}
		style(popup, 'left', null);
		style(popup, 'top', null);
		if (host.classList.contains(UP)) {
			host.classList.remove(UP);
		}
		return;
	}
	if (popup.hidden) {
		popup.hidden = false;
	}
	if (popup.hasAttribute('popover') && !popup.matches(':popover-open')) {
		popup.showPopover();
	}
	if (!popup.classList.contains(RAISED)) {
		popup.classList.add(RAISED);
	}
	placePopup(host, parts);
}

/** Places the open calendar under the field, or above it where there is more room, inside the window. */
function placePopup(host: HTMLElement, parts: Parts): void {
	const field = parts.field.getBoundingClientRect();
	const box = parts.popup.getBoundingClientRect();
	const below = window.innerHeight - field.bottom - GAP - MARGIN;
	const above = field.top - GAP - MARGIN;
	const up = box.height > below && above > below;
	const top = up ? Math.max(MARGIN, field.top - GAP - box.height) : field.bottom + GAP;
	const left = Math.max(MARGIN, Math.min(field.left, window.innerWidth - MARGIN - box.width));
	style(parts.popup, 'left', `${left}px`);
	style(parts.popup, 'top', `${top}px`);
	if (host.classList.contains(UP) !== up) {
		host.classList.toggle(UP, up);
	}
}

/** Draws what the calendar shows, unless it shows it already: the days of a month, the months, or the years. */
function draw(host: HTMLElement, parts: Parts, memory: Memory): void {
	const value = valueOf(host, parts);
	const day = today();
	const [from, to] = rangeOf(host);
	const key = [
		memory.view,
		iso({ ...memory.focus, hour: 0, minute: 0, second: 0 }, false),
		parts.input.value,
		iso({ ...day, hour: 0, minute: 0, second: 0 }, false),
		ordinal(from),
		ordinal(to)
	].join(' ');
	if (drawn.get(parts.body) === key && parts.body.firstElementChild) {
		return;
	}
	drawn.set(parts.body, key);
	set(parts.body, 'data-view', memory.view);
	if (memory.view === 'days') {
		drawDays(host, parts, memory, value, day);
	} else if (memory.view === 'months') {
		drawMonths(host, parts, memory, value);
	} else {
		drawYears(host, parts, memory, value);
	}
}

/** Sets the header: its title, and the labels of its buttons and of the title. */
function header(parts: Parts, host: HTMLElement, title: string, previous: string, next: string, choose: string | null) {
	if (parts.title.textContent !== title) {
		parts.title.textContent = title;
	}
	const label = (button: HTMLButtonElement, name: string) => {
		const text = host.getAttribute(name) ?? '';
		set(button, 'aria-label', text);
		set(button, 'title', text);
	};
	label(parts.previous, previous);
	label(parts.next, next);
	set(parts.title, 'title', choose === null ? null : (host.getAttribute(choose) ?? ''));
	parts.title.disabled = choose === null;
}

/** The title of the month of `day`. */
function monthTitle(host: HTMLElement, parts: Parts, day: Day): string {
	return filled(host.getAttribute(MONTH_TITLE) ?? '{month} {year}', {
		month: names(parts, 'data-months')[day.month - 1] ?? String(day.month),
		year: String(day.year)
	});
}

/** Draws the days of the month of the day that has the focus, six weeks from the week of its first day. */
function drawDays(host: HTMLElement, parts: Parts, memory: Memory, value: Moment | null, present: Day): void {
	const focus = memory.focus;
	header(parts, host, monthTitle(host, parts, focus), 'data-previous-month', 'data-next-month', 'data-choose-month');
	const table = copied(parts.template, PART_DAYS);
	const headRow = table?.querySelector('thead tr');
	const heading = headRow?.querySelector('th');
	const body = table?.querySelector('tbody');
	const row = body?.querySelector('tr');
	const cell = row?.querySelector('td');
	if (!table || !headRow || !heading || !body || !row || !cell) {
		parts.body.replaceChildren();
		return;
	}
	heading.remove();
	cell.remove();
	row.remove();
	set(table, 'aria-labelledby', parts.title.id || null);
	const first = Number(host.getAttribute(FIRST_DAY) ?? '0');
	const long = names(parts, 'data-weekdays');
	const short = names(parts, 'data-weekdays-short');
	const months = names(parts, 'data-months');
	for (let at = 0; at < 7; at += 1) {
		const day = (first + at) % 7;
		const th = heading.cloneNode(true) as HTMLElement;
		th.setAttribute('abbr', long[day] ?? '');
		th.textContent = short[day] ?? '';
		headRow.append(th);
	}
	const outside = (host.getAttribute(OUTSIDE_CLASS) ?? '').split(/\s+/).filter((name) => name !== '');
	const label = host.getAttribute(DAY_LABEL) ?? '{weekday} {day} {month} {year}';
	const start = { year: focus.year, month: focus.month, day: 1 };
	let day = addDays(start, -((weekday(start) - first + 7) % 7));
	for (let week = 0; week < WEEKS; week += 1) {
		const tr = row.cloneNode(false) as HTMLElement;
		for (let at = 0; at < 7; at += 1) {
			const td = cell.cloneNode(true) as HTMLElement;
			const button = td.querySelector('button');
			if (!button) {
				continue;
			}
			const chosen = value !== null && sameDay(value, day);
			button.setAttribute('data-value', iso({ ...day, hour: 0, minute: 0, second: 0 }, false));
			button.setAttribute(
				'aria-label',
				filled(label, {
					weekday: long[weekday(day)] ?? '',
					day: String(day.day),
					month: months[day.month - 1] ?? '',
					year: String(day.year)
				})
			);
			button.textContent = String(day.day);
			button.tabIndex = sameDay(day, focus) ? 0 : -1;
			button.setAttribute('aria-pressed', chosen ? 'true' : 'false');
			td.setAttribute('aria-selected', chosen ? 'true' : 'false');
			if (sameDay(day, present)) {
				button.setAttribute('aria-current', 'date');
			}
			if (day.month !== focus.month) {
				button.classList.add(...outside);
			}
			if (!offered(host, day)) {
				button.setAttribute('aria-disabled', 'true');
			}
			tr.append(td);
			day = dayOf(ordinal(day) + 1);
		}
		body.append(tr);
	}
	parts.body.replaceChildren(table);
}

/** Draws the months of the year of the day that has the focus. */
function drawMonths(host: HTMLElement, parts: Parts, memory: Memory, value: Moment | null): void {
	const focus = memory.focus;
	header(parts, host, String(focus.year), 'data-previous-year', 'data-next-year', 'data-choose-year');
	const box = copied(parts.template, PART_MONTHS);
	const proto = copied(parts.template, PART_MONTH);
	if (!box || !proto) {
		parts.body.replaceChildren();
		return;
	}
	const short = names(parts, 'data-months-short');
	const [from, to] = rangeOf(host);
	for (let month = 1; month <= 12; month += 1) {
		const button = proto.cloneNode(true) as HTMLElement;
		const first = { year: focus.year, month, day: 1 };
		const last = { year: focus.year, month, day: daysIn(focus.year, month) };
		button.setAttribute('data-value', String(month));
		button.setAttribute('aria-label', monthTitle(host, parts, first));
		button.textContent = short[month - 1] ?? String(month);
		button.tabIndex = month === focus.month ? 0 : -1;
		button.setAttribute('aria-pressed', value?.year === focus.year && value.month === month ? 'true' : 'false');
		if (ordinal(last) < ordinal(from) || ordinal(first) > ordinal(to)) {
			button.setAttribute('aria-disabled', 'true');
		}
		box.append(button);
	}
	parts.body.replaceChildren(box);
}

/** The first of the twelve years the calendar shows with `year`. */
function firstYear(year: number): number {
	return year - ((year - 1) % YEARS);
}

/** Draws the twelve years around the year of the day that has the focus. */
function drawYears(host: HTMLElement, parts: Parts, memory: Memory, value: Moment | null): void {
	const focus = memory.focus;
	const start = firstYear(focus.year);
	const end = Math.min(start + YEARS - 1, LAST.year);
	const title = filled(host.getAttribute(YEARS_TITLE) ?? '{first} – {last}', {
		first: String(start),
		last: String(end)
	});
	header(parts, host, title, 'data-previous-years', 'data-next-years', null);
	const box = copied(parts.template, PART_YEARS);
	const proto = copied(parts.template, PART_YEAR);
	if (!box || !proto) {
		parts.body.replaceChildren();
		return;
	}
	const [from, to] = rangeOf(host);
	for (let year = start; year <= end; year += 1) {
		const button = proto.cloneNode(true) as HTMLElement;
		button.setAttribute('data-value', String(year));
		button.textContent = String(year);
		button.tabIndex = year === focus.year ? 0 : -1;
		button.setAttribute('aria-pressed', value?.year === year ? 'true' : 'false');
		if (year < from.year || year > to.year) {
			button.setAttribute('aria-disabled', 'true');
		}
		box.append(button);
	}
	parts.body.replaceChildren(box);
}

/** Sets the clock of a picker of a time as the memory keeps it. */
function drawClock(host: HTMLElement, parts: Parts, memory: Memory): void {
	if (parts.hour && document.activeElement !== parts.hour && parts.hour.value !== memory.hour) {
		parts.hour.value = memory.hour;
	}
	if (parts.minute && document.activeElement !== parts.minute && parts.minute.value !== memory.minute) {
		parts.minute.value = memory.minute;
	}
	if (parts.period) {
		const word = host.getAttribute(memory.pm ? PM : AM) ?? '';
		if (parts.period.textContent !== word) {
			parts.period.textContent = word;
		}
		set(parts.period, 'data-pm', memory.pm ? 'true' : 'false');
	}
}

/** Gives the focus to the day, month or year of the calendar that has it. */
function focusActive(parts: Parts): void {
	parts.body.querySelector<HTMLElement>('[tabindex="0"]')?.focus({ preventScroll: true });
}

/**
 * Opens the calendar of the date picker, on the day chosen, else today, else the first day it offers; the clock of a
 * picker of a time on its time, else the time now.
 */
function open(host: HTMLElement): void {
	const parts = partsOf(host);
	if (!parts || parts.text.disabled) {
		return;
	}
	if (current && current !== host) {
		close(current, false);
	}
	const memory = memoryOf(host);
	const [from, to] = rangeOf(host);
	const value = valueOf(host, parts);
	memory.focus = clamp(value ?? today(), from, to);
	memory.view = 'days';
	memory.open = true;
	// The clock of a picker of a time with no date shows the time now, at the minutes' step.
	if (isTime(host)) {
		clockOf(host, memory, value ?? onClock(host, { ...memory, hour: '' }, memory.focus));
	}
	current = host;
	restore(host);
	focusActive(parts);
}

/** Closes the calendar of the date picker, and gives the focus back to its box if `focus`. */
function close(host: HTMLElement, focus: boolean): void {
	const memory = memoryOf(host);
	memory.open = false;
	if (current === host) {
		current = null;
	}
	restore(host);
	const parts = focus ? partsOf(host) : null;
	if (parts && !parts.text.disabled) {
		parts.text.focus({ preventScroll: true });
	}
}

/** Moves the focus of the calendar to `day`, within the days it offers in the days' view, and draws it. */
function moveTo(host: HTMLElement, parts: Parts, day: Day): void {
	const memory = memoryOf(host);
	memory.focus = clamp(day, FIRST, LAST);
	restore(host);
	focusActive(parts);
}

/** Chooses `day`: a picker of a date closes, one of a time keeps its calendar open for the clock. */
function chooseDay(host: HTMLElement, parts: Parts, day: Day): void {
	if (!offered(host, day)) {
		return;
	}
	const memory = memoryOf(host);
	memory.focus = day;
	if (!isTime(host)) {
		write(host, parts, { ...day, hour: 0, minute: 0, second: 0 });
		close(host, true);
		return;
	}
	write(host, parts, onClock(host, memory, day));
	parts.hour?.focus({ preventScroll: true });
}

/**
 * Reads what was typed into the box, and writes the date it is, or empties the field for text that is none; whether
 * the box held other text than the date's.
 */
function commitTyped(host: HTMLElement, parts: Parts): boolean {
	const memory = memoryOf(host);
	const typed = parts.text.value.trim();
	if (typed === memory.written) {
		return false;
	}
	write(host, parts, typed === '' ? null : parseTyped(host, typed));
	return true;
}

/** Reads the clock of a picker of a time, and writes its time with the day chosen, or the day of the calendar. */
function commitClock(host: HTMLElement, parts: Parts): void {
	const memory = memoryOf(host);
	memory.hour = parts.hour?.value ?? '';
	memory.minute = parts.minute?.value ?? '';
	if (memory.hour === '') {
		return;
	}
	const day = valueOf(host, parts) ?? memory.focus;
	write(host, parts, onClock(host, memory, day));
}

/** The calendar's elements the focus goes round, in their order. */
function focusables(parts: Parts): HTMLElement[] {
	return Array.from(parts.popup.querySelectorAll<HTMLButtonElement | HTMLInputElement>('button, input')).filter(
		(element) => !element.disabled && element.tabIndex >= 0 && element.getClientRects().length > 0
	);
}

/** The keys of the calendar's days, months and years. */
function bodyKey(event: KeyboardEvent, host: HTMLElement, parts: Parts, target: HTMLElement): boolean {
	const memory = memoryOf(host);
	const focus = memory.focus;
	if (memory.view === 'days' && target.classList.contains(DAY)) {
		const first = Number(host.getAttribute(FIRST_DAY) ?? '0');
		const offset = (weekday(focus) - first + 7) % 7;
		const moves: Record<string, () => Day> = {
			ArrowLeft: () => addDays(focus, -1),
			ArrowRight: () => addDays(focus, 1),
			ArrowUp: () => addDays(focus, -7),
			ArrowDown: () => addDays(focus, 7),
			Home: () => addDays(focus, -offset),
			End: () => addDays(focus, 6 - offset),
			PageUp: () => addMonths(focus, event.shiftKey ? -12 : -1),
			PageDown: () => addMonths(focus, event.shiftKey ? 12 : 1)
		};
		const move = moves[event.key];
		if (move) {
			moveTo(host, parts, move());
			return true;
		}
		if (event.key === 'Enter' || event.key === ' ') {
			const day = parseIso(target.getAttribute('data-value') ?? '', false);
			if (day) {
				chooseDay(host, parts, day);
			}
			return true;
		}
		return false;
	}
	const months = memory.view === 'months' && target.classList.contains(MONTH);
	const years = memory.view === 'years' && target.classList.contains(YEAR);
	if (!months && !years) {
		return false;
	}
	const by: Record<string, number> = {
		ArrowLeft: -1,
		ArrowRight: 1,
		ArrowUp: -COLUMNS,
		ArrowDown: COLUMNS,
		PageUp: months ? -12 : -YEARS,
		PageDown: months ? 12 : YEARS
	};
	if (by[event.key] !== undefined) {
		moveTo(host, parts, months ? addMonths(focus, by[event.key]) : addMonths(focus, by[event.key] * 12));
		return true;
	}
	if (event.key === 'Home' || event.key === 'End') {
		const end = event.key === 'End';
		moveTo(
			host,
			parts,
			months
				? { year: focus.year, month: end ? 12 : 1, day: Math.min(focus.day, daysIn(focus.year, end ? 12 : 1)) }
				: addMonths(focus, ((end ? firstYear(focus.year) + YEARS - 1 : firstYear(focus.year)) - focus.year) * 12)
		);
		return true;
	}
	if (event.key === 'Enter' || event.key === ' ') {
		pick(host, parts, target);
		return true;
	}
	return false;
}

/** Takes the month or the year `button` and shows the days of the month, or the months of the year. */
function pick(host: HTMLElement, parts: Parts, button: HTMLElement): void {
	if (button.getAttribute('aria-disabled') === 'true') {
		return;
	}
	const memory = memoryOf(host);
	const number = Number(button.getAttribute('data-value'));
	if (button.classList.contains(MONTH)) {
		memory.focus = addMonths(memory.focus, number - memory.focus.month);
		memory.view = 'days';
	} else {
		memory.focus = addMonths(memory.focus, (number - memory.focus.year) * 12);
		memory.view = 'months';
	}
	const [from, to] = rangeOf(host);
	if (memory.view === 'days') {
		memory.focus = clamp(memory.focus, from, to);
	}
	restore(host);
	focusActive(parts);
}

/** Moves the calendar by a month, a year or twelve years, as it shows, before or after. */
function turn(host: HTMLElement, forward: boolean): void {
	const memory = memoryOf(host);
	const months = memory.view === 'days' ? 1 : memory.view === 'months' ? 12 : YEARS * 12;
	memory.focus = addMonths(memory.focus, forward ? months : -months);
	restore(host);
}

document.addEventListener('keydown', (event) => {
	if (event.defaultPrevented || event.isComposing) {
		return;
	}
	const target = event.target instanceof HTMLElement ? event.target : null;
	const host = hostOf(target);
	const parts = host && partsOf(host);
	if (!host || !parts || !target || parts.text.disabled) {
		return;
	}
	const memory = memoryOf(host);
	if (target === parts.text) {
		if (event.key === 'ArrowDown' && event.altKey) {
			event.preventDefault();
			commitTyped(host, parts);
			open(host);
		} else if (event.key === 'Escape' && memory.open) {
			event.preventDefault();
			close(host, false);
		} else if (event.key === 'Enter' && commitTyped(host, parts)) {
			// Enter takes what was typed, and shows it written; it sends the form only once the box shows the date.
			event.preventDefault();
		}
		return;
	}
	if (!memory.open || !parts.popup.contains(target)) {
		return;
	}
	if (event.key === 'Escape') {
		event.preventDefault();
		close(host, true);
		return;
	}
	if (event.key === 'Tab' && !event.altKey && !event.ctrlKey && !event.metaKey) {
		const all = focusables(parts);
		const at = all.indexOf(target);
		if (all.length > 0) {
			event.preventDefault();
			const next = event.shiftKey ? (at <= 0 ? all.length - 1 : at - 1) : (at + 1) % all.length;
			all[next].focus({ preventScroll: true });
		}
		return;
	}
	if ((target === parts.hour || target === parts.minute) && event.key === 'Enter') {
		event.preventDefault();
		commitClock(host, parts);
		return;
	}
	if (parts.body.contains(target) && bodyKey(event, host, parts, target)) {
		event.preventDefault();
	}
});

// The box and the clock are this module's own: their input and change events are not the date picker's, so they go
// no further than the document, where the client would send them as the date picker's events.
for (const type of ['input', 'change']) {
	document.addEventListener(
		type,
		(event) => {
			const target = event.target;
			if (
				!(target instanceof HTMLInputElement) ||
				!(target.classList.contains(TEXT) || target.classList.contains(HOUR) || target.classList.contains(MINUTE))
			) {
				return;
			}
			const host = hostOf(target);
			const parts = host && partsOf(host);
			if (!host || !parts || ![parts.text, parts.hour, parts.minute].includes(target)) {
				return;
			}
			event.stopPropagation();
			if (type !== 'change') {
				if (target === parts.text) {
					memoryOf(host).text = target.value;
				}
				return;
			}
			if (target === parts.text) {
				commitTyped(host, parts);
			} else {
				commitClock(host, parts);
			}
		},
		true
	);
}

document.addEventListener('click', (event) => {
	const target = event.target instanceof Element ? event.target : null;
	const host = hostOf(target);
	const parts = host && partsOf(host);
	if (!host || !parts || !target || parts.text.disabled) {
		return;
	}
	const memory = memoryOf(host);
	const button = target.closest<HTMLElement>('button');
	if (!button || !host.contains(button)) {
		return;
	}
	if (button === parts.toggle) {
		event.preventDefault();
		if (memory.open) {
			close(host, true);
		} else {
			commitTyped(host, parts);
			open(host);
		}
		return;
	}
	if (!memory.open || !parts.popup.contains(button)) {
		return;
	}
	event.preventDefault();
	if (button === parts.previous || button === parts.next) {
		turn(host, button === parts.next);
	} else if (button === parts.title) {
		memory.view = memory.view === 'days' ? 'months' : 'years';
		restore(host);
		focusActive(parts);
	} else if (button.classList.contains(DAY)) {
		const day = parseIso(button.getAttribute('data-value') ?? '', false);
		if (day && button.getAttribute('aria-disabled') !== 'true') {
			chooseDay(host, parts, day);
		}
	} else if (button.classList.contains(MONTH) || button.classList.contains(YEAR)) {
		pick(host, parts, button);
	} else if (button === parts.period) {
		memory.pm = !memory.pm;
		commitClock(host, parts);
	} else if (button.classList.contains(TODAY)) {
		if (offered(host, today())) {
			const day = today();
			write(host, parts, isTime(host) ? onClock(host, { ...memory, hour: '' }, day) : { ...day, hour: 0, minute: 0, second: 0 });
			close(host, true);
		}
	} else if (button.classList.contains(CLEAR)) {
		write(host, parts, null);
		close(host, true);
	} else if (button.classList.contains(CLOSE)) {
		close(host, true);
	}
});

// The focus a <label> gives the <input> goes to the box; the focus that leaves an open calendar's date picker closes
// it.
document.addEventListener('focusin', (event) => {
	const target = event.target;
	if (target instanceof HTMLInputElement && target.classList.contains(NATIVE)) {
		const host = hostOf(target);
		const parts = host && partsOf(host);
		if (parts && target === parts.input && !parts.text.disabled) {
			parts.text.focus({ preventScroll: true });
		}
		return;
	}
	if (current && !(target instanceof Node && current.contains(target))) {
		close(current, false);
	}
});

// A form reset gives its <input>s back the values the server wrote without an event: their date pickers show them.
document.addEventListener('reset', (event) => {
	const form = event.target;
	if (!(form instanceof HTMLFormElement)) {
		return;
	}
	setTimeout(() => {
		for (const host of form.querySelectorAll<HTMLElement>(`[${HOST}]`)) {
			const parts = partsOf(host);
			if (!parts) {
				continue;
			}
			const memory = memoryOf(host);
			memory.text = parts.text.defaultValue;
			memory.written = parts.text.defaultValue;
			memory.outside = false;
			if (isTime(host)) {
				clockOf(host, memory, valueOf(host, parts));
			}
			close(host, false);
		}
	});
});

follow({
	host: HOST,
	watched: WATCHED,
	restore,
	updated(host, records) {
		const memory = memoryOf(host);
		const parts = partsOf(host);
		// The server wrote another date: it is the one it took.
		if (parts && memory.pending === 0 && records.some((record) => record.target === parts.input)) {
			memory.accepted = [parts.input.value];
		}
	},
	keyOf,
	isOpen: (key) => memories.get(key)?.open ?? false,
	forget: (key) => {
		memories.delete(key);
	},
	current: () => current,
	setCurrent: (host) => {
		current = host;
	},
	close,
	place: (host) => {
		const parts = partsOf(host);
		if (parts) {
			placePopup(host, parts);
		}
	},
	changes: memoryOf,
	values: (host) => {
		const parts = partsOf(host);
		return parts ? [parts.input.value] : null;
	},
	refused(host, accepted) {
		const parts = partsOf(host);
		if (!parts) {
			return;
		}
		const value = accepted[0] ?? '';
		parts.input.value = value;
		const moment = parseIso(value, isTime(host));
		const memory = memoryOf(host);
		memory.text = moment ? format(host, moment) : value;
		memory.written = memory.text;
		memory.outside = false;
		if (isTime(host)) {
			clockOf(host, memory, moment);
		}
		restore(host);
	}
});
