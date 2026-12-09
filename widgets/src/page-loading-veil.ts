/* Lifts the page's veil after the document's DOMContentLoaded listeners, those that start the modules (#420). */

const VEILED = 'antilia-page-loading';

let lifted = false;

function lift(): void {
	if (lifted) {
		return;
	}
	lifted = true;
	window.removeEventListener('DOMContentLoaded', lift);
	window.removeEventListener('load', lift);
	for (const element of Array.from(document.getElementsByClassName(VEILED))) {
		element.classList.remove(VEILED);
	}
}

if (document.readyState === 'complete') {
	lift();
} else {
	window.addEventListener('DOMContentLoaded', lift);
	window.addEventListener('load', lift);
}
