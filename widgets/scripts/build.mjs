/*
 * Builds the widgets' own modules (#229), the browser side Bails writes itself for the widgets of antilia-widgets that
 * the server renders, without dependencies, as the client's build does (client/scripts/build.mjs): Node strips the
 * types of each module of widgets/src/, and the client's minifier makes it smaller. Each module is one ES module that
 * stands alone, with no import and no export: the page loads it as a head item of the widget's component. What modules
 * share is in widgets/src/shared/: a module imports from it by name, `import { a, b } from './shared/listbox.ts';`,
 * and the build puts the shared file into the module in place of the import, in a function of its own whose names
 * stay its own but those imported, so the built module still stands alone. The built files are committed into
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

/** The modules, each a file of widgets/src/ and of the output. */
export const MODULES = ['autocomplete', 'clipboard', 'data-table', 'date-picker', 'dialog', 'dropdown', 'menu', 'notifications', 'tabs', 'uploader'];

/** Where the sources are. */
export const SOURCES = join(import.meta.dirname, '../src');

/** The folder of widgets/src/ of the code the modules share. */
const SHARED = 'shared';

/** An import of shared code, once the types are stripped: its names, and the file. */
const SHARED_IMPORT = /^[ \t]*import\s*\{([^}]*)\}\s*from\s*'\.\/shared\/([a-z][a-z0-9-]*)\.ts';?[ \t]*$/m;

/** A name a shared file exports. */
const EXPORT = /^export\s+(?:async\s+)?(?:function\*?|const|let|class)\s+([A-Za-z_$][\w$]*)/gm;

/**
 * The code of the module `name` with its imports of shared code put in: each the shared file in a function that gives
 * back the names imported.
 *
 * @param {string} sources the folder of the sources
 * @param {string} name the module
 * @param {string} code the module's code, its types stripped
 * @returns {string} the module's code, standing alone
 */
function inline(sources, name, code) {
	let out = code;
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
	return out;
}

/** Where the built modules go. */
export const OUTPUT = join(import.meta.dirname, '../../crates/antilia-widgets/modules');

/**
 * @param {string} name the module
 */
function banner(name) {
	return `/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/${name}.ts by widgets/scripts/build.mjs. Apache-2.0. */`;
}

/**
 * Builds the modules.
 *
 * @param {string} sources the folder of the sources
 * @returns {Map<string, string>} the built modules, by their file names
 */
export function build(sources = SOURCES) {
	const out = new Map();
	for (const name of MODULES) {
		const source = readFileSync(join(sources, `${name}.ts`), 'utf8');
		const code = inline(sources, name, stripTypeScriptTypes(source, { mode: 'strip' }));
		const outside = /^\s*(?:import|export)\b.*$/m.exec(code);
		if (outside) {
			throw new Error(`${name}.ts: a module of the widgets stands alone, with no import or export: ${outside[0]}`);
		}
		const built = `${banner(name)}\n${minify(code)}\n`;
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
