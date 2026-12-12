/*
 * Builds the widgets' own modules (#229), the browser side Bails writes itself for the widgets of antilia-widgets that
 * the server renders, without dependencies, as the client's build does (client/scripts/build.mjs): Node strips the
 * types of each module of widgets/src/, and the client's minifier makes it smaller. Each module is one ES module that
 * stands alone, with no import and no export: the page loads it as a head item of the widget's component. What modules
 * share is in widgets/src/shared/: a module imports from it by name, `import { a, b } from './shared/sample.ts';`,
 * and the build puts the shared file into the module in place of the import, in a function of its own whose names
 * stay its own but those imported, so the built module still stands alone. A module of @antilia/rendered (#400) is
 * imported the same way, `import { startClipboard } from '@antilia/rendered/clipboard';`: the build puts in the file of
 * the vendored tarball's dist/modules/, which carries what it imports and ends with its one export, else the build
 * fails. The built files are committed into
 * crates/antilia-widgets/modules/, so building Bails needs no Node; with --check, which CI runs, it fails unless they
 * are the build of the sources.
 *
 *     node widgets/scripts/build.mjs            writes the files
 *     node widgets/scripts/build.mjs --check    fails unless they are the build of the sources
 */

import { mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { Script } from 'node:vm';

import { minify } from '../../client/scripts/minify.mjs';
import { tarball, untar, VENDOR } from './assets.mjs';

/** The modules, each a file of widgets/src/ and of the output. */
export const MODULES = ['autocomplete', 'breadcrumb', 'button', 'clipboard', 'code-editor', 'collapsible', 'columns', 'data-table', 'date-picker', 'desktop', 'dialog', 'dropdown', 'file-picker', 'floating-panel', 'infinite-list', 'menu', 'notifications', 'page-loading-veil', 'palette', 'popover', 'resizable', 'rich-text-editor', 'scrollbar', 'split-panel', 'tabs', 'theme-editor', 'time-field', 'tree-grid', 'uploader'];

/** Where the sources are. */
export const SOURCES = join(import.meta.dirname, '../src');

/** The folder of widgets/src/ of the code the modules share. */
const SHARED = 'shared';

/** An import of shared code, once the types are stripped: its names, and the file. */
const SHARED_IMPORT = /^[ \t]*import\s*\{([^}]*)\}\s*from\s*'\.\/shared\/([a-z][a-z0-9-]*)\.ts';?[ \t]*$/m;

/** An import of a module of @antilia/rendered: its names, and the module's path in dist/modules/ without .js. */
const PACKAGE_IMPORT = /^[ \t]*import\s*\{([^}]*)\}\s*from\s*'@antilia\/rendered\/([a-z][a-z0-9-]*(?:\/[a-z][a-z0-9-]*)*)';?[ \t]*$/m;

/** The libraries vendored with their licenses, each bundled and minified by its script of widgets/scripts/: CodeMirror 6 (#421) and Tiptap 3 on ProseMirror (#422). */
const VENDORED = {
	codemirror: { file: 'codemirror/codemirror.js', name: 'CodeMirror 6' },
	tiptap: { file: 'tiptap/tiptap.js', name: 'Tiptap 3 on ProseMirror' }
};

/** An import of a vendored library: its names, and the library. */
const VENDORED_IMPORT = /^[ \t]*import\s*\{([^}]*)\}\s*from\s*'(codemirror|tiptap)';?[ \t]*$/m;

/** The statement that holds a vendored library's place in a module until it is minified, as the library is already. */
const VENDORED_PLACE = '__bails_vendored__;';

/** The one export at the end of a module of @antilia/rendered: its names, each `local` or `local as exported`. */
const TRAILING_EXPORT = /^export\s*\{([^}]*)\};?\s*$/m;

/** The folder of the modules in the packed @antilia/rendered. */
const PACKAGE_MODULES = 'package/dist/modules/';

/** A name a shared file exports. */
const EXPORT = /^export\s+(?:async\s+)?(?:function\*?|const|let|class)\s+([A-Za-z_$][\w$]*)/gm;

/**
 * The modules of the vendored @antilia/rendered, as its tarball has them in dist/modules/.
 *
 * @param {string} name the tarball's name in vendor/
 * @returns {{ tarball: string, modules: Map<string, string> }} the tarball's name, and its modules by their paths in
 *   dist/modules/ without .js
 */
export function packaged(name = tarball('rendered')) {
	const modules = new Map();
	for (const [path, content] of untar(readFileSync(join(VENDOR, name)))) {
		if (path.startsWith(PACKAGE_MODULES) && path.endsWith('.js')) {
			modules.set(path.slice(PACKAGE_MODULES.length, -'.js'.length), content.toString('utf8'));
		}
	}
	return { tarball: name, modules };
}

/**
 * A module of @antilia/rendered, which a Bails module imports, in a function that gives back the names imported.
 *
 * @param {{ tarball: string, modules: Map<string, string> }} rendered the modules of the vendored @antilia/rendered
 * @param {string} name the Bails module
 * @param {string} path the module's path in dist/modules/ without .js
 * @param {string[]} names the names imported
 * @returns {string} the block that takes the import's place
 */
function packageBlock(rendered, name, path, names) {
	const code = rendered.modules.get(path);
	const where = `${rendered.tarball}: dist/modules/${path}.js`;
	if (code === undefined) {
		throw new Error(`${name}.ts: ${rendered.tarball} has no dist/modules/${path}.js`);
	}
	return standingAlone(code, where, name, names);
}

/**
 * Code that ends with its one export, in a function that gives back the names a module imports from it.
 *
 * @param {string} code the code
 * @param {string} where where the code is, for the errors
 * @param {string} name the Bails module
 * @param {string[]} names the names imported
 * @returns {string} the block that takes the import's place
 */
function standingAlone(code, where, name, names) {
	const imports = /^\s*import\b|\bimport\s*\(/m.exec(code);
	if (imports) {
		throw new Error(`${where} imports, so it does not stand alone: ${imports[0].trim()}`);
	}
	const exports = code.match(/^export\b/gm) ?? [];
	const trailing = TRAILING_EXPORT.exec(code);
	if (exports.length !== 1 || !trailing || code.slice(trailing.index + trailing[0].length).trim() !== '') {
		throw new Error(`${where} has ${exports.length} exports, not one export { … } at its end`);
	}
	const exported = new Map();
	for (const each of trailing[1].split(',').map((one) => one.trim()).filter((one) => one !== '')) {
		const [local, as = local] = each.split(/\s+as\s+/);
		exported.set(as, local);
	}
	for (const each of names) {
		if (!exported.has(each)) {
			throw new Error(`${name}.ts: ${where} exports no \`${each}\`; a module imports a name as it is exported`);
		}
	}
	const body = code.slice(0, trailing.index);
	const given = names.map((each) => (exported.get(each) === each ? each : `${each}: ${exported.get(each)}`));
	return `const { ${names.join(', ')} } = (() => {\n${body}\nreturn { ${given.join(', ')} };\n})();`;
}

/**
 * The code of the module `name` with its imports of shared code and of @antilia/rendered put in: each the file in a
 * function that gives back the names imported.
 *
 * @param {string} sources the folder of the sources
 * @param {string} name the module
 * @param {string} code the module's code, its types stripped
 * @param {() => { tarball: string, modules: Map<string, string> }} rendered gives the modules of @antilia/rendered
 * @returns {{ code: string, rendered: string | null, vendored: { library: string, block: string } | null }} the
 *   module's code, standing alone but for a vendored library's place, the tarball of @antilia/rendered it took modules
 *   from, if any, and the vendored library it imports, if any, with the block that takes its place once the module is
 *   minified
 */
function inline(sources, name, code, rendered) {
	let out = code;
	let from = null;
	let vendored = null;
	const found = VENDORED_IMPORT.exec(out);
	if (found) {
		const names = found[1]
			.split(',')
			.map((each) => each.trim())
			.filter((each) => each !== '');
		const library = found[2];
		const file = `widgets/vendor/${VENDORED[library].file}`;
		const block = standingAlone(readFileSync(join(import.meta.dirname, '../vendor', VENDORED[library].file), 'utf8'), file, name, names);
		vendored = { library, block };
		out = out.slice(0, found.index) + VENDORED_PLACE + out.slice(found.index + found[0].length);
		if (VENDORED_IMPORT.test(out)) {
			throw new Error(`${name}.ts: a module imports one vendored library at most`);
		}
	}
	for (let found = PACKAGE_IMPORT.exec(out); found; found = PACKAGE_IMPORT.exec(out)) {
		const [whole, list, path] = found;
		const names = list
			.split(',')
			.map((each) => each.trim())
			.filter((each) => each !== '');
		const modules = rendered();
		from = modules.tarball;
		const block = packageBlock(modules, name, path, names);
		out = out.slice(0, found.index) + block + out.slice(found.index + whole.length);
	}
	for (let found = SHARED_IMPORT.exec(out); found; found = SHARED_IMPORT.exec(out)) {
		const [whole, list, file] = found;
		const names = list
			.split(',')
			.map((each) => each.trim())
			.filter((each) => each !== '');
		const shared = stripTypeScriptTypes(readFileSync(join(sources, SHARED, `${file}.ts`), 'utf8'), { mode: 'strip' });
		const exported = new Set(Array.from(shared.matchAll(EXPORT), (match) => match[1]));
		for (const each of names) {
			if (!exported.has(each)) {
				throw new Error(`${name}.ts: shared/${file}.ts exports no \`${each}\`; a module imports a shared name as it is`);
			}
		}
		const body = shared.replace(/^export\s+/gm, '');
		const outside = /^\s*(?:import|export)\b.*$/m.exec(body);
		if (outside) {
			throw new Error(`shared/${file}.ts: shared code imports and exports nothing else: ${outside[0]}`);
		}
		const given = names.join(', ');
		const block = `const { ${given} } = (() => {\n${body}\nreturn { ${given} };\n})();`;
		out = out.slice(0, found.index) + block + out.slice(found.index + whole.length);
	}
	return { code: out, rendered: from, vendored };
}

/** Where the built modules go. */
export const OUTPUT = join(import.meta.dirname, '../../crates/antilia-widgets/modules');

/**
 * @param {string} name the module
 * @param {string | null} rendered the tarball of @antilia/rendered it took modules from, if any
 * @param {string | null} vendored the vendored library it holds, if any
 */
function banner(name, rendered, vendored) {
	if (vendored) {
		const { file, name: library } = VENDORED[vendored];
		const folder = `widgets/vendor/${file.slice(0, file.indexOf('/') + 1)}`;
		return `/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/${name}.ts, Apache-2.0, and ${library} of ${folder}, MIT, its licenses in LICENSE there, by widgets/scripts/build.mjs. */`;
	}
	return rendered
		? `/* The browser side of the widgets of antilia-widgets, built from widgets/src/${name}.ts and the modules of @antilia/rendered in widgets/vendor/${rendered} by widgets/scripts/build.mjs. Apache-2.0. */`
		: `/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/${name}.ts by widgets/scripts/build.mjs. Apache-2.0. */`;
}

/**
 * Builds the modules.
 *
 * @param {string} sources the folder of the sources
 * @param {() => { tarball: string, modules: Map<string, string> }} rendered gives the modules of @antilia/rendered,
 *   those of the vendored tarball unless told
 * @returns {Map<string, string>} the built modules, by their file names
 */
export function build(sources = SOURCES, rendered = packaged) {
	const out = new Map();
	let modules;
	const once = () => (modules ??= rendered());
	for (const name of MODULES) {
		const source = readFileSync(join(sources, `${name}.ts`), 'utf8');
		const inlined = inline(sources, name, stripTypeScriptTypes(source, { mode: 'strip' }), once);
		const code = inlined.code;
		const outside = /^\s*(?:import|export)\b.*$/m.exec(code);
		if (outside) {
			throw new Error(`${name}.ts: a module of the widgets stands alone, with no import or export: ${outside[0]}`);
		}
		let minified = minify(code);
		if (inlined.vendored) {
			const at = minified.indexOf(VENDORED_PLACE);
			minified = `${minified.slice(0, at)}\n${inlined.vendored.block}\n${minified.slice(at + VENDORED_PLACE.length)}`;
		}
		const built = `${banner(name, inlined.rendered, inlined.vendored?.library ?? null)}\n${minified}\n`;
		// It must read as JavaScript; a module is strict, so its scope keeps its declarations to itself.
		new Script(`"use strict";${built}`, { filename: `${name}.js` });
		out.set(`${name}.js`, built);
	}
	return out;
}

/**
 * What differs between the built modules and those committed in `output`.
 *
 * @param {Map<string, string>} built the built modules
 * @param {string} output the folder of those committed
 * @returns {string[]} the differences, each a sentence
 */
export function differences(built, output = OUTPUT) {
	const found = [];
	let present = [];
	try {
		present = readdirSync(output);
	} catch {
		// None committed: each is missing.
	}
	for (const file of present) {
		if (!built.has(file)) {
			found.push(`${join(output, file)} is no module of widgets/src`);
		}
	}
	for (const [file, content] of built) {
		let committed;
		try {
			committed = readFileSync(join(output, file), 'utf8');
		} catch {
			found.push(`${join(output, file)} is missing`);
			continue;
		}
		if (committed !== content) {
			found.push(`${join(output, file)} is not the build of widgets/src/${file.replace(/\.js$/, '.ts')}`);
		}
	}
	return found;
}

/**
 * Writes the built modules into `output`, and takes out of it the files of modules that are no more.
 *
 * @param {Map<string, string>} built the built modules
 * @param {string} output the folder
 */
export function write(built, output = OUTPUT) {
	mkdirSync(output, { recursive: true });
	for (const file of readdirSync(output)) {
		if (!built.has(file)) {
			rmSync(join(output, file));
		}
	}
	for (const [file, content] of built) {
		writeFileSync(join(output, file), content);
	}
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
	const built = build();
	if (process.argv.includes('--check')) {
		const found = differences(built);
		if (found.length > 0) {
			console.error(found.join('\n'));
			console.error('Run `node widgets/scripts/build.mjs` and commit what it writes.');
			process.exit(1);
		}
		console.log(`The widgets' own modules are the build of widgets/src: ${[...built.keys()].join(', ')}`);
	} else {
		write(built);
		console.log(`Built ${[...built.keys()].join(', ')} into ${OUTPUT}`);
	}
}
