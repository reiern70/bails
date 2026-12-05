/*
 * The auto-complete: @antilia/core's Autocomplete drawn next to the <input> the server writes inside its wrapper,
 * <div class="antilia-autocomplete">, which is the widget's element. It asks the component's resource for the choices
 * of what is typed, with the token of the page's state; the input stays in the form, hidden, and holds the keys
 * chosen as a JSON array, which the form sends with their labels, so a page that refuses it shows them again.
 */

import { Autocomplete, type AutocompleteSuggestion, type AutocompleteValue } from '@antilia/core/autocomplete';

import { define, type Started } from '../mount.ts';

/** The options of an auto-complete, as bails_widgets::AutocompleteOptions writes them. */
export interface AutocompleteOptions {
	/** The URL of the component's resource that answers ?term= with the choices, without the state's token. */
	url: string;
	/** Whether it chooses several. */
	multiple?: boolean;
	/** The choices chosen. */
	chosen?: AutocompleteValue[];
	/** The number of characters typed from which on the choices are asked for; 1 when left out. */
	minLength?: number;
	/** Whether the parts of the labels that match what was typed are marked. */
	highlightMatch?: boolean;
	placeholder?: string;
	noMatch?: string;
	searching?: string;
	remove?: string;
}

/**
 * @param document the page
 * @returns the token of the page's state, as its last answer left it
 */
function stateToken(document: Document): string {
	return document.querySelector<HTMLMetaElement>('meta[name="bails-state"]')?.content ?? '';
}

/**
 * The URL of the choices of a text typed: the resource's, with the token of the page's state and the text.
 *
 * @param url the URL of the resource
 * @param term the text typed
 * @param document the page
 * @returns the URL
 */
export function choicesUrl(url: string, term: string, document: Document): string {
	const choices = new URL(url, document.baseURI);
	choices.searchParams.set('s', stateToken(document));
	choices.searchParams.set('term', term);
	return choices.href;
}

/**
 * The value the form sends of the choices chosen: their keys and labels, as JSON; empty for none, so the server tells
 * a required one is missing.
 *
 * @param chosen the choices chosen
 * @returns the value
 */
export function sentValue(chosen: AutocompleteValue[]): string {
	return chosen.length ? JSON.stringify(chosen.map((value) => ({ id: String(value.id), label: value.label }))) : '';
}

/**
 * Draws the auto-complete of the input inside a wrapper.
 *
 * @param wrapper the wrapper, the widget's element
 * @param options where the choices come from, those chosen and the texts
 * @returns what takes the auto-complete away again, or nothing when the wrapper holds no input
 */
export function startAutocomplete(wrapper: HTMLElement, options: AutocompleteOptions): Started | undefined {
	const input = wrapper.querySelector<HTMLInputElement>(':scope > input');
	if (!input) {
		return undefined;
	}
	const document = wrapper.ownerDocument;
	const view = document.defaultView ?? window;
	input.hidden = true;
	const autocomplete = new Autocomplete(input, {
		multiple: options.multiple ?? false,
		chosen: options.chosen ?? [],
		search: async (term): Promise<AutocompleteSuggestion[]> => {
			const response = await view.fetch(choicesUrl(options.url, term, document), {
				credentials: 'same-origin',
				headers: { Accept: 'application/json' }
			});
			if (!response.ok) {
				throw new Error(`HTTP ${response.status}`);
			}
			return (await response.json()) as AutocompleteSuggestion[];
		},
		minLength: options.minLength ?? 1,
		highlightMatch: options.highlightMatch ?? false,
		template: options.highlightMatch ? '{{@labelMatch}}' : undefined,
		placeholder: options.placeholder,
		noMatch: options.noMatch,
		searching: options.searching,
		remove: options.remove,
		disabled: input.disabled
	});
	// the form sends the labels with the keys, for the page that refuses it
	const form = input.form;
	const withLabels = (event: FormDataEvent): void => {
		if (input.name && !input.disabled) {
			event.formData.set(input.name, sentValue(autocomplete.chosen));
		}
	};
	form?.addEventListener('formdata', withLabels);
	return {
		destroy: () => {
			form?.removeEventListener('formdata', withLabels);
			autocomplete.destroy();
			input.hidden = false;
		}
	};
}

define('autocomplete', startAutocomplete);
