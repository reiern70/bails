// The index of Bails' examples (#222). Without this script the page works all the same: the theme and the look apply
// with the form's button, and the preview shows the first example.
"use strict";

document.addEventListener("DOMContentLoaded", () => {
	// A choice of theme or look applies as it is made, so the button goes.
	const tools = document.querySelector(".topbar-tools");
	if (tools) {
		const apply = tools.querySelector(".topbar-apply");
		if (apply) {
			apply.hidden = true;
		}
		for (const select of tools.querySelectorAll("select")) {
			select.addEventListener("change", () => tools.requestSubmit());
		}
	}

	// The preview shows the example pointed at, or focused: its shots, its name and what it shows.
	const preview = document.querySelector(".index-preview");
	if (!preview) {
		return;
	}
	const light = preview.querySelector(".shot-light");
	const dark = preview.querySelector(".shot-dark");
	const name = preview.querySelector(".index-preview-name");
	const what = preview.querySelector(".index-preview-what");
	let shown = document.querySelector(".index-link.index-previewed");
	const show = (link) => {
		if (link === shown) {
			return;
		}
		shown?.classList.remove("index-previewed");
		link.classList.add("index-previewed");
		shown = link;
		light.src = link.dataset.light;
		dark.src = link.dataset.dark;
		name.textContent = link.querySelector(".index-name").textContent;
		what.textContent = link.querySelector(".index-what").textContent;
	};
	for (const link of document.querySelectorAll(".index-link")) {
		link.addEventListener("pointerenter", () => show(link));
		link.addEventListener("focus", () => show(link));
	}
});
