// Takes the previews of the examples that the index shows (#222): each example's page in a light theme and in a dark
// one, at 1280 × 800, made 800 × 500 WebP images in deploy/site/previews/, which the site serves with a hash of their
// content in their URLs.
//
// It needs the site running on this computer, `BAILS_ADDR=127.0.0.1:3123 BAILS_SITE_DOMAIN=localhost:3123 cargo run
// -p bails-site`, and Playwright with its Chromium. The examples are at `<name>.localhost:3123`, which Chromium sends
// to this computer. Run it again once an example's page changes:
//
//   node deploy/site/scripts/previews.mjs [http://localhost:3123]

import { writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

// Playwright from wherever `require` finds it: a node_modules folder up from here, or NODE_PATH.
const { chromium } = createRequire(import.meta.url)("playwright");

const EXAMPLES = ["showcase", "crud", "people", "guestbook", "booking", "coupons", "album", "claims", "contacts", "account", "notes", "themes", "counter", "tasks"];
const SHOTS = [
	["light", "default.antilia"],
	["dark", "dark.antilia"],
];
const WIDTH = 800;
const HEIGHT = 500;

const index = new URL(process.argv[2] ?? "http://localhost:3123");
const folder = new URL("../previews/", import.meta.url);

const browser = await chromium.launch();
try {
	// A blank page, under no page's Content Security Policy, turns the screenshots into WebP images.
	const converter = await browser.newPage();
	for (const name of EXAMPLES) {
		const host = `${name}.${index.hostname}`;
		const page_url = `${index.protocol}//${host}${index.port ? `:${index.port}` : ""}/`;
		for (const [shade, look] of SHOTS) {
			const context = await browser.newContext({
				viewport: { width: 1280, height: 800 },
				deviceScaleFactor: 1,
				colorScheme: shade,
			});
			await context.addCookies([{ name: "bails-look", value: look, domain: host, path: "/" }]);
			const page = await context.newPage();
			await page.goto(page_url, { waitUntil: "networkidle" });
			// The widgets the client starts after the page loaded.
			await page.waitForTimeout(500);
			const png = await page.screenshot({ type: "png" });
			// The browser makes the WebP image: Chromium's encoder, at the preview's size.
			const webp = await converter.evaluate(
				async ({ data, width, height }) => {
					const image = new Image();
					image.src = `data:image/png;base64,${data}`;
					await image.decode();
					const canvas = document.createElement("canvas");
					canvas.width = width;
					canvas.height = height;
					const context = canvas.getContext("2d");
					context.imageSmoothingQuality = "high";
					context.drawImage(image, 0, 0, width, height);
					return canvas.toDataURL("image/webp", 0.82).split(",")[1];
				},
				{ data: png.toString("base64"), width: WIDTH, height: HEIGHT },
			);
			const file = new URL(`${name}-${shade}.webp`, folder);
			await writeFile(file, Buffer.from(webp, "base64"));
			console.log(`${fileURLToPath(file)}: ${page_url} in ${look}`);
			await context.close();
		}
	}
} finally {
	await browser.close();
}
