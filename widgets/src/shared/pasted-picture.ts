/** Whether pasted HTML is one picture and no text, as a browser's "Copy image" writes beside the picture's file. */
export function onlyPicture(html: string): boolean {
	return html.match(/<img\b/gi)?.length === 1 && html.replace(/<[^<>]*>/g, '').trim() === '';
}
