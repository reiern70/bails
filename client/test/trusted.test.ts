import { afterEach, describe, expect, test, vi } from 'vitest';

import { trustedAttribute, trustedHtml, trustedScriptUrl } from '../src/trusted.ts';

type Rules = Record<'createHTML' | 'createScript' | 'createScriptURL', (text: string) => string>;

/** Gives the page a Trusted Types factory whose values say which rule made them. */
function factory(refuses = false) {
	const createPolicy = vi.fn((name: string, rules: Rules) => {
		if (refuses) {
			throw new TypeError(`no policy ${name}`);
		}
		return {
			createHTML: (text: string) => `html:${rules.createHTML(text)}`,
			createScript: (text: string) => `script:${rules.createScript(text)}`,
			createScriptURL: (text: string) => `url:${rules.createScriptURL(text)}`
		};
	});
	const types: Record<string, string> = { 'script src': 'TrustedScriptURL', 'iframe srcdoc': 'TrustedHTML', 'p onclick': 'TrustedScript' };
	const getAttributeType = (tag: string, attribute: string) => types[`${tag} ${attribute}`] ?? null;
	Object.assign(window, { trustedTypes: { createPolicy, getAttributeType } });
	return createPolicy;
}

function attribute(tag: string, name: string, value: string): string | null {
	const element = document.createElement(tag);
	element.setAttribute(name, value);
	return trustedAttribute(element, element.getAttributeNode(name)!);
}

afterEach(() => {
	Reflect.deleteProperty(window, 'trustedTypes');
	vi.restoreAllMocks();
});

describe('trusted types', () => {
	test('go through one policy of the client', () => {
		const createPolicy = factory();

		expect(trustedHtml(document, '<p>')).toBe('html:<p>');
		expect(trustedScriptUrl(document, '/a.js')).toBe('url:/a.js');
		expect(attribute('p', 'onclick', 'go()')).toBe('script:go()');
		expect(attribute('iframe', 'srcdoc', '<b>')).toBe('html:<b>');
		expect(attribute('p', 'title', 'a')).toBe('a');
		expect(createPolicy.mock.calls.map(([name]) => name)).toEqual(['bails']);
	});

	test('refuse a script that is not of the web', () => {
		const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
		factory();

		expect(() => trustedScriptUrl(document, 'data:text/javascript,1')).toThrow(TypeError);
		expect(attribute('script', 'src', 'data:text/javascript,1')).toBeNull();
		expect(logged).toHaveBeenCalledOnce();
	});

	test('are plain strings without the browser\'s support or where the page refuses the policy', () => {
		expect(trustedHtml(document, '<p>')).toBe('<p>');
		expect(attribute('p', 'onclick', 'go()')).toBe('go()');

		const createPolicy = factory(true);
		expect(trustedHtml(document, '<p>')).toBe('<p>');
		expect(trustedScriptUrl(document, '/a.js')).toBe('/a.js');
		expect(createPolicy).toHaveBeenCalledOnce();
	});
});
