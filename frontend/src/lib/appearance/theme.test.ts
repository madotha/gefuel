import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import {
	MODE_KEY,
	MODES,
	THEME_COLOR,
	UNSAVED_KEY,
	paint,
	parseMode,
	readDeviceMode,
	readUnsaved,
	resolveTheme,
	writeDeviceMode,
	writeUnsaved,
	type ThemeMode
} from './theme.ts';

function memory(initial: Record<string, string> = {}) {
	const data = new Map(Object.entries(initial));
	return {
		data,
		getItem: (key: string) => data.get(key) ?? null,
		setItem: (key: string, value: string) => void data.set(key, value),
		removeItem: (key: string) => void data.delete(key)
	};
}

/** Just enough of a document for paint() and the script in app.html. */
function page() {
	const attributes = new Map<string, string>();
	const metas: Record<string, Map<string, string>> = {
		'theme-color': new Map(),
		'color-scheme': new Map()
	};
	const document = {
		documentElement: { dataset: {} as Record<string, string> },
		querySelector: (selector: string) => {
			const name = /meta\[name="([^"]+)"\]/.exec(selector)?.[1] ?? '';
			return name in metas
				? { setAttribute: (key: string, value: string) => metas[name].set(key, value) }
				: null;
		}
	};
	return {
		document: document as unknown as Document,
		attributes,
		state: () => ({
			theme: document.documentElement.dataset.theme,
			bars: metas['theme-color'].get('content'),
			scheme: metas['color-scheme'].get('content')
		})
	};
}

describe('the mode', () => {
	it('knows three values; anything else is the system', () => {
		expect(MODES).toEqual(['system', 'light', 'dark']);
		expect(parseMode('light')).toBe('light');
		expect(parseMode('dark')).toBe('dark');
		for (const other of ['system', 'auto', 'Dark', '', null, undefined, 3])
			expect(parseMode(other)).toBe('system');
	});

	it('resolves against the system only for "system"', () => {
		expect(resolveTheme('system', false)).toBe('light');
		expect(resolveTheme('system', true)).toBe('dark');
		expect(resolveTheme('light', true)).toBe('light');
		expect(resolveTheme('dark', false)).toBe('dark');
	});
});

describe('the device', () => {
	it('keeps the mode, and the account whose choice is not saved yet', () => {
		const storage = memory();
		expect(readDeviceMode(storage)).toBe('system');
		writeDeviceMode('dark', storage);
		expect(storage.data.get(MODE_KEY)).toBe('dark');
		expect(readDeviceMode(storage)).toBe('dark');
		storage.data.set(MODE_KEY, 'nonsense');
		expect(readDeviceMode(storage)).toBe('system');

		expect(readUnsaved(storage)).toBeNull();
		writeUnsaved('user-1', storage);
		expect(storage.data.get(UNSAVED_KEY)).toBe('user-1');
		expect(readUnsaved(storage)).toBe('user-1');
		writeUnsaved(null, storage);
		expect(readUnsaved(storage)).toBeNull();
	});

	it('survives storage that is not there or refuses', () => {
		const refusing = {
			getItem: () => {
				throw new Error('denied');
			},
			setItem: () => {
				throw new Error('denied');
			},
			removeItem: () => {
				throw new Error('denied');
			}
		};
		expect(readDeviceMode(null)).toBe('system');
		expect(readDeviceMode(refusing)).toBe('system');
		expect(readUnsaved(refusing)).toBeNull();
		expect(() => writeDeviceMode('dark', refusing)).not.toThrow();
		expect(() => writeUnsaved('x', refusing)).not.toThrow();
		expect(() => writeDeviceMode('dark', null)).not.toThrow();
	});
});

describe('the page', () => {
	it('gets the attribute, the colour of the bars and the colour scheme', () => {
		for (const theme of ['light', 'dark'] as const) {
			const doc = page();
			paint(theme, doc.document);
			expect(doc.state()).toEqual({ theme, bars: THEME_COLOR[theme], scheme: theme });
		}
	});

	it('uses the colours app.html starts with for the light theme', () => {
		const html = readFileSync(new URL('../../app.html', import.meta.url), 'utf8');
		expect(html).toContain(`<meta name="theme-color" content="${THEME_COLOR.light}" />`);
		expect(html).not.toContain('prefers-color-scheme: light');
	});
});

describe('the top edge of the page', () => {
	it('has the colour of the status bar in both themes, and so has the page behind everything', () => {
		const css = readFileSync(new URL('../../app.css', import.meta.url), 'utf8');
		const tops = [...css.matchAll(/--page-top: (#[0-9a-f]{6});/g)].map((match) => match[1]);
		expect(tops).toEqual([THEME_COLOR.light, THEME_COLOR.dark]);
		expect(css).toMatch(/\nhtml \{[^}]*background: var\(--page-top\);/);
	});
});

describe('the script at the top of app.html', () => {
	const html = readFileSync(new URL('../../app.html', import.meta.url), 'utf8');
	const scripts = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((match) => match[1]);

	it('is the only inline script, and comes before everything SvelteKit adds', () => {
		expect(scripts).toHaveLength(1);
		expect(html.indexOf('<script>')).toBeLessThan(html.indexOf('%sveltekit.head%'));
		expect(html.indexOf('<script>')).toBeGreaterThan(html.indexOf('name="theme-color"'));
		expect(html.indexOf('<script>')).toBeGreaterThan(html.indexOf('name="color-scheme"'));
	});

	function run(stored: string | null, systemDark: boolean, broken = false) {
		const doc = page();
		const storage = {
			getItem: (): string | null => {
				if (broken) throw new Error('denied');
				return stored;
			}
		};
		const matchMedia = (query: string) => ({
			matches: query === '(prefers-color-scheme: dark)' && systemDark
		});
		new Function('document', 'localStorage', 'matchMedia', scripts[0])(
			doc.document,
			storage,
			matchMedia
		);
		return doc.state();
	}

	const cases: [string | null, boolean][] = [
		[null, false],
		[null, true],
		['system', false],
		['system', true],
		['light', false],
		['light', true],
		['dark', false],
		['dark', true],
		['nonsense', true]
	];

	it.each(cases)(
		'paints what paint() paints (stored %s, system dark: %s)',
		(stored, systemDark) => {
			const expected = page();
			paint(resolveTheme(parseMode(stored) as ThemeMode, systemDark), expected.document);
			expect(run(stored, systemDark)).toEqual(expected.state());
		}
	);

	it('still paints when the storage refuses', () => {
		expect(run(null, true, true).theme).toBe('dark');
		expect(run(null, false, true).theme).toBe('light');
	});
});
