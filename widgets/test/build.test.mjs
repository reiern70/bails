/*
 * The build of the widgets' own modules (#229): the committed files are the build of the sources, and the check finds
 * a build that is not, as after a source changed without building it again. With Node alone: node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

import { MODULES, OUTPUT, SOURCES, build, differences, write } from '../scripts/build.mjs';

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
		writeFileSync(source, readFileSync(source, 'utf8').replace('const LEAVE = 200;', 'const LEAVE = 300;'));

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

test('a built module has no eval, no inline handler and no markup set from text', () => {
	for (const [file, code] of build()) {
		assert.doesNotMatch(code, /\beval\(|new Function\(|\.innerHTML\s*=|\.outerHTML\s*=|insertAdjacentHTML|\bon[a-z]+\s*=/, file);
	}
});
