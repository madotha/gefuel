/** Line icons on a 24 x 24 grid, drawn with a round 2 px stroke by Icon.svelte. */
export const icons = {
	alert: 'M12 4 2.5 20h19zM12 10v4M12 17h.01',
	back: 'm15 6-6 6 6 6',
	calendar: 'M4 6h16v14H4zM4 10h16M8 3v4M16 3v4',
	car: 'M5 11l1.5-4.5A2 2 0 0 1 8.4 5h7.2a2 2 0 0 1 1.9 1.5L19 11M3 16v-3a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v3a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1zM6 17v2M18 17v2M7 14h.01M17 14h.01',
	chart: 'M5 20v-8M12 20V5M19 20v-5',
	check: 'M5 12.5l4.5 4.5L19 7.5',
	close: 'M6 6l12 12M18 6 6 18',
	'cloud-off':
		'M3 3l18 18M7.2 7.6A5 5 0 0 0 7 18h10.5M10.6 5.2A6 6 0 0 1 17.7 10a4 4 0 0 1 2.9 6.5',
	down: 'm6 9 6 6 6-6',
	drop: 'M12 3s6 6.2 6 10.5a6 6 0 0 1-12 0C6 9.2 12 3 12 3z',
	fuel: 'M4 21V5a2 2 0 0 1 2-2h7a2 2 0 0 1 2 2v16M3 21h13M7 7h5v4H7zM15 11h2a2 2 0 0 1 2 2v3a1.5 1.5 0 0 0 3 0V8l-3-3',
	home: 'M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z',
	list: 'M8 6h13M8 12h13M8 18h13M3.5 6h.01M3.5 12h.01M3.5 18h.01',
	more: 'M5 12h.01M12 12h.01M19 12h.01',
	plus: 'M12 5v14M5 12h14',
	right: 'm9 6 6 6-6 6',
	route:
		'M6 19a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM18 9a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM8 17h7a3 3 0 0 0 0-6H9a3 3 0 0 1 0-6h7',
	settings:
		'M4 7h9M19 7h1M4 17h1M11 17h9M16 9a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM8 19a2 2 0 1 0 0-4 2 2 0 0 0 0 4z',
	shield: 'M12 3l8 3v6c0 4.5-3.4 7.8-8 9-4.6-1.2-8-4.5-8-9V6z',
	'sign-out': 'M14 4H6a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h8M10 12h11M17 8l4 4-4 4',
	tag: 'M3 12V4h8l10 10-8 8zM7.5 8h.01',
	up: 'm6 15 6-6 6 6',
	users:
		'M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2.5 20a6.5 6.5 0 0 1 13 0M16 4.3a3.5 3.5 0 0 1 0 6.4M18 14.5a6.5 6.5 0 0 1 3.5 5.5'
} as const;

export type IconName = keyof typeof icons;
