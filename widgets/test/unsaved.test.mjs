/*
 * The contract of the states of `data-modified` (#685), in the format of @antilia/rendered's contracts, whose states
 * the browser test `the_states_of_the_unsaved_contract_ask_before_the_page_is_left` runs: each fixture is a state's, holds
 * only values the contract allows, and has the fields the state edits. With Node alone: node --test widgets/test/
 */

import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

const FOLDER = join(import.meta.dirname, 'contracts');
const contract = JSON.parse(readFileSync(join(FOLDER, 'unsaved.json'), 'utf8'));
const fixture = (name) => readFileSync(join(FOLDER, 'unsaved', name), 'utf8');

test('each fixture is a state’s, and each state’s fixture is there', () => {
	const named = new Set(Object.values(contract.states).flatMap((state) => state.fixtures));
	assert.deepEqual([...named].sort(), readdirSync(join(FOLDER, 'unsaved')).sort());
});

test('the fixtures hold only the values of data-modified the contract allows', () => {
	const allowed = contract.parts.find((part) => part.name === 'mark').attributes['data-modified'].values;
	for (const name of readdirSync(join(FOLDER, 'unsaved'))) {
		for (const [, value] of fixture(name).matchAll(/\sdata-modified="([^"]*)"/g)) {
			assert.ok(allowed.includes(value), `${name}: ${value}`);
		}
		assert.match(fixture(name), /^<div class="part"[ >]/, name);
	}
});

test('each state says whether its part has changes, and edits fields its fixture has', () => {
	for (const [name, state] of Object.entries(contract.states)) {
		assert.equal(typeof state.modified, 'boolean', name);
		for (const edit of state.edits ?? []) {
			const field = /^\[name=([a-z]+)\]$/.exec(edit.field)?.[1];
			assert.ok(field && fixture(state.fixtures[0]).includes(`name="${field}"`), `${name}: ${edit.field}`);
			assert.ok(typeof edit.value === 'string' || typeof edit.checked === 'boolean', `${name}: ${edit.field}`);
		}
	}
});
