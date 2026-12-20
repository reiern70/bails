import { test } from 'node:test';
import assert from 'node:assert/strict';

import { onlyPicture } from '../src/shared/pasted-picture.ts';

test('the HTML of an image copied in a browser is only a picture', () => {
	assert.equal(onlyPicture('<meta charset=\'utf-8\'><img src="https://example.com/a.png" alt="A"/>'), true);
	assert.equal(onlyPicture('<html><body>\n<!--StartFragment--><img src="a.png"><!--EndFragment-->\n</body></html>'), true);
});

test('HTML with text, a table or several pictures is not', () => {
	assert.equal(onlyPicture('<table><tr><td>Cell</td></tr></table>'), false);
	assert.equal(onlyPicture('<p>Text <img src="a.png"></p>'), false);
	assert.equal(onlyPicture('<img src="a.png"><img src="b.png">'), false);
	assert.equal(onlyPicture('<table><tr><td></td></tr></table>'), false);
	assert.equal(onlyPicture(''), false);
});
