// Bundles CodeMirror 6 into vendor/codemirror/ with its licenses (#421): `node widgets/scripts/codemirror.mjs`.

import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

/** The packages, each at its exact version. */
export const PACKAGES = {
	'@codemirror/autocomplete': '6.20.4',
	'@codemirror/commands': '6.11.2',
	'@codemirror/lang-java': '6.0.2',
	'@codemirror/lang-javascript': '6.2.5',
	'@codemirror/lang-json': '6.0.2',
	'@codemirror/lang-markdown': '6.5.3',
	'@codemirror/language': '6.13.1',
	'@codemirror/lint': '6.9.8',
	'@codemirror/search': '6.7.3',
	'@codemirror/state': '6.7.6',
	'@codemirror/view': '6.44.2',
	'@lezer/common': '1.5.7',
	'@lezer/highlight': '1.2.5',
	'@lezer/lr': '1.4.13'
};

const ESBUILD = '0.28.2';

/** What the bundle exports, by package. */
const ENTRY = `
export { EditorSelection, EditorState, Compartment } from '@codemirror/state';
export { EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter, highlightSpecialChars,
	drawSelection, dropCursor, rectangularSelection, crosshairCursor, placeholder, showPanel } from '@codemirror/view';
export { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
export { search, searchKeymap, highlightSelectionMatches } from '@codemirror/search';
export { StreamLanguage, syntaxHighlighting, bracketMatching, foldGutter, foldKeymap, indentOnInput,
	indentUnit, bracketMatchingHandle, continuedIndent, defineLanguageFacet, delimitedIndent, flatIndent, foldInside,
	foldNodeProp, foldService, HighlightStyle, indentNodeProp, indentService, Language, LanguageDescription,
	LanguageSupport, LRLanguage, sublanguageProp, syntaxTree } from '@codemirror/language';
export { closeBrackets, closeBracketsKeymap, completeFromList, ifNotIn, snippetCompletion } from '@codemirror/autocomplete';
export { java } from '@codemirror/lang-java';
export { javascript } from '@codemirror/lang-javascript';
export { json } from '@codemirror/lang-json';
export { markdown, markdownLanguage } from '@codemirror/lang-markdown';
export { setDiagnostics } from '@codemirror/lint';
export { classHighlighter, highlightTree, styleTags, tags } from '@lezer/highlight';
export { IterMode, NodeProp, NodeWeakMap, parseMixed } from '@lezer/common';
export { ContextTracker, ExternalTokenizer, LocalTokenGroup, LRParser } from '@lezer/lr';
`;

/** Where the bundle and its licenses go. */
export const FOLDER = join(import.meta.dirname, '../vendor/codemirror');

function run(folder, command, args) {
	execFileSync(command, args, { cwd: folder, stdio: ['ignore', 'ignore', 'inherit'] });
}

const work = mkdtempSync(join(tmpdir(), 'codemirror-'));
try {
	writeFileSync(join(work, 'package.json'), JSON.stringify({ name: 'codemirror-bundle', private: true, type: 'module' }));
	const exact = Object.entries(PACKAGES).map(([name, version]) => `${name}@${version}`);
	run(work, 'npm', ['install', '--no-audit', '--no-fund', '--save-exact', `esbuild@${ESBUILD}`, ...exact]);
	writeFileSync(join(work, 'entry.js'), ENTRY);
	run(work, 'npx', [
		'esbuild',
		'entry.js',
		'--bundle',
		'--format=esm',
		'--minify',
		'--legal-comments=none',
		'--target=es2022',
		'--outfile=bundle.js'
	]);
	const installed = [];
	const licenses = [];
	const modules = join(work, 'node_modules');
	for (const scope of readdirSync(modules).filter((each) => !each.startsWith('.') && !each.startsWith('esbuild'))) {
		const names = scope.startsWith('@') ? readdirSync(join(modules, scope)).map((each) => `${scope}/${each}`) : [scope];
		for (const name of names.filter((each) => !each.startsWith('@esbuild/'))) {
			const folder = join(modules, name);
			const { version, license } = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'));
			const file = readdirSync(folder).find((each) => /^LICEN[CS]E/i.test(each));
			if (license !== 'MIT' || !file) {
				throw new Error(`${name} ${version}: its license is ${license}, ${file ?? 'with no file'}; only MIT goes in`);
			}
			installed.push(`${name} ${version}`);
			licenses.push(`${name} ${version}\n\n${readFileSync(join(folder, file), 'utf8').trim()}\n`);
		}
	}
	const banner = `/* CodeMirror 6, MIT, bundled by widgets/scripts/codemirror.mjs from ${installed.join(', ')}; their licenses are in LICENSE. */`;
	mkdirSync(FOLDER, { recursive: true });
	const bundle = readFileSync(join(work, 'bundle.js'), 'utf8').trim();
	const end = bundle.lastIndexOf('export{');
	if (end < 0) {
		throw new Error('the bundle ends with no export { … }');
	}
	writeFileSync(join(FOLDER, 'codemirror.js'), `${banner}\n${bundle.slice(0, end)}\n${bundle.slice(end)}\n`);
	writeFileSync(join(FOLDER, 'LICENSE'), licenses.join('\n----\n\n'));
} finally {
	rmSync(work, { recursive: true, force: true });
}
