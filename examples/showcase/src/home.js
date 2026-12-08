// The preview beside the home page's index.

const body = document.querySelector(".index__body");
const preview = body?.querySelector(".index__preview");

if (body && preview) {
	const picture = preview.querySelector(".index__preview-shot");
	const name = preview.querySelector(".index__preview-name");
	const description = preview.querySelector(".index__preview-description");
	let shown = null;

	const show = (entry) => {
		if (!entry || entry === shown) {
			return;
		}
		shown?.classList.remove("index__link--previewed");
		entry.classList.add("index__link--previewed");
		shown = entry;
		const image = entry.dataset.image;
		picture.hidden = !image;
		if (image) {
			picture.src = image;
		} else {
			picture.removeAttribute("src");
		}
		name.textContent = entry.querySelector(".index__name")?.textContent ?? "";
		description.textContent = entry.dataset.description ?? "";
		// Replays the animation.
		preview.classList.remove("index__preview--fresh");
		void preview.offsetWidth;
		preview.classList.add("index__preview--fresh");
	};

	const entryOf = (event) => event.target instanceof Element ? event.target.closest(".index__link") : null;
	body.addEventListener("pointerover", (event) => show(entryOf(event)));
	body.addEventListener("focusin", (event) => show(entryOf(event)));

	const first = body.querySelector(".index__link");
	if (first) {
		preview.classList.add("index__preview--ready");
		show(first);
	}
}
