import { api } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import { toast } from '#lib/toast.svelte.ts';
import {
	SYSTEM_DARK,
	paint,
	parseMode,
	readDeviceMode,
	readUnsaved,
	resolveTheme,
	writeDeviceMode,
	writeUnsaved,
	type ThemeMode
} from './theme.ts';

/**
 * The chosen mode, in the page. Which value counts (see concept/ux.md, "Theme"):
 * - Until the account is loaded, and on the pages without an account: the device's (`gefuel-theme`).
 * - Once the account is loaded: the account's `color_mode`, and the device takes it over, so a
 *   choice made on another device arrives here and the next start is right at once.
 * - Except for a choice that could not be saved yet (no connection): it is the newest and is saved
 *   again at the next load, as long as the same account is signed in.
 */
export const appearance = $state<{ mode: ThemeMode }>({ mode: readDeviceMode() });

function show(mode: ThemeMode): void {
	appearance.mode = mode;
	writeDeviceMode(mode);
	paint(resolveTheme(mode, matchMedia(SYSTEM_DARK).matches));
}

/** Keeps the page in step with the system while the mode is "system". Returns the way to stop. */
export function followSystem(): () => void {
	const query = matchMedia(SYSTEM_DARK);
	const change = () => {
		if (appearance.mode === 'system') paint(resolveTheme('system', query.matches));
	};
	query.addEventListener('change', change);
	return () => query.removeEventListener('change', change);
}

// One save at a time, in order: quick taps must not arrive out of order. Each sends the mode that is
// shown when its turn comes.
let queue: Promise<unknown> = Promise.resolve();

function save(userId: string): Promise<boolean> {
	const run = async (): Promise<boolean> => {
		const sent = appearance.mode;
		try {
			await api.setColorMode(sent);
		} catch {
			return false;
		}
		// Chosen again meanwhile: the saves behind this one are still to come.
		if (appearance.mode === sent && readUnsaved() === userId) writeUnsaved(null);
		return true;
	};
	const result = queue.then(run);
	queue = result;
	return result;
}

/** The person chose a mode: shown at once, kept on the device, saved in the account. */
export async function choose(mode: ThemeMode, userId: string): Promise<void> {
	show(mode);
	writeUnsaved(userId);
	if (!(await save(userId))) toast.show({ text: m.appearance_save_failed(), ms: 10_000 });
}

/** The account was loaded (or loaded again): its mode counts, unless a newer choice is still unsaved. */
export function adoptAccount(userId: string, colorMode: string): void {
	if (readUnsaved() === userId) {
		void save(userId);
		return;
	}
	const mode = parseMode(colorMode);
	if (mode !== appearance.mode || readDeviceMode() !== mode) show(mode);
}
