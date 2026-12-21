// Brings the visitor to the panel asking for the letters of the image when the server refused a file for want of them
// (#1179): a request of Bails or of an upload field answered 403 while the panel is on the page.

const refused = (event) => {
	const gate = event.detail?.status === 403 ? document.querySelector("[data-upload-gate]") : null;
	if (!gate) {
		return;
	}
	event.preventDefault();
	const told = gate.querySelector(".upload-gate__refused");
	if (told) {
		told.hidden = false;
	}
	gate.scrollIntoView({ block: "center" });
	gate.querySelector('input[type="text"]')?.focus({ preventScroll: true });
};

document.addEventListener("bails:error", refused);
document.addEventListener("antilia-upload:error", refused);
