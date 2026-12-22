import { encode } from 'uqr';

/** The QR code of a link as rows of `0` and `1`, for QrCode.svelte. Made here: the link goes to nobody. */
export function linkRows(link: string): string[] {
	const { data } = encode(link, { ecc: 'M', border: 0 });
	return data.map((row) => row.map((dark) => (dark ? '1' : '0')).join(''));
}
