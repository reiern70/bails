/* The buttons of antilia-widgets in the browser: the module of widgets/src/rendered/ with Bails' adapter. */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { BUSY_ON, setButtonBusy, startButtons } from './rendered/button.js';

/**
 * Marks the button that ordered a download, one busy while calling: a form's button, whose call is the form's, and one
 * the call's own answer rendered again.
 */
function downloading(busy: boolean): (event: unknown, attrs: unknown, download: { id?: unknown }) => void {
	return (_event, _attrs, { id }) => {
		const button = typeof id === 'string' ? document.getElementById(id) : null;
		if (button?.classList.contains('ant-button') && button.hasAttribute(BUSY_ON)) {
			setButtonBusy(button, busy);
		}
	};
}

const bails = window.Bails;
if (bails) {
	const { Topic } = bails.Event;
	bails.Event.subscribe(Topic.DOWNLOAD_BEFORE ?? '/download/before', downloading(true));
	bails.Event.subscribe(Topic.DOWNLOAD_SUCCESS ?? '/download/success', downloading(false));
	bails.Event.subscribe(Topic.DOWNLOAD_FAILURE ?? '/download/failure', downloading(false));
}

startButtons(bailsAdapter());
