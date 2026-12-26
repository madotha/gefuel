import { expect, it } from 'vitest';
import { appsOf, osmNote, osmPage, routeTo, searchIn } from './routes.ts';

const AT = { lat: '47.1', lon: '8.05' };

it('hands the place of the station to the map app, and nothing else', () => {
	expect(routeTo('apple', AT)).toBe('https://maps.apple.com/?daddr=47.1%2C8.05&dirflg=d');
	expect(routeTo('google', AT)).toBe(
		'https://www.google.com/maps/dir/?api=1&destination=47.1%2C8.05&travelmode=driving'
	);
	expect(routeTo('other', AT)).toBe('geo:47.1,8.05?q=47.1,8.05');
});

it('offers a geo: link only where something opens it', () => {
	expect(appsOf('ios')).toEqual(['apple', 'google']);
	expect(appsOf('desktop')).toEqual(['apple', 'google']);
	expect(appsOf('android')).toContain('other');
});

it('searches in the map app by words', () => {
	expect(searchIn('google', 'Tankstelle Å')).toBe(
		'https://www.google.com/maps/search/?api=1&query=Tankstelle+%C3%85'
	);
	expect(searchIn('other', 'Tankstelle Å')).toBe('geo:0,0?q=Tankstelle%20%C3%85');
	expect(searchIn('apple', 'Tankstelle')).toBe('https://maps.apple.com/?q=Tankstelle');
});

it('opens the station and a note at OpenStreetMap', () => {
	expect(osmPage('way/3')).toBe('https://www.openstreetmap.org/way/3');
	expect(osmNote(AT)).toBe('https://www.openstreetmap.org/note/new#map=18/47.1/8.05');
});
