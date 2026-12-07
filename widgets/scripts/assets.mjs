/*
 * Copies the widgets' browser side out of the vendored @antilia/core, vendor/antilia-core-<version>.tgz, packed from
 * Advanced Widgets (frontend/core), which builds it into dist/bails (#119): its scripts, the chunks they share and its
 * style sheets go into crates/antilia-widgets/assets/ as they are, their table into
 * crates/antilia-widgets/src/assets.rs, from the build's manifest.json, and the fixtures of the widgets' options into
 * crates/antilia-widgets/tests/fixtures/, which the crate's test `contract` compares its options structs with. All are
 * committed, so building Bails needs no Node. It needs nothing but Node 24 itself: no dependencies, no build.
 *
 * The widgets the server renders as Bails components (#229), in RENDERED, leave the tarball's build: their scripts and
 * their fixtures are not copied, nor the chunks only they import; their style sheets are, which draw what the server
 * writes. Their browser side is Bails' own, in widgets/src/, which widgets/scripts/build.mjs builds.
 *
 *     node scripts/assets.mjs            writes the files
 *     node scripts/assets.mjs --check    fails unless they are those of the tarball, and the tarball a tag's
 */

import { readdirSync, readFileSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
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

/** The name of a tarball packed from a tag of Advanced Widgets, and the tag. */
const TAGGED = /^antilia-core-(v\d+\.\d+\.\d+(?:-RC\d+)?)\.tgz$/;

/** The folder of the build in the packed @antilia/core. */
const BUILD = 'package/dist/bails/';

/**
 * The widgets the server renders as Bails components, one by one (#229), whose scripts, fixtures and the chunks only
 * they import are left out of the tarball's build.
 */
export const RENDERED = new Set(['autocomplete', 'chips', 'clipboard', 'data-table', 'date-picker', 'dialog', 'dropdown', 'menu', 'notifications', 'tabs', 'uploader']);

/**
 * @returns {string} the name of the one tarball in vendor/
 */
export function tarball() {
	const found = readdirSync(VENDOR).filter((file) => file.endsWith('.tgz'));
	if (found.length !== 1) {
		throw new Error(`widgets/vendor/ holds ${found.length} tarballs of @antilia/core, not one: ${found.join(', ')}`);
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
 * The files the tarball's build makes: the assets, the table and the fixtures, by their paths.
 *
 * @param {string} name the tarball's name in vendor/
 * @returns {Map<string, Buffer>} the files, by their paths
 */
export function files(name) {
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
	for (const fixture of manifest.fixtures) {
		const widget = fixture.replace(/^fixtures\//, '').replace(/\.json$/, '');
		if (![...RENDERED].some((rendered) => widget === rendered || widget.startsWith(`${rendered}-`))) {
			out.set(join(FIXTURES, fixture.replace(/^fixtures\//, '')), built(fixture));
		}
	}
	out.set(TABLE, Buffer.from(table(kept, name)));
	if (!manifest.table) {
		throw new Error(`the manifest of ${name} has no table of the themes and looks (Advanced Widgets #210)`);
	}
	out.set(TABLES, Buffer.from(tables(JSON.parse(built(manifest.table).toString('utf8')), name)));
	return out;
}

/**
 * The files of the build the crate takes, with their kinds: all but the scripts of the widgets the server renders
 * (RENDERED) and the chunks that only those import.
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
 * @param {Record<string, string>} kinds the files and their kinds, as the manifest lists them
 * @param {string} name the tarball's name
 */
function table(kinds, name) {
	const lines = Object.keys(kinds)
		.sort()
		.map((file) => {
			const static_ = file.replace(/\.(js|css)$/, (extension) => `_${extension.slice(1)}`).replace(/-/g, '_');
			return `    ${kinds[file]} ${static_.toUpperCase()} "${file}";`;
		});
	return [
		'// The files of the browser side of the widgets in `assets/`, as `widgets/scripts/assets.mjs` copied them from',
		`// \`dist/bails\` of \`widgets/vendor/${name}\`.`,
		'// Do not edit: run `node widgets/scripts/assets.mjs`.',
		'',
		'assets! {',
		...lines,
		'}',
		''
	].join('\n');
}

/**
 * The files in a folder, by their paths.
 *
 * @param {string} folder the folder
 */
function present(folder) {
	try {
		return readdirSync(folder).map((file) => join(folder, file));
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
	for (const folder of [ASSETS, FIXTURES]) {
		mkdirSync(folder, { recursive: true });
		for (const file of present(folder)) {
			if (!out.has(file)) {
				rmSync(file);
			}
		}
	}
	for (const [file, content] of out) {
		writeFileSync(file, content);
	}
}

/**
 * @param {Map<string, Buffer>} out the files
 * @returns {string[]} what differs between them and those committed
 */
export function differences(out) {
	const found = [];
	for (const file of [...present(ASSETS), ...present(FIXTURES)]) {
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

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
	const name = tarball();
	const out = files(name);
	if (process.argv.includes('--check')) {
		const found = differences(out);
		if (found.length > 0) {
			console.error(found.join('\n'));
			console.error('Run `node widgets/scripts/assets.mjs` and commit what it writes.');
		}
		if (!TAGGED.test(name)) {
			console.error(
				`widgets/vendor/${name} is not packed from a tag of Advanced Widgets: a pull request merges only with ` +
					'the tarball of a release candidate, antilia-core-v<version>.tgz, which ' +
					'`node widgets/scripts/vendor.mjs <checkout at the tag>` writes.'
			);
		}
		if (found.length > 0 || !TAGGED.test(name)) {
			process.exit(1);
		}
		console.log(`The widgets' assets are those of widgets/vendor/${name}`);
	} else {
		write(out);
		console.log(`Copied ${out.size} files of widgets/vendor/${name}`);
	}
}
