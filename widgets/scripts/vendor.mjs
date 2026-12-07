/*
 * Packs @antilia/core and @antilia/rendered from a checkout of Advanced Widgets into vendor/, in place of the tarballs
 * there, installs the rendered one into the widgets' package.json and its lock, and copies their builds of the widgets
 * into the crate (scripts/assets.mjs): to try a change of the widgets' browser side, made in Advanced Widgets, in
 * Bails' examples and browser tests before it is released. Its frontend is installed and built with the Node on the
 * PATH (24). Then `node scripts/build.mjs` builds the modules made from @antilia/rendered's.
 *
 *     node scripts/vendor.mjs <advanced-widgets checkout>
 *
 * The tarballs are named by the tag the checkout is at, antilia-core-v11.0.0-RC13.tgz, which a pull request of Bails
 * can merge with; else by its commit, antilia-core-local-<commit>.tgz, with -dirty for changes not committed, which
 * `scripts/assets.mjs --check`, and so CI, refuses.
 */

import { execFileSync } from 'node:child_process';
import { mkdtempSync, readdirSync, renameSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

import { files, tarball, VENDOR, write } from './assets.mjs';

const checkout = process.argv[2] && resolve(process.argv[2]);
if (!checkout) {
	console.error('Usage: node scripts/vendor.mjs <advanced-widgets checkout>');
	process.exit(2);
}

/** Runs a command in a folder, its output on the console; gives what it printed when quiet. */
function run(folder, command, args, quiet = false) {
	return execFileSync(command, args, { cwd: folder, stdio: quiet ? ['ignore', 'pipe', 'inherit'] : 'inherit' })
		?.toString()
		.trim();
}

/** The version the tarball is named by: the checkout's tag, or its commit. */
function version() {
	try {
		return run(checkout, 'git', ['describe', '--tags', '--exact-match', 'HEAD'], true);
	} catch {
		const commit = run(checkout, 'git', ['rev-parse', '--short=10', 'HEAD'], true);
		const dirty = run(checkout, 'git', ['status', '--porcelain'], true) !== '';
		return `local-${commit}${dirty ? '-dirty' : ''}`;
	}
}

const frontend = join(checkout, 'frontend');
const tag = version();
run(frontend, 'npm', ['ci', '--no-audit', '--no-fund']);
for (const name of ['rendered', 'core']) {
	run(join(frontend, name), 'npm', ['run', 'build']);
	const packed = mkdtempSync(join(tmpdir(), `antilia-${name}-`));
	try {
		run(join(frontend, name), 'npm', ['pack', '--pack-destination', packed]);
		const [file] = readdirSync(packed);
		for (const old of readdirSync(VENDOR).filter((each) => each.startsWith(`antilia-${name}-`) && each.endsWith('.tgz'))) {
			rmSync(join(VENDOR, old));
		}
		renameSync(join(packed, file), join(VENDOR, `antilia-${name}-${tag}.tgz`));
	} finally {
		rmSync(packed, { recursive: true, force: true });
	}
}
run(join(VENDOR, '..'), 'npm', ['install', '--save-dev', '--no-audit', '--no-fund', `file:vendor/${tarball('rendered')}`]);
const out = files(tarball(), tarball('rendered'));
write(out);
console.log(`Packed widgets/vendor/antilia-core-${tag}.tgz and antilia-rendered-${tag}.tgz and copied ${out.size} files of them`);
