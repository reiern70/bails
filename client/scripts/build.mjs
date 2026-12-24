/*
 * Builds the client without dependencies: Node strips the types of each module of src/ (module.stripTypeScriptTypes),
 * the modules are put one after the other in one function, without their imports and exports, and the result is
 * minified. The built file is committed (crates/bails/assets/client.js), so building Bails needs no Node; the tests
 * check that it is the build of the sources. The development aids (#184) are built the same way into a file of their
 * own (crates/bails/assets/debug.js), which only an application in development mode that asks for them serves.
 *
 *     node scripts/build.mjs     writes the files
 */

import { readFile, writeFile } from 'node:fs/promises';
import { stripTypeScriptTypes } from 'node:module';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { Script } from 'node:vm';

import { minify } from './minify.mjs';

/** The modules, each after those it imports. */
export const MODULES = ['protocol', 'topics', 'trusted', 'morph', 'caught', 'veil', 'push', 'selectors', 'download', 'tabs', 'warning', 'expiry', 'lazy', 'lost', 'removal', 'client', 'upload', 'main'];

/** Where the built client goes. */
export const OUTPUT = join(import.meta.dirname, '../../crates/bails/assets/client.js');

/** The modules of the development aids (#184), each after those it imports. */
export const DEBUG_MODULES = ['inspector', 'debug', 'debug-main'];

/** Where the built development aids go. */
export const DEBUG_OUTPUT = join(import.meta.dirname, '../../crates/bails/assets/debug.js');

const BANNER = "/* Bails' JavaScript client, built from client/src by client/scripts/build.mjs. Apache-2.0. */";

const DEBUG_BANNER =
	"/* Bails' development aids, built from client/src by client/scripts/build.mjs, served in development mode only. Apache-2.0. */";

/**
 * @returns {Promise<string>} the built client
 */
export async function build() {
	return bundle(MODULES, BANNER, 'client.js');
}

/**
 * @returns {Promise<string>} the built development aids
 */
export async function buildDebug() {
	return bundle(DEBUG_MODULES, DEBUG_BANNER, 'debug.js');
}

/**
 * @param {string[]} modules the modules of src/, each after those it imports
 * @param {string} banner the comment the file starts with
 * @param {string} filename the file's name, for the errors of its check
 * @returns {Promise<string>} the modules, built into one script
 */
async function bundle(modules, banner, filename) {
	const declared = new Map();
	const parts = [];
	for (const name of modules) {
		const source = await readFile(join(import.meta.dirname, `../src/${name}.ts`), 'utf8');
		const code = unmodule(name, stripTypeScriptTypes(source, { mode: 'strip' }));
		for (const [, declaration] of code.matchAll(/^(?:async\s+)?(?:function\*?|const|let|var|class)\s+([\w$]+)/gm)) {
			if (declared.has(declaration)) {
				throw new Error(`${name}.ts declares ${declaration}, which ${declared.get(declaration)}.ts declares too`);
			}
			declared.set(declaration, name);
		}
		parts.push(code);
	}
	const built = `${banner}\n(()=>{"use strict";\n${minify(parts.join('\n'))}\n})();\n`;
	new Script(built, { filename });
	return built;
}

/**
 * A module without its imports of the other modules and with its exports as plain declarations.
 *
 * @param {string} name the module, for the errors
 * @param {string} code its JavaScript
 */
function unmodule(name, code) {
	const plain = code
		.replace(/^import\s+(?:[^;]*?\s+from\s+)?'\.\/[\w-]+\.ts';/gms, (statement) => statement.replace(/[^\n]/g, ' '))
		.replace(/^export\s+(?=(?:async\s+)?(?:function|const|let|class)\b)/gm, '');
	const left = /^\s*(?:import|export)\b.*$/m.exec(plain);
	if (left) {
		throw new Error(`${name}.ts: the build takes only imports of ./<module>.ts and exported declarations: ${left[0]}`);
	}
	return plain;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
	for (const [output, built] of [
		[OUTPUT, await build()],
		[DEBUG_OUTPUT, await buildDebug()]
	]) {
		await writeFile(output, built);
		console.log(`${output}: ${built.length} bytes`);
	}
}
