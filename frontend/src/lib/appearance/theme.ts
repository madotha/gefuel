/**
 * The theme (light, dark, or the system's), on the device. The theme itself is the attribute
 * `data-theme` on <html> ("light" or "dark", never "system": that is resolved first), which
 * src/app.css reads. The same few lines run in the script at the top of src/app.html, so the
 * first paint is right; keep both in step (src/lib/appearance/theme.test.ts runs them side by side).
 */
export type ThemeMode = 'system' | 'light' | 'dark';
export type Theme = 'light' | 'dark';

export const MODES: readonly ThemeMode[] = ['system', 'light', 'dark'];

/** On the device: the chosen mode. Not secret, so it also serves the login page and the next account. */
export const MODE_KEY = 'gefuel-theme';
/** On the device: the id of the account whose last choice could not be saved yet. */
export const UNSAVED_KEY = 'gefuel-theme-unsaved';

/** The status bar and the browser's bars: the page background at the top (bar glass over the wash). */
export const THEME_COLOR: Record<Theme, string> = { light: '#dce8eb', dark: '#09201f' };

export const SYSTEM_DARK = '(prefers-color-scheme: dark)';

/** Anything that is not a known mode is "system". */
export function parseMode(value: unknown): ThemeMode {
	return value === 'light' || value === 'dark' ? value : 'system';
}

export function resolveTheme(mode: ThemeMode, systemDark: boolean): Theme {
	return mode === 'dark' || (mode === 'system' && systemDark) ? 'dark' : 'light';
}

type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

/** Storage can be refused (private mode, policy): the theme then lasts until the page closes. */
function store(): Store | null {
	try {
		return globalThis.localStorage ?? null;
	} catch {
		return null;
	}
}

export function readDeviceMode(storage: Store | null = store()): ThemeMode {
	try {
		return parseMode(storage?.getItem(MODE_KEY));
	} catch {
		return 'system';
	}
}

export function writeDeviceMode(mode: ThemeMode, storage: Store | null = store()): void {
	try {
		storage?.setItem(MODE_KEY, mode);
	} catch {
		/* kept in memory only */
	}
}

/** The account whose choice is not saved yet, if any. */
export function readUnsaved(storage: Store | null = store()): string | null {
	try {
		return storage?.getItem(UNSAVED_KEY) ?? null;
	} catch {
		return null;
	}
}

export function writeUnsaved(userId: string | null, storage: Store | null = store()): void {
	try {
		if (userId === null) storage?.removeItem(UNSAVED_KEY);
		else storage?.setItem(UNSAVED_KEY, userId);
	} catch {
		/* nothing to remember */
	}
}

/** Puts the theme on the page: the attribute, the colour of the browser's bars. */
export function paint(theme: Theme, doc: Document = document): void {
	doc.documentElement.dataset.theme = theme;
	doc.querySelector('meta[name="theme-color"]')?.setAttribute('content', THEME_COLOR[theme]);
	doc.querySelector('meta[name="color-scheme"]')?.setAttribute('content', theme);
}
