import { join } from 'node:path';

import { defineConfig } from 'vitest/config';

import { CORE_MODULES } from './scripts/build.mjs';

export default defineConfig({
	resolve: {
		// `@antilia/core/<module>` is that module of @antilia/core, as in the build.
		alias: [{ find: /^@antilia\/core\/([\w-]+)$/, replacement: join(CORE_MODULES, '$1.js') }]
	},
	test: {
		environment: 'jsdom',
		include: ['test/**/*.test.ts']
	}
});
