import { locales } from '#lib/paraglide/runtime.js';

// Language names in their own language, so everyone finds theirs.
const names: Record<string, string> = { de: 'Deutsch', en: 'English' };

/** The languages of the app, as options of a segmented control. */
export const languages = locales.map((value) => ({
	value,
	label: names[value] ?? value,
	lang: value
}));
