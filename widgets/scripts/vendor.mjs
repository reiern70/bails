/*
 * Packs @antilia/core from a checkout of Advanced Widgets into vendor/, in place of the tarball there, and copies its
 * build of the widgets into the crate (scripts/assets.mjs): to try a change of the widgets' browser side, made in
 * Advanced Widgets, in Bails' examples and browser tests before it is released. Its frontend is installed and built
 * with the Node on the PATH (24).
 *
 *     node scripts/vendor.mjs <advanced-widgets checkout>
 *
 * The tarball is named by the tag the checkout is at, antilia-core-v11.0.0-RC13.tgz, which a pull request of Bails can
 * merge with; else by its commit, antilia-core-local-<commit>.tgz, with -dirty for changes not committed, which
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
const named = `antilia-core-${version()}.tgz`;
run(frontend, 'npm', ['ci', '--no-audit', '--no-fund']);
run(join(frontend, 'core'), 'npm', ['run', 'build']);
const packed = mkdtempSync(join(tmpdir(), 'antilia-core-'));
try {
	run(join(frontend, 'core'), 'npm', ['pack', '--pack-destination', packed]);
	const [file] = readdirSync(packed);
	for (const old of readdirSync(VENDOR).filter((each) => each.endsWith('.tgz'))) {
		rmSync(join(VENDOR, old));
	}
	renameSync(join(packed, file), join(VENDOR, named));
} finally {
	rmSync(packed, { recursive: true, force: true });
}
const out = files(tarball());
write(out);
console.log(`Packed widgets/vendor/${named} and copied ${out.size} files of it`);
