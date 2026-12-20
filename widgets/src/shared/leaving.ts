/*
 * What a widget's module sends as the page is left (#1219). The browser asks for the next page after `beforeunload` and
 * before `pagehide`, so only what goes at the first is there for a page that loads again.
 */

/** An Ajax call's attributes, as its topics tell them. */
interface Call {
	element?: Element;
	ep?: Array<{ name: string; value: unknown }>;
}

/** Calls `leave` as the page is left; `beforeunload` is listened for once `armed` was called, as it may keep a page out of the browser's cache. */
export function onLeave(leave: () => void): { armed: () => void } {
	window.addEventListener('pagehide', leave);
	return { armed: () => window.addEventListener('beforeunload', leave) };
}

/** Calls `heard` with the element and the field `text` of each call the server answered. */
export function onTextHeard(heard: (element: Element, text: string) => void): void {
	const events = window.Bails?.Event;
	events?.subscribe(events.Topic.AJAX_CALL_SUCCESS ?? '/ajax/call/success', (_event: { type: string }, call: Call) => {
		const text = call?.ep?.find((field) => field.name === 'text')?.value;
		if (call?.element && typeof text === 'string') {
			heard(call.element, text);
		}
	});
}
