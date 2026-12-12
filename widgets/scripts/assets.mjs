/*
 * Copies the widgets' browser side out of the vendored @antilia/core, vendor/antilia-core-<version>.tgz, packed from
 * Advanced Widgets (frontend/core), which builds it into dist/bails (#119), and out of the vendored @antilia/rendered,
 * vendor/antilia-rendered-<version>.tgz (frontend/rendered, #400), packed from the same tag: their scripts, the chunks
 * they share and their style sheets go into crates/antilia-widgets/assets/ as they are, their table into
 * crates/antilia-widgets/src/assets.rs, from the build's manifest.json, and the fixtures of the widgets' options into
 * crates/antilia-widgets/tests/fixtures/, which the crate's test `contract` compares its options structs with. All are
 * committed, so building Bails needs no Node. It needs nothing but Node 24 itself: no dependencies, no build.
 *
 * The widgets the server renders as Bails components (#229), in RENDERED, leave the tarball's build: their scripts and
 * their fixtures are not copied, nor the chunks only they import; their style sheets are, which draw what the server
 * writes. Their browser side is Bails' own, in widgets/src/, which widgets/scripts/build.mjs builds.
 *
 * The widgets of @antilia/rendered (#400), in FROM_RENDERED, take their style sheets from its dist/css, the server's
 * among them, in place of @antilia/core's, and their contracts from its contract/ into crates/antilia-widgets/tests/
 * contracts/; their modules come from its dist/modules, which widgets/scripts/build.mjs puts into Bails' own.
 *
 *     node scripts/assets.mjs            writes the files
 *     node scripts/assets.mjs --check    fails unless they are those of the tarball, and the tarball a tag's
 */

import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { gunzipSync } from 'node:zlib';

/** The folder of the vendored tarball. */
export const VENDOR = join(import.meta.dirname, '../vendor');

/** Where the scripts and style sheets go. */
export const ASSETS = join(import.meta.dirname, '../../crates/antilia-widgets/assets');

/** Where their table goes. */
export const TABLE = join(import.meta.dirname, '../../crates/antilia-widgets/src/assets.rs');

/** Where the tables of the themes and the looks go, from the build's looks.json. */
export const TABLES = join(import.meta.dirname, '../../crates/antilia-widgets/src/tables.rs');

/** Where the fixtures of the options go. */
export const FIXTURES = join(import.meta.dirname, '../../crates/antilia-widgets/tests/fixtures');

/** Where the markup contracts of the widgets of @antilia/rendered go. */
export const CONTRACTS = join(import.meta.dirname, '../../crates/antilia-widgets/tests/contracts');

/** The package.json of the widgets, whose @antilia/rendered is the vendored tarball, and its lock. */
export const PACKAGE = join(import.meta.dirname, '../package.json');
const LOCK = join(import.meta.dirname, '../package-lock.json');

/** The name of a tarball packed from a tag of Advanced Widgets: the package, and the tag. */
const TAGGED = /^antilia-(core|rendered)-(v\d+\.\d+\.\d+(?:-RC\d+)?)\.tgz$/;

/** The folder of the build in the packed @antilia/core. */
const BUILD = 'package/dist/bails/';

/** The folder of the style sheets in the packed @antilia/rendered. */
const CSS = 'package/dist/css/';

/** The folder of the style sheets' sources in the packed @antilia/rendered. */
const STYLES = 'package/styles/';

/** The style sheets in styles/ alone until dist/css has them: the breadcrumb, the code editor, the columns moved and resized (Advanced Widgets #282), the desktop, the floating panel, the infinite list, the page loading veil, the resizable elements, the rich text, the split panel, the tree. */
const STYLES_ONLY = ['breadcrumb.css', 'code-editor.css', 'desktop.css', 'floating-panel.css', 'infinite-list.css', 'movable-columns.css', 'page-loading-veil.css', 'page-loading-veil-noscript.css', 'resizable-columns.css', 'resizable.css', 'rich-text-editor.css', 'split-panel.css', 'tree.css'];

/** The folder of the contracts in the packed @antilia/rendered. */
const CONTRACT = 'package/contract/';

/** The widgets whose style sheets and contracts come from @antilia/rendered, and whose modules are built from it. */
export const FROM_RENDERED = new Set(['autocomplete', 'button', 'clipboard', 'collapsible', 'data-table', 'date-picker', 'dialog', 'dropdown', 'menu', 'notifications', 'palette', 'popover', 'progress-bar', 'scrollbar', 'tabs', 'uploader', 'wizard']);

/** The widgets whose style sheets the crate leaves out: its chips are auto-completes, drawn by the auto-complete's. */
export const LEFT_OUT = new Set(['chips']);

/**
 * The widgets the server renders as Bails components, one by one (#229), whose scripts, fixtures and the chunks only
 * they import are left out of the tarball's build.
 */
export const RENDERED = new Set(['autocomplete', 'chips', 'clipboard', 'data-table', 'date-picker', 'dialog', 'dropdown', 'menu', 'notifications', 'tabs', 'uploader']);

/**
 * @param {'core' | 'rendered'} name the package
 * @returns {string} the name of the one tarball of the package in vendor/
 */
export function tarball(name = 'core') {
	const found = readdirSync(VENDOR).filter((file) => file.startsWith(`antilia-${name}-`) && file.endsWith('.tgz'));
	if (found.length !== 1) {
		throw new Error(`widgets/vendor/ holds ${found.length} tarballs of @antilia/${name}, not one: ${found.join(', ')}`);
	}
	return found[0];
}

/**
 * Reads the files of a gzipped tar archive, as npm pack writes it: ustar, with pax headers for long names.
 *
 * @param {Buffer} gzipped the archive
 * @returns {Map<string, Buffer>} its files, by their paths
 */
export function untar(gzipped) {
	const tar = gunzipSync(gzipped);
	const files = new Map();
	const text = (start, length) => tar.toString('utf8', start, start + length).replace(/\0.*$/s, '');
	let pax = {};
	for (let offset = 0; offset + 512 <= tar.length; ) {
		if (tar[offset] === 0) {
			break;
		}
		const size = parseInt(text(offset + 124, 12).trim() || '0', 8);
		const type = String.fromCharCode(tar[offset + 156] || 48);
		const prefix = text(offset + 345, 155);
		const name = pax.path ?? (prefix ? `${prefix}/${text(offset, 100)}` : text(offset, 100));
		const body = tar.subarray(offset + 512, offset + 512 + size);
		if (type === 'x') {
			pax = Object.fromEntries(
				[...body.toString('utf8').matchAll(/^\d+ ([^=]+)=(.*)$/gm)].map(([, key, value]) => [key, value])
			);
		} else {
			if (type === '0' || type === '\0') {
				files.set(name, Buffer.from(body));
			}
			pax = {};
		}
		offset += 512 + Math.ceil(size / 512) * 512;
	}
	return files;
}

/**
 * The files the tarballs' builds make: the assets, the table, the fixtures and the contracts, by their paths.
 *
 * @param {string} name the tarball of @antilia/core in vendor/
 * @param {string} rendered the tarball of @antilia/rendered in vendor/
 * @returns {Map<string, Buffer>} the files, by their paths
 */
export function files(name, rendered = tarball('rendered')) {
	const packed = untar(readFileSync(join(VENDOR, name)));
	const built = (path) => {
		const file = packed.get(BUILD + path);
		if (!file) {
			throw new Error(`${name} has no ${BUILD}${path}`);
		}
		return file;
	};
	const manifest = JSON.parse(built('manifest.json').toString('utf8'));
	for (const widget of manifest.widgets) {
		for (const file of [widget.script, ...widget.chunks, ...widget.styles].filter(Boolean)) {
			if (!(file in manifest.files)) {
				throw new Error(`the manifest of ${name} lists ${file} for ${widget.name}, not among its files`);
			}
		}
	}
	for (const widget of RENDERED) {
		if (!manifest.widgets.some((known) => known.name === widget)) {
			throw new Error(`the manifest of ${name} has no widget ${widget}, which RENDERED names`);
		}
	}
	const kept = keptFiles(manifest);
	const out = new Map();
	for (const file of Object.keys(kept)) {
		out.set(join(ASSETS, file), built(file));
	}
	for (const [file, content] of renderedFiles(rendered)) {
		if (file.startsWith(CONTRACT)) {
			out.set(join(CONTRACTS, file.slice(CONTRACT.length)), content);
		} else {
			const path = file.slice(CSS.length);
			if (path in kept) {
				throw new Error(`${path} is both @antilia/core's and @antilia/rendered's`);
			}
			kept[path] = 'style';
			out.set(join(ASSETS, path), content);
		}
	}
	for (const fixture of manifest.fixtures) {
		const widget = fixture.replace(/^fixtures\//, '').replace(/\.json$/, '');
		if (![...RENDERED].some((rendered) => widget === rendered || widget.startsWith(`${rendered}-`))) {
			out.set(join(FIXTURES, fixture.replace(/^fixtures\//, '')), built(fixture));
		}
	}
	out.set(TABLE, Buffer.from(table(kept, name, rendered)));
	if (!manifest.table) {
		throw new Error(`the manifest of ${name} has no table of the themes and looks (Advanced Widgets #210)`);
	}
	out.set(TABLES, Buffer.from(tables(JSON.parse(built(manifest.table).toString('utf8')), name)));
	return out;
}

/**
 * The files of @antilia/rendered the crate takes, by their paths in the tarball: the style sheets of the widgets of
 * FROM_RENDERED, the server's among them, and their contracts with their fixtures and schemas.
 *
 * @param {string} name the tarball's name in vendor/
 * @returns {Map<string, Buffer>} the files
 */
export function renderedFiles(name) {
	const packed = untar(readFileSync(join(VENDOR, name)));
	const file = (path) => {
		const found = packed.get(path);
		if (!found) {
			throw new Error(`${name} has no ${path}`);
		}
		return found;
	};
	const manifest = JSON.parse(file(`${CSS}manifest.json`).toString('utf8'));
	const out = new Map();
	for (const widget of FROM_RENDERED) {
		const known = manifest.widgets.find((each) => each.name === widget);
		if (!known) {
			throw new Error(`the manifest of ${name} has no widget ${widget}, which FROM_RENDERED names`);
		}
		for (const sheet of [...known.styles, ...known.server]) {
			if (manifest.files[sheet] !== 'style') {
				throw new Error(`the manifest of ${name} lists ${sheet} for ${widget}, not among its style sheets`);
			}
			out.set(CSS + sheet, file(CSS + sheet));
		}
		out.set(`${CONTRACT}${widget}.json`, file(`${CONTRACT}${widget}.json`));
		for (const [path, content] of packed) {
			if (path.startsWith(`${CONTRACT}${widget}/`) && (path.endsWith('.html') || path.endsWith('.json'))) {
				out.set(path, content);
			}
		}
	}
	for (const sheet of STYLES_ONLY) {
		out.set(CSS + sheet, packed.get(CSS + sheet) ?? file(STYLES + sheet));
	}
	return out;
}

/**
 * The files of the build the crate takes, with their kinds: all but the scripts of the widgets the server renders
 * (RENDERED), the chunks that only those import, and the style sheets of the widgets of FROM_RENDERED and LEFT_OUT.
 *
 * @param {{ files: Record<string, string>, widgets: Array<{ name: string, script: string | null, chunks: string[] }> }}
 *   manifest the build's manifest.json
 * @returns {Record<string, string>} the files and their kinds
 */
export function keptFiles(manifest) {
	const left = new Set();
	const needed = new Set();
	for (const widget of manifest.widgets) {
		if (RENDERED.has(widget.name)) {
			if (widget.script) {
				left.add(widget.script);
			}
			widget.chunks.forEach((chunk) => left.add(chunk));
		} else {
			widget.chunks.forEach((chunk) => needed.add(chunk));
		}
		if (FROM_RENDERED.has(widget.name) || LEFT_OUT.has(widget.name)) {
			widget.styles.forEach((style) => left.add(style));
		} else {
			widget.styles.forEach((style) => needed.add(style));
		}
	}
	return Object.fromEntries(
		Object.entries(manifest.files).filter(([file]) => !left.has(file) || needed.has(file))
	);
}

/**
 * The Rust tables of the themes and the looks, from the build's looks.json, in Advanced Widgets' order: each theme's
 * name and whether it is dark; the attribute of the look, the aspects and the parts; each look's name, its style sheet
 * and the classes it gives each part; and a constant of `Part` for each part.
 *
 * @param {{ themes: Array<{ name: string, class: string, dark: boolean }>, attribute: string, aspects: string[],
 *   parts: Record<string, string>, looks: Array<{ name: string, style: string | null, classes: Record<string, string> }>
 * }} looks looks.json
 * @param {string} name the tarball's name
 * @returns {string} tables.rs
 */
function tables(looks, name) {
	for (const theme of looks.themes) {
		if (!/^[a-z0-9-]+$/.test(theme.name) || theme.class !== `antilia-theme-${theme.name}`) {
			throw new Error(`looks.json of ${name} has a theme Bails does not take: ${JSON.stringify(theme)}`);
		}
	}
	const parts = Object.entries(looks.parts);
	for (const [part, aspect] of parts) {
		if (!/^[a-z][a-z0-9-]*$/.test(part) || !looks.aspects.includes(aspect)) {
			throw new Error(`looks.json of ${name} has a part Bails does not take: ${part} (${aspect})`);
		}
	}
	for (const look of looks.looks) {
		if (!/^[a-z][a-z0-9-]*$/.test(look.name) || (look.style !== null && !/^[a-z0-9-]+\.css$/.test(look.style))) {
			throw new Error(`looks.json of ${name} has a look Bails does not take: ${look.name}`);
		}
		for (const [part, classes] of Object.entries(look.classes)) {
			if (!(part in looks.parts) || !/^[A-Za-z0-9_-]+( [A-Za-z0-9_-]+)*$/.test(classes)) {
				throw new Error(`looks.json of ${name}: the look ${look.name} gives ${part} classes Bails does not take`);
			}
		}
	}
	const asset = (file) => `&crate::assets::${file.replace(/\.css$/, '_css').replace(/-/g, '_').toUpperCase()}`;
	const constant = (part) => part.toUpperCase().replace(/-/g, '_');
	return [
		'// The themes and looks of Advanced Widgets, as `widgets/scripts/assets.mjs` wrote them from `looks.json` in',
		`// \`dist/bails\` of \`widgets/vendor/${name}\`.`,
		'// Do not edit: run `node widgets/scripts/assets.mjs`.',
		'',
		'use bails::asset::Asset;',
		'',
		'use crate::look::Part;',
		'',
		'/// The themes of `themes.css`: each one\'s name, whose class is `antilia-theme-<name>`, and whether it is dark.',
		`pub(crate) const THEMES: [(&str, bool); ${looks.themes.length}] = [`,
		...looks.themes.map((theme) => `    (${JSON.stringify(theme.name)}, ${theme.dark}),`),
		'];',
		'',
		`/// The attribute that names the look of an element and of what is inside it, which the widgets' scripts read.`,
		`pub(crate) const LOOK_ATTRIBUTE: &str = ${JSON.stringify(looks.attribute)};`,
		'',
		'/// The aspects of the parts, by which a look made of others takes each part from one of them.',
		`pub(crate) const ASPECTS: [&str; ${looks.aspects.length}] = [${looks.aspects.map((a) => JSON.stringify(a)).join(', ')}];`,
		'',
		'/// The parts of the widgets: each one\'s name and its aspect, by its place in [`ASPECTS`].',
		`pub(crate) const PARTS: [(&str, u8); ${parts.length}] = [`,
		...parts.map(([part, aspect]) => `    (${JSON.stringify(part)}, ${looks.aspects.indexOf(aspect)}),`),
		'];',
		'',
		'/// The looks: each one\'s name, the style sheet that bridges its framework to the widgets, and the classes it gives',
		'/// each part of [`PARTS`], by its place there, `""` for none.',
		`pub(crate) static LOOKS: [(&str, Option<&Asset>, [&str; ${parts.length}]); ${looks.looks.length}] = [`,
		...looks.looks.flatMap((look) => [
			`    (`,
			`        ${JSON.stringify(look.name)},`,
			`        ${look.style === null ? 'None' : `Some(${asset(look.style)})`},`,
			'        [',
			...parts.map(([part]) => `            ${JSON.stringify(look.classes[part] ?? '')},`),
			'        ],',
			'    ),'
		]),
		'];',
		'',
		'impl Part {',
		...parts.flatMap(([part, aspect], index) => [
			`    /// \`${part}\`, of the ${aspect} aspect.`,
			`    pub const ${constant(part)}: Part = Part(${index});`
		]),
		'}',
		''
	].join('\n');
}

/**
 * The table of the assets, which the crate reads with its macro `assets!`: each file with its kind, the scripts of the
 * widgets, the chunks they share, and the style sheets.
 *
 * @param {Record<string, string>} kinds the files and their kinds, as the manifests list them
 * @param {string} name the tarball's name
 * @param {string} rendered the name of the tarball of @antilia/rendered
 */
function table(kinds, name, rendered) {
	const lines = Object.keys(kinds)
		.sort()
		.map((file) => {
			const static_ = file.replace(/\.(js|css)$/, (extension) => `_${extension.slice(1)}`).replace(/[-/]/g, '_');
			return `    ${kinds[file]} ${static_.toUpperCase()} "${file}";`;
		});
	return [
		'// The files of the browser side of the widgets in `assets/`, as `widgets/scripts/assets.mjs` copied them from',
		`// \`dist/bails\` of \`widgets/vendor/${name}\``,
		`// and \`dist/css\` of \`widgets/vendor/${rendered}\`.`,
		'// Do not edit: run `node widgets/scripts/assets.mjs`.',
		'',
		'assets! {',
		...lines,
		'}',
		''
	].join('\n');
}

/**
 * The files in a folder and in the folders in it, by their paths.
 *
 * @param {string} folder the folder
 */
function present(folder) {
	try {
		return readdirSync(folder, { recursive: true, withFileTypes: true })
			.filter((entry) => entry.isFile())
			.map((entry) => join(entry.parentPath, entry.name));
	} catch {
		return [];
	}
}

/**
 * Writes the files, and takes out of assets/ and tests/fixtures/ those of an older tarball.
 *
 * @param {Map<string, Buffer>} out the files
 */
export function write(out) {
	for (const folder of [ASSETS, FIXTURES, CONTRACTS]) {
		mkdirSync(folder, { recursive: true });
		for (const file of present(folder)) {
			if (!out.has(file)) {
				rmSync(file);
			}
		}
	}
	for (const [file, content] of out) {
		mkdirSync(dirname(file), { recursive: true });
		writeFileSync(file, content);
	}
}

/**
 * @param {Map<string, Buffer>} out the files
 * @returns {string[]} what differs between them and those committed
 */
export function differences(out) {
	const found = [];
	for (const file of [...present(ASSETS), ...present(FIXTURES), ...present(CONTRACTS)]) {
		if (!out.has(file)) {
			found.push(`${file} is not in the tarball, or its widget is rendered by the server (RENDERED)`);
		}
	}
	for (const [file, content] of out) {
		let committed;
		try {
			committed = readFileSync(file);
		} catch {
			found.push(`${file} is missing`);
			continue;
		}
		if (!committed.equals(content)) {
			found.push(`${file} is not the tarball's`);
		}
	}
	return found;
}

/**
 * @param {string} core the tarball of @antilia/core
 * @param {string} rendered the tarball of @antilia/rendered
 * @returns {string[]} why the tarballs cannot merge: not packed from one tag of Advanced Widgets, or not the
 *          @antilia/rendered that package.json and its lock install, with the tarball's integrity
 */
export function untagged(core, rendered) {
	const found = [];
	const tags = [core, rendered].map((name) => TAGGED.exec(name)?.[2]);
	for (const [index, name] of [core, rendered].entries()) {
		if (!tags[index]) {
			found.push(
				`widgets/vendor/${name} is not packed from a tag of Advanced Widgets: a pull request merges only with the ` +
					'tarballs of a release candidate, antilia-core-v<version>.tgz and antilia-rendered-v<version>.tgz, which ' +
					'`node widgets/scripts/vendor.mjs <checkout at the tag>` writes.'
			);
		}
	}
	if (tags[0] && tags[1] && tags[0] !== tags[1]) {
		found.push(`widgets/vendor/${core} and ${rendered} are packed from different tags of Advanced Widgets`);
	}
	const spec = `file:vendor/${rendered}`;
	const wanted = JSON.parse(readFileSync(PACKAGE, 'utf8')).devDependencies?.['@antilia/rendered'];
	if (wanted !== spec) {
		found.push(`widgets/package.json installs @antilia/rendered from ${wanted}, not ${spec}`);
	}
	const locked = JSON.parse(readFileSync(LOCK, 'utf8')).packages?.['node_modules/@antilia/rendered'];
	const integrity = `sha512-${createHash('sha512').update(readFileSync(join(VENDOR, rendered))).digest('base64')}`;
	if (locked?.resolved !== spec || locked?.integrity !== integrity) {
		found.push(`widgets/package-lock.json does not lock @antilia/rendered to ${spec} with its integrity`);
	}
	return found;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
	const name = tarball();
	const rendered = tarball('rendered');
	const out = files(name, rendered);
	if (process.argv.includes('--check')) {
		const found = differences(out);
		if (found.length > 0) {
			console.error(found.join('\n'));
			console.error('Run `node widgets/scripts/assets.mjs` and commit what it writes.');
		}
		const refused = untagged(name, rendered);
		if (refused.length > 0) {
			console.error(refused.join('\n'));
		}
		if (found.length > 0 || refused.length > 0) {
			process.exit(1);
		}
		console.log(`The widgets' assets are those of widgets/vendor/${name} and ${rendered}`);
	} else {
		write(out);
		console.log(`Copied ${out.size} files of widgets/vendor/${name} and ${rendered}`);
	}
}
