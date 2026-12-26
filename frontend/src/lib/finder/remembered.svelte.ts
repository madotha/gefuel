import type { MapApp } from './routes.ts';

/** What the page remembers, on this device only: the last view and the map app. Never where somebody was or what was looked for. */

const VIEW = 'gefuel.finder-view';
const APP = 'gefuel.finder-app';

function read(key: string): string | null {
	try {
		return localStorage.getItem(key);
	} catch {
		return null;
	}
}

function write(key: string, value: string): void {
	try {
		localStorage.setItem(key, value);
	} catch {
		// It holds until the app is closed.
	}
}

export type View = 'list' | 'map';

const isApp = (value: string | null): value is MapApp =>
	value === 'apple' || value === 'google' || value === 'other';

const storedApp = read(APP);
let view = $state<View>(read(VIEW) === 'map' ? 'map' : 'list');
let app = $state<MapApp | null>(isApp(storedApp) ? storedApp : null);

export const remembered = {
	get view(): View {
		return view;
	},
	set view(next: View) {
		view = next;
		write(VIEW, next);
	},
	/** Null: it has not been chosen yet. */
	get app(): MapApp | null {
		return app;
	},
	set app(next: MapApp) {
		app = next;
		write(APP, next);
	}
};
