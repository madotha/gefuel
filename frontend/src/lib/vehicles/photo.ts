import type { Me, Vehicle } from '#lib/api/client.ts';

/**
 * The photo of a vehicle: whether there is one to show or to add, and how a chosen picture gets small before it is sent. The server
 * trusts none of it: it checks and writes the picture anew.
 */

/** An admin can switch photos off for the instance; a server up to 0.22.0 has none. */
export const photosOn = (me: Pick<Partial<Me>, 'photos_enabled'> | null | undefined): boolean =>
	me?.photos_enabled === true;

/** With the version in the address another photo is another picture for the browser. */
export const photoPath = ({ id }: Pick<Vehicle, 'id'>) =>
	`/api/v1/vehicles/${encodeURIComponent(id)}/photo` as const;
export const photoUrl = (vehicle: Pick<Vehicle, 'id' | 'photo_version'>): string | null =>
	vehicle.photo_version ? `${photoPath(vehicle)}?v=${vehicle.photo_version}` : null;

/** The longest side of what is sent, as the server stores it. */
export const SIDE = 1600;
/** The server takes 2 MiB. */
const MOST_BYTES = 2 * 1024 * 1024;

/** What the file field offers. An iPhone hands over a JPEG then, whatever format the photo has. */
export const PICTURES = 'image/jpeg,image/png,image/webp';

export function fitted(width: number, height: number, side = SIDE): [number, number] {
	const scale = Math.min(1, side / Math.max(width, height));
	return [Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale))];
}

/**
 * Whether the first bytes are those of a picture; the name and the type of a file say nothing. HEIC passes as well: the server would refuse it,
 * but a browser that can read it (Safari) makes a JPEG of it here. So it is with WebP in every browser.
 */
export function looksLikePicture(start: Uint8Array): boolean {
	const text = String.fromCharCode(...start.slice(0, 12));
	return (
		text.startsWith('\xff\xd8\xff') ||
		text.startsWith('\x89PNG') ||
		(text.startsWith('RIFF') && text.endsWith('WEBP')) ||
		text.slice(4, 8) === 'ftyp'
	);
}

/** The browser cannot read it: no picture, a broken one, or a format it does not know. */
export class UnreadablePicture extends Error {}

/** A small JPEG of the picture, turned as the camera was held. A phone on the road sends a tenth of the photo. */
export async function shrink(file: Blob): Promise<Blob> {
	const start = new Uint8Array(await file.slice(0, 12).arrayBuffer());
	if (!looksLikePicture(start)) throw new UnreadablePicture();
	const url = URL.createObjectURL(file);
	try {
		const picture = new Image();
		picture.src = url;
		await picture.decode();
		const [width, height] = fitted(picture.naturalWidth, picture.naturalHeight);
		const canvas = document.createElement('canvas');
		canvas.width = width;
		canvas.height = height;
		const context = canvas.getContext('2d');
		if (!context || !picture.naturalWidth) throw new UnreadablePicture();
		// JPEG knows no transparency.
		context.fillStyle = '#ffffff';
		context.fillRect(0, 0, width, height);
		context.drawImage(picture, 0, 0, width, height);
		for (const quality of [0.86, 0.6]) {
			const small = await new Promise<Blob | null>((done) =>
				canvas.toBlob(done, 'image/jpeg', quality)
			);
			if (small && small.size > 0 && small.size <= MOST_BYTES) return small;
		}
		throw new UnreadablePicture();
	} catch (caught) {
		throw caught instanceof UnreadablePicture ? caught : new UnreadablePicture();
	} finally {
		URL.revokeObjectURL(url);
	}
}
