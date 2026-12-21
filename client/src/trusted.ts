/*
 * Trusted Types (#984): on a page whose policy requires them, the HTML of the server's answers and the URLs of the
 * scripts it names reach the DOM through the client's own policy, `bails`, which nothing outside the client holds.
 */

/** The client's policy, as `Csp::trusted_types` names it. */
const POLICY = 'bails';

interface TrustedPolicy {
	createHTML(text: string): unknown;
	createScript(text: string): unknown;
	createScriptURL(url: string): unknown;
}

interface TrustedFactory {
	createPolicy(name: string, rules: { [Rule in keyof TrustedPolicy]: (text: string) => string }): TrustedPolicy;
	getAttributeType(tag: string, attribute: string, elementNs: string | null, attributeNs: string | null): string | null;
}

/** The policy of each page, `null` where the page's Content Security Policy does not let the client make it. */
const policies = new WeakMap<TrustedFactory, TrustedPolicy | null>();

function factoryOf(document: Document): TrustedFactory | undefined {
	return (document.defaultView as (Window & { trustedTypes?: TrustedFactory }) | null)?.trustedTypes;
}

function policyOf(document: Document): TrustedPolicy | null {
	const factory = factoryOf(document);
	if (!factory) {
		return null;
	}
	let policy = policies.get(factory);
	if (policy === undefined) {
		try {
			policy = factory.createPolicy(POLICY, {
				createHTML: (html) => html,
				createScript: (script) => script,
				createScriptURL: (url) => {
					if (!isWebUrl(document, url)) {
						throw new TypeError(`Bails: the script ${url} is not of the web`);
					}
					return url;
				}
			});
		} catch {
			policy = null;
		}
		policies.set(factory, policy);
	}
	return policy;
}

/**
 * Whether `url` is of the web, `http:` or `https:`, as the page's base resolves it: the server sends no other, and the
 * client does not add one, so no item is ever inline code, as a `data:` or `javascript:` URL is (#182).
 */
export function isWebUrl(document: Document, url: string): boolean {
	try {
		const protocol = new URL(url, document.baseURI).protocol;
		return protocol === 'https:' || protocol === 'http:';
	} catch {
		return false;
	}
}

/** The HTML of a server's answer, for `innerHTML`: typed as the string the DOM's types ask for. */
export function trustedHtml(document: Document, html: string): string {
	return (policyOf(document)?.createHTML(html) ?? html) as string;
}

/** The URL of a script the server named, for `src`; throws for one not of the web where the page has the policy. */
export function trustedScriptUrl(document: Document, url: string): string {
	return (policyOf(document)?.createScriptURL(url) ?? url) as string;
}

/** The text of a `<script>` that holds data, not code (#1386), for `text`. */
export function trustedData(document: Document, data: string): string {
	return (policyOf(document)?.createScript(data) ?? data) as string;
}

/**
 * The value of an attribute of a server's answer, for `setAttribute` on `element`: an event handler, a frame's
 * `srcdoc` and a script's URL need a type of their own. `null` for a script's URL the policy refuses.
 */
export function trustedAttribute(element: Element, attribute: Attr): string | null {
	const { value } = attribute;
	const document = element.ownerDocument;
	const type = factoryOf(document)?.getAttributeType(element.localName, attribute.localName, element.namespaceURI, attribute.namespaceURI);
	switch (type) {
		case 'TrustedHTML':
			return trustedHtml(document, value);
		case 'TrustedScript':
			return (policyOf(document)?.createScript(value) ?? value) as string;
		case 'TrustedScriptURL':
			try {
				return trustedScriptUrl(document, value);
			} catch (error) {
				console.error(error);
				return null;
			}
		default:
			return value;
	}
}
