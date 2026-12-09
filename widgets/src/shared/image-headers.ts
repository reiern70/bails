/*
 * The type and the size of a picture read from the first bytes of its file, without decoding it (#422): PNG, JPEG,
 * GIF, WebP and AVIF, as the server reads them again.
 */

/** The type a picture's first bytes show, its media type; null for none of those read. */
export function imageType(head: Uint8Array): string | null {
	const at = (from: number, text: string) =>
		Array.from(text).every((char, index) => head[from + index] === char.charCodeAt(0));
	if (head[0] === 0x89 && at(1, 'PNG\r\n\u001a\n')) {
		return 'image/png';
	}
	if (head[0] === 0xff && head[1] === 0xd8 && head[2] === 0xff) {
		return 'image/jpeg';
	}
	if (at(0, 'GIF87a') || at(0, 'GIF89a')) {
		return 'image/gif';
	}
	if (at(0, 'RIFF') && at(8, 'WEBP')) {
		return 'image/webp';
	}
	if (at(4, 'ftyp') && (at(8, 'avif') || at(8, 'avis'))) {
		return 'image/avif';
	}
	return null;
}

/** The width and the height of the picture of `type` whose first bytes are `head`; null when its header is not read. */
export function imageSize(head: Uint8Array, type: string): { width: number; height: number } | null {
	const view = new DataView(head.buffer, head.byteOffset, head.byteLength);
	const inside = (from: number, length: number) => from >= 0 && from + length <= head.length;
	const be16 = (from: number) => (inside(from, 2) ? view.getUint16(from) : -1);
	const le16 = (from: number) => (inside(from, 2) ? view.getUint16(from, true) : -1);
	const be32 = (from: number) => (inside(from, 4) ? view.getUint32(from) : -1);
	const le24 = (from: number) => (inside(from, 3) ? head[from] | (head[from + 1] << 8) | (head[from + 2] << 16) : -1);
	const text = (from: number, length: number) =>
		inside(from, length) ? String.fromCharCode(...head.subarray(from, from + length)) : '';
	let size: [number, number] | null = null;
	if (type === 'image/png') {
		size = text(12, 4) === 'IHDR' ? [be32(16), be32(20)] : null;
	} else if (type === 'image/gif') {
		size = [le16(6), le16(8)];
	} else if (type === 'image/jpeg') {
		size = jpegSize(head, be16);
	} else if (type === 'image/webp') {
		const chunk = text(12, 4);
		if (chunk === 'VP8 ' && head[23] === 0x9d && head[24] === 0x01 && head[25] === 0x2a) {
			size = [le16(26) & 0x3fff, le16(28) & 0x3fff];
		} else if (chunk === 'VP8L' && head[20] === 0x2f && inside(21, 4)) {
			const bits = view.getUint32(21, true);
			size = [(bits & 0x3fff) + 1, ((bits >>> 14) & 0x3fff) + 1];
		} else if (chunk === 'VP8X') {
			size = [le24(24) + 1, le24(27) + 1];
		}
	} else if (type === 'image/avif') {
		for (let from = 0; from + 16 <= head.length; from++) {
			if (text(from, 4) === 'ispe') {
				const found: [number, number] = [be32(from + 8), be32(from + 12)];
				if (!size || found[0] * found[1] > size[0] * size[1]) {
					size = found;
				}
			}
		}
	}
	return size && size[0] > 0 && size[1] > 0 ? { width: size[0], height: size[1] } : null;
}

/** The size of a JPEG, from its first frame's header. */
function jpegSize(head: Uint8Array, be16: (from: number) => number): [number, number] | null {
	let at = 2;
	while (at + 1 < head.length) {
		if (head[at] !== 0xff) {
			return null;
		}
		while (head[at + 1] === 0xff) {
			at++;
		}
		const marker = head[at + 1];
		at += 2;
		if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd8)) {
			continue;
		}
		if (marker === 0xd9 || marker === 0xda) {
			return null;
		}
		const length = be16(at);
		if (length < 2) {
			return null;
		}
		if (marker >= 0xc0 && marker <= 0xcf && marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc) {
			return [be16(at + 5), be16(at + 3)];
		}
		at += length;
	}
	return null;
}
