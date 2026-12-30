import { MediaQuery } from 'svelte/reactivity';
import type { Me } from '#lib/api/client.ts';
import { install } from '#lib/pwa/install.svelte.ts';
import type { Seen } from './entries.ts';
import { isApple, readKeysOn, writeKeysOn } from './keys.ts';

let on = $state(readKeysOn());

/** The search over the page, and the sheet that names the keys. */
export const search = $state({ open: false, keys: false });

export const shortcuts = {
	get on(): boolean {
		return on;
	},
	set on(next: boolean) {
		on = next;
		writeKeysOn(next);
	}
};

/** Where there is a mouse there is a keyboard. */
export const keyboard = new MediaQuery('(any-hover: hover) and (any-pointer: fine)');

export const apple = typeof navigator !== 'undefined' && isApple(navigator.userAgent);

export const seenBy = (me: Me, sso: boolean): Seen => ({
	me,
	sso,
	installed: install.installed,
	keyboard: keyboard.current
});
