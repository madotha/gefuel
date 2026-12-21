/**
 * Drawing the QR code the server sends as rows of `0` and `1`: one SVG path, so the page needs
 * no image service, no data: URL and no inline markup.
 */

/** Light modules around the code, as the QR standard asks for. */
export const QUIET_ZONE = 4;

/** An SVG path with one rectangle per horizontal run of dark modules, offset by the quiet zone. */
export function qrPath(rows: readonly string[]): string {
	const parts: string[] = [];
	rows.forEach((row, y) => {
		let x = 0;
		while (x < row.length) {
			if (row[x] !== '1') {
				x += 1;
				continue;
			}
			const start = x;
			while (x < row.length && row[x] === '1') x += 1;
			const width = x - start;
			parts.push(`M${start + QUIET_ZONE} ${y + QUIET_ZONE}h${width}v1h-${width}z`);
		}
	});
	return parts.join('');
}

/** Width and height of the drawing, quiet zone included. */
export function qrSize(rows: readonly string[]): number {
	return rows.length + 2 * QUIET_ZONE;
}

/** The key in groups of four, easier to type into an app. */
export function groupKey(secret: string): string {
	return (secret.match(/.{1,4}/g) ?? []).join(' ');
}
