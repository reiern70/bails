/*
 * The time fields of antilia-widgets (#370), Bails' own module: the clock the server draws, an hour, a minute and, with
 * 12 hours, the morning or the afternoon, writes the time it holds into the field's <input type="time">, as HH:MM, and
 * sends that input's input and change events, so a form and an update take it; a clock that holds no time, or no hour
 * or minute of its range, empties it. The clock's own events go no further than this module. It writes no markup.
 */

/** A time field, the component's element. */
const FIELD = '[data-antilia-timefield]';

/** The <input type="time"> the form sends. */
const NATIVE = ':scope > input.antilia-datepicker-native';

const HOUR = 'input.antilia-datepicker-hour';
const MINUTE = 'input.antilia-datepicker-minute';
const PERIOD = 'button.antilia-datepicker-period';

/** A number of the clock: one or two digits. */
const NUMBER = /^\d{1,2}$/;

/** The hour and minute fields and the button of the morning or the afternoon of the time field around `element`. */
interface Clock {
	field: HTMLElement;
	native: HTMLInputElement;
	hour: HTMLInputElement;
	minute: HTMLInputElement;
	period: HTMLButtonElement | null;
}

function clockOf(element: EventTarget | null): Clock | null {
	if (!(element instanceof Element)) {
		return null;
	}
	const field = element.closest<HTMLElement>(FIELD);
	if (!field) {
		return null;
	}
	const native = field.querySelector<HTMLInputElement>(NATIVE);
	const hour = field.querySelector<HTMLInputElement>(HOUR);
	const minute = field.querySelector<HTMLInputElement>(MINUTE);
	if (!native || !hour || !minute) {
		return null;
	}
	return { field, native, hour, minute, period: field.querySelector<HTMLButtonElement>(PERIOD) };
}

function numberOf(input: HTMLInputElement, min: number, max: number): number | null {
	const text = input.value.trim();
	if (!NUMBER.test(text)) {
		return null;
	}
	const number = Number(text);
	return number >= min && number <= max ? number : null;
}

function digits(number: number): string {
	return String(number).padStart(2, '0');
}

/** The time the clock holds, as HH:MM; empty when it holds none. */
function timeOf(clock: Clock): string {
	const pm = clock.period?.getAttribute('data-period') === 'pm';
	const hour = clock.period ? numberOf(clock.hour, 1, 12) : numberOf(clock.hour, 0, 23);
	const minute = numberOf(clock.minute, 0, 59);
	if (hour === null || minute === null) {
		return '';
	}
	const hours = clock.period ? (hour % 12) + (pm ? 12 : 0) : hour;
	return `${digits(hours)}:${digits(minute)}`;
}

/** Writes the clock's time into the <input>, and sends its `input` event, and its `change` one when `change`. */
function commit(clock: Clock, change: boolean): void {
	const time = timeOf(clock);
	if (clock.native.value !== time) {
		clock.native.value = time;
		clock.native.dispatchEvent(new Event('input', { bubbles: true }));
	}
	if (change) {
		clock.native.dispatchEvent(new Event('change', { bubbles: true }));
	}
}

function own(event: Event): Clock | null {
	const target = event.target;
	const clock = clockOf(target);
	return clock && (target === clock.hour || target === clock.minute) ? clock : null;
}

function typed(event: Event): void {
	const clock = own(event);
	if (clock) {
		event.stopPropagation();
		commit(clock, event.type === 'change');
	}
}

function click(event: MouseEvent): void {
	const target = event.target instanceof Element ? event.target.closest(PERIOD) : null;
	const clock = clockOf(target);
	const period = clock?.period;
	if (!clock || !period || target !== period || period.disabled) {
		return;
	}
	event.preventDefault();
	event.stopPropagation();
	const pm = period.getAttribute('data-period') !== 'pm';
	period.setAttribute('data-period', pm ? 'pm' : 'am');
	period.textContent = clock.field.getAttribute(pm ? 'data-pm' : 'data-am') ?? '';
	commit(clock, true);
}

function start(): void {
	document.addEventListener('input', typed, true);
	document.addEventListener('change', typed, true);
	document.addEventListener('click', click, true);
}

if (document.readyState === 'loading') {
	document.addEventListener('DOMContentLoaded', start, { once: true });
} else {
	start();
}
