import { describe, expect, it } from 'vitest';
import { fitted, looksLikePicture, photosOn, photoUrl } from './photo.ts';

describe('the photo of a vehicle', () => {
	it('is made small, and never larger or flat', () => {
		expect(fitted(4032, 3024)).toEqual([1600, 1200]);
		expect(fitted(3024, 4032)).toEqual([1200, 1600]);
		expect(fitted(800, 600)).toEqual([800, 600]);
		expect(fitted(20_000, 3)).toEqual([1600, 1]);
	});

	it('is told by its first bytes', () => {
		const bytes = (text: string) => Uint8Array.from(text, (char) => char.charCodeAt(0));
		for (const picture of [
			'\xff\xd8\xff\xe0\0\x10JFIF\0\x01',
			'\x89PNG\r\n\x1a\n\0\0\0\r',
			'RIFF\x24\0\0\0WEBPVP8 ',
			'\0\0\0\x18ftypheic\0\0'
		])
			expect(looksLikePicture(bytes(picture))).toBe(true);
		for (const other of ['', 'no picture', '<svg xmlns=', 'GIF89a\x01\0', 'RIFF\x24\0\0\0WAVEfmt '])
			expect(looksLikePicture(bytes(other))).toBe(false);
	});

	it('has another address with every new picture, and none without one', () => {
		expect(photoUrl({ id: 'a/b', photo_version: 'v1' })).toBe('/api/v1/vehicles/a%2Fb/photo?v=v1');
		expect(photoUrl({ id: 'a', photo_version: null })).toBeNull();
	});

	it('is off when an admin says so, and with an older server', () => {
		expect(photosOn({ photos_enabled: true })).toBe(true);
		expect(photosOn({ photos_enabled: false })).toBe(false);
		expect(photosOn({})).toBe(false);
		expect(photosOn(null)).toBe(false);
	});
});
