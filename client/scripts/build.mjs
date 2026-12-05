/*
 * Builds the client without dependencies: Node strips the types of each module of src/ (module.stripTypeScriptTypes),
 * the modules are put one after the other in one function, without their imports and exports, and the result is
 * minified. The built file is committed (crates/bails/assets/client.js), so building Bails needs no Node; the tests
 * check that it is the build of the sources.
 *
 *     node scripts/build.mjs     writes the file
 */

import { readFile, writeFile } from 'node:fs/promises';
import { stripTypeScriptTypes } from 'node:module';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { Script } from 'node:vm';

import { minify } from './minify.mjs';

/** The modules, each after those it imports. */
export const MODULES = ['protocol', 'topics', 'morph', 'veil', 'push', 'download', 'client', 'upload', 'main'];

/** Where the built client goes. */
export const OUTPUT = join(import.meta.dirname, '../../crates/bails/assets/client.js');

const BANNER = "/* Bails' JavaScript client, built from client/src by client/scripts/build.mjs. MIT OR Apache-2.0. */";

/**
 * @returns {Promise<string>} the built client
 */
export async function build() {
	const declared = new Map();
	const parts = [];
	for (const name of MODULES) {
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
	const client = `${BANNER}\n(()=>{"use strict";\n${minify(parts.join('\n'))}\n})();\n`;
	new Script(client, { filename: 'client.js' });
	return client;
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
	const client = await build();
	await writeFile(OUTPUT, client);
	console.log(`${OUTPUT}: ${client.length} bytes`);
}
