/*
 * Builds the browser side of the widgets with esbuild: one ES module per widget, from src/widgets/<widget>.ts with what
 * it takes of @antilia/core, the code they share in chunks named with a hash of their content, so a page has one
 * mounter and one host whatever widgets it loads; each widget's style sheet, from @antilia/core's styles/ and its own
 * in styles/; and the looks, light, dark and the browser's, from styles/look.css. It writes them into
 * crates/bails-widgets/assets/, and their table into crates/bails-widgets/src/assets.rs. Both are committed, so
 * building Bails needs no Node; the tests check that they are the build of the sources.
 *
 *     node scripts/build.mjs     writes the files
 */

import { build as esbuild } from 'esbuild';
import { mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

/**
 * The widgets: each its module, src/widgets/<widget>.ts, the style sheets of @antilia/core it takes, and those of its
 * own, from styles/, after them; a widget the server draws alone, as the wizard, has no module (script: false).
 */
export const WIDGETS = [
	{ name: 'autocomplete', styles: ['autocomplete.css', 'chips.css', 'scrollbar.css'] },
	{ name: 'chips', styles: ['autocomplete.css', 'chips.css', 'scrollbar.css'] },
	{ name: 'clipboard', styles: ['clipboard.css'], own: ['clipboard.css'] },
	{ name: 'data-table', styles: ['data-table.css'] },
	{ name: 'date-picker', styles: ['date-picker.css'] },
	{ name: 'dialog', styles: ['modal.css'] },
	{ name: 'dropdown', styles: ['dropdown.css', 'chips.css', 'scrollbar.css'] },
	{ name: 'notifications', styles: ['notifications.css'] },
	{ name: 'tabs', styles: ['tabs.css', 'menu.css'], own: ['tabs.css'] },
	{ name: 'uploader', styles: ['button.css', 'progress-bar.css', 'upload.css'] },
	{ name: 'wizard', styles: ['wizard.css', 'button.css'], script: false }
];

/** Where the files go. */
export const ASSETS = join(import.meta.dirname, '../../crates/bails-widgets/assets');

/** Where their table goes. */
export const TABLE = join(import.meta.dirname, '../../crates/bails-widgets/src/assets.rs');

/** The version of @antilia/core the build takes, the tag of Advanced Widgets it was packed from. */
export const CORE = 'Advanced Widgets v11.0.0-RC12';

const BANNER =
	`/* bails-widgets, built from widgets/ by widgets/scripts/build.mjs. MIT OR Apache-2.0. With @antilia/core of ` +
	`${CORE}, Apache-2.0. */`;

const require = createRequire(import.meta.url);

/** The folder of @antilia/core's modules. */
export const CORE_MODULES = join(require.resolve('@antilia/core/styles/clipboard.css'), '../../dist');

/**
 * Resolves `@antilia/core/<module>` to that module of @antilia/core, past its exports, which name only its index: the
 * index re-exports every component, and esbuild makes a chunk of each dynamic import() it meets, used or not, such as
 * the code editor's languages. A widget takes only the modules it imports.
 */
const coreModules = {
	name: 'antilia-core-modules',
	setup(build) {
		build.onResolve({ filter: /^@antilia\/core\/[\w-]+$/ }, (args) => ({
			path: join(CORE_MODULES, `${args.path.slice('@antilia/core/'.length)}.js`)
		}));
	}
};

/**
 * @returns {Promise<Map<string, string>>} the built files, by their names in assets/, and the table, under
 *     'assets.rs'
 */
export async function build() {
	const files = new Map();
	const scripts = await esbuild({
		absWorkingDir: join(import.meta.dirname, '..'),
		entryPoints: WIDGETS.filter(({ script }) => script !== false).map(({ name }) => ({
			in: `src/widgets/${name}.ts`,
			out: name
		})),
		bundle: true,
		splitting: true,
		format: 'esm',
		target: 'es2022',
		minify: true,
		legalComments: 'none',
		charset: 'utf8',
		banner: { js: BANNER },
		entryNames: '[name]',
		chunkNames: 'chunk-[hash]',
		outdir: 'out',
		write: false,
		logLevel: 'silent',
		plugins: [coreModules]
	});
	for (const file of scripts.outputFiles) {
		files.set(file.path.split('/').pop(), file.text);
	}
	for (const { name, styles, own = [] } of WIDGETS) {
		const css = [
			...styles.map((style) => require.resolve(`@antilia/core/styles/${style}`)),
			...own.map((style) => join(import.meta.dirname, '../styles', style))
		].map((path) => `@import ${JSON.stringify(path)};`);
		files.set(`${name}.css`, await stylesheet(css.join('\n')));
	}
	files.set('look.css', await stylesheet(looks(await readFile(join(import.meta.dirname, '../styles/look.css'), 'utf8'))));
	files.set('assets.rs', table(files));
	return files;
}

/**
 * @param {string} css a style sheet, which may import others
 * @returns {Promise<string>} it with what it imports, minified
 */
async function stylesheet(css) {
	const built = await esbuild({
		stdin: { contents: css, loader: 'css', resolveDir: join(import.meta.dirname, '..') },
		bundle: true,
		minify: true,
		legalComments: 'none',
		charset: 'utf8',
		loader: { '.svg': 'dataurl' },
		banner: { css: BANNER },
		write: false,
		logLevel: 'silent'
	});
	return built.outputFiles[0].text;
}

/**
 * The looks with the browser's dark one: the declarations of the dark look for the browser's, when it prefers dark
 * colors.
 *
 * @param {string} css styles/look.css
 */
function looks(css) {
	const dark = /\.antilia-theme-dark\s*\{([^}]*)\}/.exec(css);
	if (!dark) {
		throw new Error('styles/look.css has no .antilia-theme-dark');
	}
	return `${css}\n@media (prefers-color-scheme: dark) {\n.antilia-theme-browser {${dark[1]}}\n}\n`;
}

/**
 * The table of the files, which the crate reads with its macro `assets!`: each file with its kind, the scripts of
 * the widgets, the chunks they share, and the style sheets.
 *
 * @param {Map<string, string>} files the built files
 */
function table(files) {
	const lines = [...files.keys()].sort().map((file) => {
		const kind = file.startsWith('chunk-') ? 'chunk' : file.endsWith('.css') ? 'style' : 'script';
		const name = file.replace(/\.(js|css)$/, (extension) => `_${extension.slice(1)}`).replace(/-/g, '_').toUpperCase();
		return `    ${kind} ${name} "${file}";`;
	});
	return [
		'// The files of the browser side of the widgets in `assets/`, as `widgets/scripts/build.mjs` wrote them: do not',
		'// edit, run `npm run build` in `widgets/`.',
		'',
		'assets! {',
		...lines,
		'}',
		''
	].join('\n');
}

/**
 * Writes the built files into assets/ and the table, and takes out of assets/ the files of an older build.
 *
 * @param {Map<string, string>} files the built files
 */
export async function write(files) {
	await mkdir(ASSETS, { recursive: true });
	for (const file of await readdir(ASSETS)) {
		if (!files.has(file)) {
			await rm(join(ASSETS, file));
		}
	}
	for (const [file, text] of files) {
		await writeFile(file === 'assets.rs' ? TABLE : join(ASSETS, file), text);
	}
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
	const files = await build();
	await write(files);
	for (const [file, text] of files) {
		console.log(`${file}: ${text.length} bytes`);
	}
}
