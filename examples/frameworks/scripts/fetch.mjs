/*
 * Fetches the style sheets of the frameworks of CSS whose looks the examples show (#223), Bootstrap's and daisyUI's,
 * out of their npm tarballs, at the versions Advanced Widgets' demo pins, into examples/frameworks/vendor/, with each
 * one's license. Each tarball's integrity, the registry's sha512, is pinned here and checked before anything is
 * copied; so is each file's sha256. The files are committed, so building the examples needs neither Node nor the
 * network, and the examples fetch nothing from a third party when they run. It needs nothing but Node 24 itself.
 *
 *     node examples/frameworks/scripts/fetch.mjs            fetches the tarballs and writes the files
 *     node examples/frameworks/scripts/fetch.mjs --check    fails unless the committed files are those pinned, offline
 */

import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { gunzipSync } from 'node:zlib';

/**
 * Reads the files of a gzipped tar archive, as npm pack writes it: ustar, with pax headers for long names.
 *
 * @param {Buffer} gzipped the archive
 * @returns {Map<string, Buffer>} its files, by their paths
 */
function untar(gzipped) {
	const tar = gunzipSync(gzipped);
	const files = new Map();
	const text = (start, length) => tar.toString('utf8', start, start + length).replace(/\0.*$/s, '');
	let pax = {};
	for (let offset = 0; offset + 512 <= tar.length; ) {
		if (tar[offset] === 0) {
			break;
		}
		const size = parseInt(text(offset + 124, 12).trim() || '0', 8);
		const type = String.fromCharCode(tar[offset + 156] || 48);
		const prefix = text(offset + 345, 155);
		const name = pax.path ?? (prefix ? `${prefix}/${text(offset, 100)}` : text(offset, 100));
		const body = tar.subarray(offset + 512, offset + 512 + size);
		if (type === 'x') {
			pax = Object.fromEntries(
				[...body.toString('utf8').matchAll(/^\d+ ([^=]+)=(.*)$/gm)].map(([, key, value]) => [key, value])
			);
		} else {
			if (type === '0' || type === '\0') {
				files.set(name, Buffer.from(body));
			}
			pax = {};
		}
		offset += 512 + Math.ceil(size / 512) * 512;
	}
	return files;
}

/** Where the files go. */
const VENDOR = join(import.meta.dirname, '../vendor');

/**
 * The frameworks: each tarball, its integrity, and the files taken out of it, each with its name in vendor/ and its
 * sha256.
 */
const FRAMEWORKS = [
	{
		tarball: 'https://registry.npmjs.org/bootstrap/-/bootstrap-5.3.9.tgz',
		integrity: 'sha512-20cU0rcfw8WdxtVbmfU+xT2EjvVTw9Ror/h1Qvd7DXCujRg8OO9mdBCsmTHdJFf3BuadmBNJtgIuUXsBqSkk/w==',
		files: [
			['package/dist/css/bootstrap.min.css', 'bootstrap.min.css', '9caac977a0af0c2229abd397eee3345899c4020da2a1a0b711c1cc543fe3719d'],
			['package/LICENSE', 'LICENSE-bootstrap', 'bc0cd18d94c028f1c0b62ec9fdaddcb9921c1e07c29cf52dc7df8cca9daf2488'],
		],
	},
	{
		tarball: 'https://registry.npmjs.org/daisyui/-/daisyui-5.7.50.tgz',
		integrity: 'sha512-+/LRqnTCoc7s/bJEKKwtJSwzeXCVdAmRdNmZeZzgHCaQ9PJyl7j+2V2U32GQDMyD+VDkP9e/+JGoC72Y1hLk7w==',
		files: [
			['package/daisyui.css', 'daisyui.css', '6a2cf91a0e9a7da09cf8109c45c3fae171e8967122576043f2b94da47fdf6b64'],
			['package/LICENSE', 'LICENSE-daisyui', '8709e3ac65c84637c422dc8082b893d9997fce093751c77b2f1983bf29dbf9ea'],
		],
	},
];

/**
 * @param {Buffer} content a file's content
 * @returns {string} its sha256, in hexadecimal
 */
function sha256(content) {
	return createHash('sha256').update(content).digest('hex');
}

/**
 * Fetches each tarball, checks its integrity and each file's hash, and writes the files.
 */
async function fetchAll() {
	mkdirSync(VENDOR, { recursive: true });
	for (const { tarball, integrity, files } of FRAMEWORKS) {
		const answer = await fetch(tarball);
		if (!answer.ok) {
			throw new Error(`${tarball} answered ${answer.status}`);
		}
		const gzipped = Buffer.from(await answer.arrayBuffer());
		const [algorithm, expected] = integrity.split('-');
		const found = createHash(algorithm).update(gzipped).digest('base64');
		if (found !== expected) {
			throw new Error(`${tarball} is not the pinned one: its ${algorithm} is ${found}`);
		}
		const content = untar(gzipped);
		for (const [path, name, hash] of files) {
			const file = content.get(path);
			if (!file) {
				throw new Error(`${tarball} has no ${path}`);
			}
			if (sha256(file) !== hash) {
				throw new Error(`${path} of ${tarball} is not the pinned one: its sha256 is ${sha256(file)}`);
			}
			writeFileSync(join(VENDOR, name), file);
			console.log(`Wrote vendor/${name}, ${file.length} bytes`);
		}
	}
}

/**
 * @returns {string[]} the committed files that are missing or not the pinned ones
 */
function differences() {
	const found = [];
	for (const { files } of FRAMEWORKS) {
		for (const [, name, hash] of files) {
			let committed;
			try {
				committed = readFileSync(join(VENDOR, name));
			} catch {
				found.push(`examples/frameworks/vendor/${name} is missing`);
				continue;
			}
			if (sha256(committed) !== hash) {
				found.push(`examples/frameworks/vendor/${name} is not the pinned one`);
			}
		}
	}
	return found;
}

if (process.argv.includes('--check')) {
	const found = differences();
	if (found.length > 0) {
		console.error(found.join('\n'));
		console.error('Run `node examples/frameworks/scripts/fetch.mjs` and commit what it writes.');
		process.exit(1);
	}
	console.log('The frameworks\' files are those pinned');
} else {
	await fetchAll();
}
