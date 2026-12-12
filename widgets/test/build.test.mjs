/*
 * The build of the widgets' own modules (#229): the committed files are the build of the sources, and the check finds
 * a build that is not, as after a source changed without building it again. With Node alone: node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

import { MODULES, OUTPUT, SOURCES, build, differences, packaged, write } from '../scripts/build.mjs';

const SCRIPT = join(import.meta.dirname, '../scripts/build.mjs');

test('the committed modules are the build of the sources', () => {
	assert.deepEqual(differences(build()), []);
	const check = spawnSync(process.execPath, [SCRIPT, '--check'], { encoding: 'utf8' });
	assert.equal(check.status, 0, check.stderr);
});

test('a module built from a changed source is not the one committed, and the check says which', () => {
	const sources = mkdtempSync(join(tmpdir(), 'bails-widgets-src-'));
	try {
		cpSync(SOURCES, sources, { recursive: true });
		const source = join(sources, 'notifications.ts');
		writeFileSync(source, readFileSync(source, 'utf8').replace('bailsAdapter());', 'bailsAdapter(), document);'));

		const found = differences(build(sources));
		assert.equal(found.length, 1, found.join('\n'));
		assert.match(found[0], /notifications\.js is not the build of widgets\/src\/notifications\.ts$/);
	} finally {
		rmSync(sources, { recursive: true, force: true });
	}
});

test('the check fails on a stale build, a missing one and a file of no module', () => {
	const output = mkdtempSync(join(tmpdir(), 'bails-widgets-out-'));
	try {
		const built = build();
		write(built, output);
		assert.deepEqual(differences(built, output), []);

		writeFileSync(join(output, 'notifications.js'), `${readFileSync(join(OUTPUT, 'notifications.js'), 'utf8')};`);
		writeFileSync(join(output, 'old.js'), '');
		assert.deepEqual(differences(built, output), [
			`${join(output, 'old.js')} is no module of widgets/src`,
			`${join(output, 'notifications.js')} is not the build of widgets/src/notifications.ts`
		]);

		rmSync(join(output, 'notifications.js'));
		assert.ok(differences(built, output).includes(`${join(output, 'notifications.js')} is missing`));
	} finally {
		rmSync(output, { recursive: true, force: true });
	}
});

test('a module stands alone: an import is refused', () => {
	const sources = mkdtempSync(join(tmpdir(), 'bails-widgets-src-'));
	try {
		for (const name of MODULES) {
			writeFileSync(join(sources, `${name}.ts`), "import { a } from './a.ts';\nconsole.log(a);\n");
		}
		assert.throws(() => build(sources), /stands alone, with no import or export/);
	} finally {
		rmSync(sources, { recursive: true, force: true });
	}
});

test('a module imports shared code by name, and the build puts it in: the built module stands alone', () => {
	const sources = mkdtempSync(join(tmpdir(), 'bails-widgets-src-'));
	try {
		cpSync(SOURCES, sources, { recursive: true });
		mkdirSync(join(sources, 'shared'), { recursive: true });
		writeFileSync(
			join(sources, 'shared', 'sample.ts'),
			"const HIDDEN = 'kept inside';\nexport function shout(text: string): string {\n\treturn `${text}!`;\n}\n" +
				'export const LOUD = 2;\nexport interface Shape {\n\tside: number;\n}\n'
		);
		const source = join(sources, 'notifications.ts');
		writeFileSync(
			source,
			`import {\n\ttype Shape,\n\tLOUD,\n\tshout\n} from './shared/sample.ts';\n` +
				`const shape: Shape = { side: LOUD };\nconsole.log(shout(String(shape.side)));\n${readFileSync(source, 'utf8')}`
		);

		const built = build(sources).get('notifications.js');
		assert.match(built, /const\{LOUD,shout\}=\(\(\)=>\{/);
		assert.match(built, /return\{LOUD,shout\};?\}\)\(\);/);
		assert.match(built, /const HIDDEN='kept inside'/);
		assert.doesNotMatch(built, /^\s*(?:import|export)\b/m);
		assert.doesNotMatch(built, /sample\.ts/);
	} finally {
		rmSync(sources, { recursive: true, force: true });
	}
});

test('a module imports only what shared code exports, and shared code imports and exports nothing else', () => {
	const sources = mkdtempSync(join(tmpdir(), 'bails-widgets-src-'));
	try {
		cpSync(SOURCES, sources, { recursive: true });
		mkdirSync(join(sources, 'shared'), { recursive: true });
		const source = join(sources, 'notifications.ts');
		const original = readFileSync(source, 'utf8');
		writeFileSync(join(sources, 'shared', 'sample.ts'), 'function inner(): number {\n\treturn 1;\n}\nexport const ONE = inner();\n');

		writeFileSync(source, `import { inner } from './shared/sample.ts';\nconsole.log(inner());\n${original}`);
		assert.throws(() => build(sources), /shared\/sample\.ts exports no `inner`/);

		writeFileSync(source, `import { ONE as one } from './shared/sample.ts';\nconsole.log(one);\n${original}`);
		assert.throws(() => build(sources), /exports no `ONE as one`/);

		writeFileSync(source, `import { ONE } from './shared/sample.ts';\nconsole.log(ONE);\n${original}`);
		writeFileSync(join(sources, 'shared', 'sample.ts'), "import { x } from './x.ts';\nexport const ONE = x;\n");
		assert.throws(() => build(sources), /shared code imports and exports nothing else/);
	} finally {
		rmSync(sources, { recursive: true, force: true });
	}
});

test('a change of shared code leaves stale the modules that import it', () => {
	const sources = mkdtempSync(join(tmpdir(), 'bails-widgets-src-'));
	const output = mkdtempSync(join(tmpdir(), 'bails-widgets-modules-'));
	try {
		cpSync(SOURCES, sources, { recursive: true });
		mkdirSync(join(sources, 'shared'), { recursive: true });
		const shared = join(sources, 'shared', 'sample.ts');
		writeFileSync(shared, 'export const GAP = 4;\n');
		const source = join(sources, 'notifications.ts');
		writeFileSync(source, `import { GAP } from './shared/sample.ts';\nconsole.log(GAP);\n${readFileSync(source, 'utf8')}`);
		write(build(sources), output);
		writeFileSync(shared, 'export const GAP = 6;\n');

		const found = differences(build(sources), output);
		assert.deepEqual(found, [`${join(output, 'notifications.js')} is not the build of widgets/src/notifications.ts`]);
	} finally {
		rmSync(sources, { recursive: true, force: true });
		rmSync(output, { recursive: true, force: true });
	}
});

test('a built module has no import or export', () => {
	for (const [file, code] of build()) {
		assert.doesNotMatch(code, /^\s*(?:import|export)\b/m, file);
	}
});

/**
 * A built module without the library it holds, vendored: CodeMirror 6 (#421) or Tiptap 3 on ProseMirror (#422), which
 * set functions as the handlers of their own elements.
 */
function withoutVendored(code) {
	const start = code.search(/\/\* (?:CodeMirror 6|Tiptap 3 on ProseMirror), MIT, bundled by/);
	return start < 0 ? code : code.slice(0, start) + code.slice(code.indexOf('\nreturn {', start));
}

/** The vendored Tiptap of a built module, without the rest. */
function vendoredTiptap(code) {
	const start = code.indexOf('/* Tiptap 3 on ProseMirror, MIT, bundled by');
	return start < 0 ? '' : code.slice(start, code.indexOf('\nreturn {', start));
}

/** Markup set from text. */
const MARKUP_SET = /\.innerHTML\s*=(?!=)|\.outerHTML\s*=(?!=)|insertAdjacentHTML/g;

test('a built module has no eval, no inline handler and no markup set from text', () => {
	for (const [file, code] of build()) {
		assert.doesNotMatch(code, /\beval\(|new Function\(/, file);
		assert.doesNotMatch(withoutVendored(code), MARKUP_SET, file);
		assert.doesNotMatch(withoutVendored(code), /\bon[a-z]+\s*=/, file);
	}
});

test('the vendored Tiptap sets markup in a document of its own alone, and in the style Tiptap writes, which the module turns off (#422)', () => {
	const code = build().get('rich-text-editor.js');
	const tiptap = vendoredTiptap(code);
	const set = Array.from(tiptap.matchAll(MARKUP_SET), (found) => tiptap.slice(found.index - 300, found.index + 20));
	assert.equal(set.length, 2, set.join('\n'));
	// ProseMirror's paste, read into the body of a document made apart, which runs nothing and loads nothing.
	const paste = /(\w+)=([\w$]+)\(\),(\w+)=\1\.body,.*\3\.innerHTML=/s.exec(set[0]);
	assert.ok(paste, set[0]);
	assert.ok(tiptap.includes(`function ${paste[2]}(){return document.implementation.createHTMLDocument("title")}`), paste[2]);
	// The style tag Tiptap writes with injectCSS, which the module passes false.
	assert.match(set[1], /setAttribute\(`data-tiptap-style/);
	assert.match(readFileSync(join(SOURCES, 'rich-text-editor.ts'), 'utf8'), /\binjectCSS: false\b/);
});

/** Modules of @antilia/rendered as a test gives them, over the vendored tarball's. */
function rendered(modules) {
	return () => ({ tarball: 'antilia-rendered-v0.0.0-RC1.tgz', modules: new Map([...packaged().modules, ...Object.entries(modules)]) });
}

/** Builds the sources with the clipboard importing `names` of the module `path` of @antilia/rendered. */
function buildImporting(names, path, modules) {
	const sources = mkdtempSync(join(tmpdir(), 'bails-widgets-src-'));
	try {
		cpSync(SOURCES, sources, { recursive: true });
		writeFileSync(join(sources, 'clipboard.ts'), `import { ${names} } from '@antilia/rendered/${path}';\nstart(1);\n`);
		return build(sources, rendered(modules)).get('clipboard.js');
	} finally {
		rmSync(sources, { recursive: true, force: true });
	}
}

for (const [name, start, adapter = 'bailsAdapter()'] of [
	['autocomplete', 'startAutocompletes'],
	['button', 'startButtons'],
	['clipboard', 'startClipboard'],
	['collapsible', 'startCollapsibles'],
	['data-table', 'startDataTable', 'rowsVeiled(bailsAdapter())'],
	['date-picker', 'startDatePickers'],
	['dialog', 'startDialogs'],
	['dropdown', 'startDropdowns'],
	['menu', 'startMenu'],
	['notifications', 'startNotifications'],
	['palette', 'startPalettes'],
	['popover', 'startPopovers'],
	['scrollbar', 'startScrollbars'],
	['tabs', 'startTabs'],
	['uploader', 'startUploader']
]) {
	test(`the ${name} module is the module of the vendored @antilia/rendered with Bails' adapter, standing alone`, () => {
		const built = build().get(`${name}.js`);
		assert.match(built, new RegExp(`^/\\* The browser side of the widgets of antilia-widgets, built from widgets/src/${name}\\.ts and the modules of @antilia/rendered in widgets/vendor/antilia-rendered-v[^ ]+\\.tgz by widgets/scripts/build\\.mjs\\. Apache-2\\.0\\. \\*/\n`));
		assert.match(built, /const\{bailsAdapter\}=\(\(\)=>\{/);
		assert.match(built, new RegExp(`const\\{(?:\\w+,)*${start}\\}=\\(\\(\\)=>\\{`));
		assert.match(built, new RegExp(`${start}\\(${adapter.replace(/[()]/g, '\\$&')}\\);\n$`));
		assert.doesNotMatch(built, /window\.Bails\?\./);
	});
}

test('a module of @antilia/rendered goes in a function that gives back the names imported, renamed as exported', () => {
	const built = buildImporting('start', 'sample', {
		sample: '/* banner */\nvar HIDDEN = 1;\nfunction inner(n) {\n  return n + HIDDEN;\n}\nexport {\n  inner as start\n};\n'
	});
	assert.match(built, /^\/\* The browser side of the widgets of antilia-widgets, built from widgets\/src\/clipboard\.ts and the modules of @antilia\/rendered in widgets\/vendor\/antilia-rendered-v0\.0\.0-RC1\.tgz/);
	assert.match(built, /const\{start\}=\(\(\)=>\{var HIDDEN=1;/);
	assert.match(built, /return\{start:inner\};?\}\)\(\);start\(1\);/);
	assert.doesNotMatch(built, /^\s*(?:import|export)\b/m);
});

test('the build fails on a module of @antilia/rendered that imports, that has not one export at its end, or that lacks the name', () => {
	const end = 'export {\n  start\n};\n';
	assert.throws(() => buildImporting('start', 'sample', { other: end }), /has no dist\/modules\/sample\.js/);
	assert.throws(
		() => buildImporting('start', 'sample', { sample: `import { x } from './x.js';\nvar start = x;\n${end}` }),
		/dist\/modules\/sample\.js imports, so it does not stand alone: import/
	);
	assert.throws(
		() => buildImporting('start', 'sample', { sample: `var start = () => import('./x.js');\n${end}` }),
		/imports, so it does not stand alone/
	);
	assert.throws(
		() => buildImporting('start', 'sample', { sample: 'var start = 1;\n' }),
		/has 0 exports, not one export \{ … \} at its end/
	);
	assert.throws(
		() => buildImporting('start', 'sample', { sample: `export var other = 1;\nvar start = 1;\n${end}` }),
		/has 2 exports, not one export \{ … \} at its end/
	);
	assert.throws(
		() => buildImporting('start', 'sample', { sample: `var start = 1;\n${end}console.log(start);\n` }),
		/has 1 exports, not one export \{ … \} at its end/
	);
	assert.throws(
		() => buildImporting('begin', 'sample', { sample: `var start = 1;\n${end}` }),
		/exports no `begin`; a module imports a name as it is exported/
	);
});
