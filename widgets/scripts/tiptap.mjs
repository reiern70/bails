// Bundles Tiptap 3 on ProseMirror into vendor/tiptap/ with the licenses of what the bundle holds (#422): `node widgets/scripts/tiptap.mjs`.

import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

/** The packages, each at its exact version. */
export const PACKAGES = {
	'@tiptap/core': '3.35.2',
	'@tiptap/pm': '3.35.2',
	'@tiptap/extension-blockquote': '3.35.2',
	'@tiptap/extension-bold': '3.35.2',
	'@tiptap/extension-code': '3.35.2',
	'@tiptap/extension-code-block': '3.35.2',
	'@tiptap/extension-document': '3.35.2',
	'@tiptap/extension-hard-break': '3.35.2',
	'@tiptap/extension-heading': '3.35.2',
	'@tiptap/extension-horizontal-rule': '3.35.2',
	'@tiptap/extension-image': '3.35.2',
	'@tiptap/extension-italic': '3.35.2',
	'@tiptap/extension-link': '3.35.2',
	'@tiptap/extension-list': '3.35.2',
	'@tiptap/extension-paragraph': '3.35.2',
	'@tiptap/extension-strike': '3.35.2',
	'@tiptap/extension-subscript': '3.35.2',
	'@tiptap/extension-superscript': '3.35.2',
	'@tiptap/extension-table': '3.35.2',
	'@tiptap/extension-text': '3.35.2',
	'@tiptap/extension-underline': '3.35.2',
	'@tiptap/extensions': '3.35.2',
	'@tiptap/markdown': '3.35.2'
};

const ESBUILD = '0.28.2';

/** What the bundle exports, by package: the names of the browser's own, which the bundle uses, renamed. */
const ENTRY = `
export { Editor, Extension, Mark, Node as TiptapNode, mergeAttributes } from '@tiptap/core';
export { DOMParser as SchemaParser } from '@tiptap/pm/model';
export { NodeSelection, Plugin, PluginKey, TextSelection } from '@tiptap/pm/state';
export { Decoration, DecorationSet } from '@tiptap/pm/view';
export { Blockquote } from '@tiptap/extension-blockquote';
export { Bold } from '@tiptap/extension-bold';
export { Code } from '@tiptap/extension-code';
export { CodeBlock } from '@tiptap/extension-code-block';
export { Document as DocumentNode } from '@tiptap/extension-document';
export { HardBreak } from '@tiptap/extension-hard-break';
export { Heading } from '@tiptap/extension-heading';
export { HorizontalRule } from '@tiptap/extension-horizontal-rule';
export { Image as ImageNode } from '@tiptap/extension-image';
export { Italic } from '@tiptap/extension-italic';
export { Link } from '@tiptap/extension-link';
export { BulletList, ListItem, ListKeymap, OrderedList, TaskItem, TaskList } from '@tiptap/extension-list';
export { Paragraph } from '@tiptap/extension-paragraph';
export { Strike } from '@tiptap/extension-strike';
export { Subscript } from '@tiptap/extension-subscript';
export { Superscript } from '@tiptap/extension-superscript';
export { Table, TableCell, TableHeader, TableRow } from '@tiptap/extension-table';
export { Text as TextNode } from '@tiptap/extension-text';
export { Underline } from '@tiptap/extension-underline';
export { CharacterCount, Dropcursor, Gapcursor, Placeholder, TrailingNode, UndoRedo } from '@tiptap/extensions';
export { Markdown } from '@tiptap/markdown';
`;

/** Where the bundle and its licenses go. */
export const FOLDER = join(import.meta.dirname, '../vendor/tiptap');

function run(folder, command, args) {
	execFileSync(command, args, { cwd: folder, stdio: ['ignore', 'ignore', 'inherit'] });
}

/** The package a file of node_modules belongs to, `@scope/name` or `name`. */
function packageOf(path) {
	const parts = path.split('node_modules/').pop().split('/');
	return parts[0].startsWith('@') ? `${parts[0]}/${parts[1]}` : parts[0];
}

const work = mkdtempSync(join(tmpdir(), 'tiptap-'));
try {
	writeFileSync(join(work, 'package.json'), JSON.stringify({ name: 'tiptap-bundle', private: true, type: 'module' }));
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
		'--metafile=meta.json',
		'--outfile=bundle.js'
	]);
	const { inputs } = JSON.parse(readFileSync(join(work, 'meta.json'), 'utf8'));
	const bundled = new Set(
		Object.keys(inputs)
			.filter((path) => path.includes('node_modules/'))
			.map(packageOf)
	);
	const installed = [];
	const licenses = [];
	for (const name of [...bundled].sort()) {
		const folder = join(work, 'node_modules', name);
		const { version, license } = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'));
		const file = readdirSync(folder).find((each) => /^LICEN[CS]E/i.test(each));
		if (license !== 'MIT' || !file) {
			throw new Error(`${name} ${version}: its license is ${license}, ${file ?? 'with no file'}; only MIT goes in`);
		}
		installed.push(`${name} ${version}`);
		licenses.push(`${name} ${version}\n\n${readFileSync(join(folder, file), 'utf8').trim()}\n`);
	}
	const banner = `/* Tiptap 3 on ProseMirror, MIT, bundled by widgets/scripts/tiptap.mjs from ${installed.join(', ')}; their licenses are in LICENSE. */`;
	mkdirSync(FOLDER, { recursive: true });
	const bundle = readFileSync(join(work, 'bundle.js'), 'utf8').trim();
	const end = bundle.lastIndexOf('export{');
	if (end < 0) {
		throw new Error('the bundle ends with no export { … }');
	}
	writeFileSync(join(FOLDER, 'tiptap.js'), `${banner}\n${bundle.slice(0, end)}\n${bundle.slice(end)}\n`);
	writeFileSync(join(FOLDER, 'LICENSE'), licenses.join('\n----\n\n'));
} finally {
	rmSync(work, { recursive: true, force: true });
}
