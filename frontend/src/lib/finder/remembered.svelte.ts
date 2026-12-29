import { isMotorwayChoice, type MotorwayChoice } from './motorway.ts';
import type { MapApp } from './routes.ts';

/** What the page remembers, on this device only: the last view, the map app, and on or off the motorway. Never where somebody was or what was looked for. */

const VIEW = 'gefuel.finder-view';
const APP = 'gefuel.finder-app';
const MOTORWAY = 'gefuel.finder-motorway';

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
const storedMotorway = read(MOTORWAY);
let view = $state<View>(read(VIEW) === 'map' ? 'map' : 'list');
let app = $state<MapApp | null>(isApp(storedApp) ? storedApp : null);
let motorway = $state<MotorwayChoice>(isMotorwayChoice(storedMotorway) ? storedMotorway : 'all');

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
	},
	get motorway(): MotorwayChoice {
		return motorway;
	},
	set motorway(next: MotorwayChoice) {
		motorway = next;
		write(MOTORWAY, next);
	}
};
