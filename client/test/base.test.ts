import { afterEach, describe, expect, test, vi } from 'vitest';

import { Client } from '../src/client.ts';
import { MAX_BASE_LENGTH, basePath, basePathOf } from '../src/protocol.ts';

afterEach(() => {
	vi.restoreAllMocks();
	document.head.innerHTML = '';
});

describe('the base path (#199)', () => {
	test('is empty without one, and is the meta\'s when the server would write it so', () => {
		expect(basePath('')).toBe('');
		for (const base of ['/shop', '/shop/admin', '/a-b_C9', '/x', `/${'a'.repeat(MAX_BASE_LENGTH - 1)}`]) {
			expect(basePath(base)).toBe(base);
		}
	});

	test('is none when the meta holds what the server never writes', () => {
		const wrong = [
			'/',
			'shop',
			'/shop/',
			'//shop',
			'/shop//admin',
			'/./shop',
			'/shop/..',
			'/shop.admin',
			'/shop~',
			'/sh%6Fp',
			'/shop%2Fx',
			'/shop\\x',
			'/shop x',
			'/shop?x',
			'/shop#x',
			'/shop;x',
			'/café',
			'/shop\n',
			'/_bails',
			'/_bails/x',
			'https://evil.test',
			`/${'a'.repeat(MAX_BASE_LENGTH)}`
		];
		for (const base of wrong) {
			expect(basePath(base), base).toBeNull();
		}
		// Only Bails' own segment is refused, not a name that starts as it does.
		expect(basePath('/_bailsx')).toBe('/_bailsx');
	});

	test('is read from the page\'s meta element', () => {
		expect(basePathOf(document)).toBe('');
		document.head.innerHTML = '<meta name="bails-base" content="/shop">';
		expect(basePathOf(document)).toBe('/shop');
		document.head.innerHTML = '<meta name="bails-base" content="/shop/">';
		expect(basePathOf(document)).toBeNull();
	});

	test('is the page scripts\' as Bails.base, empty when the meta holds none that is right', () => {
		const api = new Client({ window, fetch: vi.fn(), assign: vi.fn(), reload: vi.fn() }).api();
		expect(api.base).toBe('');
		document.head.innerHTML = '<meta name="bails-base" content="/shop">';
		expect(api.base).toBe('/shop');
		expect(Object.isFrozen(api)).toBe(true);
		expect(() => {
			(api as { base: string }).base = '/other';
		}).toThrow(TypeError);

		const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
		document.head.innerHTML = '<meta name="bails-base" content="//evil.test">';
		expect(api.base).toBe('');
		expect(api.base).toBe('');
		expect(error).toHaveBeenCalledTimes(1);
	});
});
