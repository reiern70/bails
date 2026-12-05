// @vitest-environment node

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, test } from 'vitest';

import { ASSETS, build, TABLE, WIDGETS } from '../scripts/build.mjs';

describe('the build', () => {
	test('is the one committed', async () => {
		const files = await build();
		const fix = 'run `npm run build` in widgets/ and commit crates/bails-widgets/assets/ and src/assets.rs';

		expect(readFileSync(TABLE, 'utf8'), fix).toBe(files.get('assets.rs'));
		expect(readdirSync(ASSETS).sort(), fix).toEqual([...files.keys()].filter((file) => file !== 'assets.rs').sort());
		for (const file of readdirSync(ASSETS)) {
			expect(readFileSync(join(ASSETS, file), 'utf8'), `${file}: ${fix}`).toBe(files.get(file));
		}
	}, 30_000);

	test('makes a module and a style sheet of each widget, and the looks', async () => {
		const files = await build();

		for (const { name } of WIDGETS) {
			expect(files.get(`${name}.js`)).toMatch(/^\/\* bails-widgets, built from widgets\//);
			expect(files.get(`${name}.css`)).toBeDefined();
		}
		expect(files.get('look.css')).toContain('.antilia-theme-browser');
		expect(files.get('assets.rs')).toContain('script CLIPBOARD_JS "clipboard.js";');
	}, 30_000);

	test('takes of @antilia/core only what the widgets import', async () => {
		const files = await build();

		const scripts = [...files.keys()].filter((file) => file.endsWith('.js'));
		expect(scripts.filter((file) => file.startsWith('chunk-'))).toEqual([]);
		expect(files.get('clipboard.js')).not.toContain('codemirror');
	}, 30_000);
});
