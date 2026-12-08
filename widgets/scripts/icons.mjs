/*
 * Writes crates/antilia-widgets/src/font_awesome.rs, Font Awesome Free's solid icons as Advanced Widgets' SvgIcon draws
 * them, and copies Font Awesome's license next to it.
 *
 *     node scripts/icons.mjs            writes the files
 *     node scripts/icons.mjs --check    fails unless they are those of the installed package
 */

import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

/** The package's folder. */
const PACKAGE = join(import.meta.dirname, '../node_modules/@fortawesome/fontawesome-free');

/** The crate's sources. */
const SOURCES = join(import.meta.dirname, '../../crates/antilia-widgets/src');

/** The generated module. */
export const MODULE = join(SOURCES, 'font_awesome.rs');

/** Font Awesome's license, as the package has it. */
export const LICENSE = join(SOURCES, 'font_awesome', 'LICENSE.txt');

/** A solid icon: its view box, its comment and its paths. */
const SVG = /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 (\d+) (\d+)">(<!--![^>]*-->)(.*)<\/svg>\s*$/s;

/** @returns {string} the width of an icon of the view box, in em, as Java's Double.toString writes it */
function em(width, height) {
	const ratio = width / height;
	return Number.isInteger(ratio) ? ratio.toFixed(1) : String(ratio);
}

/** @returns {string} the constant's name of a file's name: floppy-disk is FLOPPY_DISK, 0 is DIGIT_0 */
function constant(name) {
	const upper = name.replaceAll('-', '_').toUpperCase();
	return /^[0-9]/.test(upper) ? `DIGIT_${upper}` : upper;
}

/** @returns {Map<string, string>} the files, by their paths */
export function files() {
	const { version } = JSON.parse(readFileSync(join(PACKAGE, 'package.json'), 'utf8'));
	const folder = join(PACKAGE, 'svgs', 'solid');
	let comment;
	const icons = [];
	for (const file of readdirSync(folder).filter((each) => each.endsWith('.svg')).sort()) {
		const match = SVG.exec(readFileSync(join(folder, file), 'utf8'));
		if (!match || match[4].includes('"#')) {
			throw new Error(`${file} is not a solid icon of Font Awesome as this script reads them`);
		}
		comment ??= match[3];
		if (match[3] !== comment) {
			throw new Error(`${file} has another comment: ${match[3]}`);
		}
		icons.push(`/// \`${file.slice(0, -4)}\`.\npub const ${constant(file.slice(0, -4))}: Icon = solid!(${match[1]}, ${match[2]}, "${em(match[1], match[2])}", r#"${match[4]}"#);\n`);
	}
	const module = `//! Font Awesome Free ${version}'s solid icons, as \`widgets/scripts/icons.mjs\` writes them; their license is
//! \`font_awesome/LICENSE.txt\`.

use crate::Icon;

macro_rules! solid {
    ($width:literal, $height:literal, $em:literal, $paths:literal) => {
        Icon::svg(concat!(
            r#"<svg class="antilia-svg-icon" aria-hidden="true" focusable="false" viewBox="0 0 "#,
            $width,
            " ",
            $height,
            r#"" width=""#,
            $em,
            r#"em" height="1em" fill="currentColor">"#,
            r#"${comment}"#,
            $paths,
            "</svg>"
        ))
    };
}

${icons.join('\n')}`;
	return new Map([
		[MODULE, module],
		[LICENSE, readFileSync(join(PACKAGE, 'LICENSE.txt'), 'utf8')]
	]);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
	const written = files();
	if (process.argv.includes('--check')) {
		const stale = [...written].filter(([path, content]) => {
			try {
				return readFileSync(path, 'utf8') !== content;
			} catch {
				return true;
			}
		});
		if (stale.length > 0) {
			console.error(`Not those of @fortawesome/fontawesome-free: ${stale.map(([path]) => path).join(', ')}; run node widgets/scripts/icons.mjs`);
			process.exit(1);
		}
		console.log('The icons are those of @fortawesome/fontawesome-free');
	} else {
		for (const [path, content] of written) {
			writeFileSync(path, content);
		}
		console.log(`Wrote ${written.size} files`);
	}
}
