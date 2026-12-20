import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, test, vi } from 'vitest';

import { build, DEBUG_MODULES, MODULES, OUTPUT } from '../scripts/build.mjs';
import { minify } from '../scripts/minify.mjs';

/** Runs a script and gives back what it returns, as a function body. */
function run(code: string): unknown {
	return new Function(code)();
}

describe('minify', () => {
	test('takes out comments and white space', () => {
		expect(minify('// a comment\nconst  a = 1 ; /* another */ let b = a  +  2;')).toBe('const a=1;let b=a+2;');
	});

	test('leaves strings, template literals and regular expressions as they are', () => {
		const code = "const s = 'a  // b' + \"c /* d */\" + `e  ${ 'f  g' }  h` + /x  y\\/[/]z/g.source;\nreturn s;";
		expect(run(minify(code))).toBe(run(code));
		expect(minify(code)).toContain('`e  ${ \'f  g\' }  h`');
	});

	test('keeps a line break where taking it out would change the program', () => {
		expect(minify('function f() {\n  return\n  1;\n}')).toBe('function f(){return\n1;}');
		expect(minify('let a = 1\nlet b = a\n++b\nreturn [a, b]')).toBe('let a=1\nlet b=a\n++b\nreturn[a,b]');
		expect(run(minify('let a = 1\nlet b = a\n++b\nreturn [a, b]'))).toEqual([1, 2]);
	});

	test('takes out a line break after an operator or before a closing bracket', () => {
		expect(minify('const a = [\n  1,\n  2\n];')).toBe('const a=[1,2];');
		expect(minify('const b = 1 +\n  2;')).toBe('const b=1+2;');
	});

	test('keeps the space that separates two tokens', () => {
		expect(minify('return a - -b;')).toBe('return a- -b;');
		expect(minify('return a + ++b;')).toBe('return a+ ++b;');
		expect(minify('return 1 .toString();')).toBe('return 1 .toString();');
		expect(minify('const x = typeof y;')).toBe('const x=typeof y;');
	});
});

describe('the built client', () => {
	test('holds every module of the sources', () => {
		const sources = readdirSync(join(import.meta.dirname, '../src'))
			.filter((name) => name.endsWith('.ts'))
			.map((name) => name.slice(0, -'.ts'.length));

		expect([...MODULES, ...DEBUG_MODULES].sort()).toEqual(sources.sort());
	});

	test('is the build of the sources', async () => {
		const built = await build();

		expect(readFileSync(OUTPUT, 'utf8'), 'run `npm run build` in client/ and commit crates/bails/assets/client.js').toBe(built);
	});

	test('becomes window.Bails and applies an answer', async () => {
		document.head.innerHTML = '<meta name="bails-state" content="1"><meta name="bails-token" content="t">';
		document.body.innerHTML =
			'<span id="bails-count">4</span><a id="go" href="/c?e=go.click" data-bails-on-click="/c?e=go.click">+1</a>';
		const fetch = vi.fn(async () =>
			new Response(JSON.stringify({ v: 1, state: '2', updates: [{ id: 'bails-count', html: '<span id="bails-count">5</span>' }], append: [{ name: 'done', args: ['ok'] }] }), {
				headers: { 'Content-Type': 'application/json' }
			})
		);
		vi.stubGlobal('fetch', fetch);
		const done = vi.fn();

		run(readFileSync(OUTPUT, 'utf8'));
		const bails = window.Bails!;
		expect(Object.keys(bails).sort()).toEqual([
			'Event',
			'ajaxCallListener',
			'base',
			'configure',
			'fire',
			'holdSession',
			'leave',
			'nonce',
			'onMessage',
			'onNodeAdded',
			'onNodeRemoving',
			'parameters',
			'register'
		]);
		expect(Object.keys(bails.Event).sort()).toEqual(['Topic', 'publish', 'subscribe', 'unsubscribe']);
		expect(bails.nonce, 'a page without a policy, whose script carries no nonce').toBe('');
		bails.register('done', done);
		run(readFileSync(OUTPUT, 'utf8'));
		expect(window.Bails).toBe(bails);

		document.getElementById('go')!.click();
		await vi.waitFor(() => expect(done).toHaveBeenCalledWith('ok'));

		expect(fetch).toHaveBeenCalledOnce();
		expect(document.getElementById('bails-count')!.textContent).toBe('5');
		expect(document.querySelector('meta[name="bails-state"]')!.getAttribute('content')).toBe('2');
	});
});
