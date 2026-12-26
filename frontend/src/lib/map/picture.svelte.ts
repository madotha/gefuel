import type { MapInfo } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import { agreeToLive, liveAgreed } from './asking.ts';

/** Why there is no map although there is a picture for it (MapView tells it). */
export type NoMap = 'unsupported' | 'lost' | 'blocked' | 'loading';

/** Whether there is a picture for the map, and whether this device can draw it and its user wants it. */
export class Picture {
	#info: () => MapInfo | null;
	#agreed = $state(liveAgreed());
	failed = $state<NoMap | null>(null);

	constructor(info: () => MapInfo | null) {
		this.#info = info;
	}

	/** It comes from OpenStreetMap's server, which the user is told before. */
	get live(): boolean {
		return this.#info()?.picture === 'osm';
	}
	/** There is something to choose between map and list. */
	get choice(): boolean {
		return (
			(this.#info()?.tiles ?? null) !== null &&
			this.failed !== 'unsupported' &&
			this.failed !== 'blocked'
		);
	}
	/** The map can be there now. */
	get ready(): boolean {
		return this.choice && this.failed === null && !this.asks;
	}
	/** The question about the live picture comes first. */
	get asks(): boolean {
		return this.choice && this.live && !this.#agreed;
	}

	agree(): void {
		agreeToLive();
		this.#agreed = true;
	}

	/** Taken away by the system, or not loaded: true when it is worth another try. */
	again(): boolean {
		if (this.failed !== 'lost' && this.failed !== 'loading') return false;
		this.failed = null;
		return true;
	}
}

export function noMapText(why: NoMap): string {
	if (why === 'unsupported') return m.map_unsupported();
	if (why === 'lost') return m.map_lost();
	return why === 'loading' ? m.map_not_loaded() : m.map_blocked();
}
