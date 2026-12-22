import { beforeEach, describe, expect, it, vi } from 'vitest';

const setColorMode = vi.fn<(mode: string) => Promise<unknown>>();
const toastShow = vi.fn();
vi.mock('#lib/api/client.ts', () => ({
	api: { setColorMode: (mode: string) => setColorMode(mode) }
}));
vi.mock('#lib/toast.svelte.ts', () => ({
	toast: { show: (message: unknown) => toastShow(message) }
}));
vi.mock('#lib/paraglide/messages.js', () => ({ m: { appearance_save_failed: () => 'failed' } }));

const data = new Map<string, string>();
const dataset: Record<string, string> = {};
const listeners = new Set<() => void>();
const system = { dark: false };

vi.stubGlobal('localStorage', {
	getItem: (key: string) => data.get(key) ?? null,
	setItem: (key: string, value: string) => void data.set(key, value),
	removeItem: (key: string) => void data.delete(key)
});
vi.stubGlobal('document', {
	documentElement: { dataset },
	querySelector: () => ({ setAttribute: () => undefined })
});
vi.stubGlobal('matchMedia', () => ({
	get matches() {
		return system.dark;
	},
	addEventListener: (_: string, listener: () => void) => listeners.add(listener),
	removeEventListener: (_: string, listener: () => void) => listeners.delete(listener)
}));

const { adoptAccount, appearance, choose, followSystem } = await import('./appearance.svelte.ts');

beforeEach(() => {
	data.clear();
	delete dataset.theme;
	system.dark = false;
	setColorMode.mockReset();
	setColorMode.mockResolvedValue({});
	toastShow.mockReset();
	adoptAccount('nobody', 'system');
	data.clear();
});

describe('choosing', () => {
	it('shows and keeps the mode at once, and saves it in the account', async () => {
		let release!: () => void;
		setColorMode.mockReturnValue(new Promise((resolve) => (release = () => resolve({}))));
		const done = choose('dark', 'u1');
		expect(dataset.theme).toBe('dark');
		expect(appearance.mode).toBe('dark');
		expect(data.get('gefuel-theme')).toBe('dark');
		expect(data.get('gefuel-theme-unsaved')).toBe('u1');
		release();
		await done;
		expect(setColorMode).toHaveBeenCalledWith('dark');
		expect(data.has('gefuel-theme-unsaved')).toBe(false);
		expect(toastShow).not.toHaveBeenCalled();
	});

	it('stays on the device and says so when the account cannot be reached', async () => {
		setColorMode.mockRejectedValue(new Error('offline'));
		await choose('light', 'u1');
		expect(dataset.theme).toBe('light');
		expect(data.get('gefuel-theme')).toBe('light');
		expect(data.get('gefuel-theme-unsaved')).toBe('u1');
		expect(toastShow).toHaveBeenCalledWith({ text: 'failed', ms: 10_000 });
	});

	it('saves quick choices in order, the last one last', async () => {
		const sent: string[] = [];
		setColorMode.mockImplementation(async (mode) => {
			sent.push(mode);
			return {};
		});
		await Promise.all([choose('light', 'u1'), choose('dark', 'u1'), choose('system', 'u1')]);
		expect(sent.at(-1)).toBe('system');
		expect(appearance.mode).toBe('system');
		expect(data.has('gefuel-theme-unsaved')).toBe(false);
	});

	it('follows the system only while "system" is chosen', async () => {
		const stop = followSystem();
		await choose('system', 'u1');
		system.dark = true;
		for (const listener of listeners) listener();
		expect(dataset.theme).toBe('dark');
		await choose('light', 'u1');
		for (const listener of listeners) listener();
		expect(dataset.theme).toBe('light');
		stop();
		expect(listeners.size).toBe(0);
	});
});

describe('the account is loaded', () => {
	it('its mode wins over the device, and the device takes it over', () => {
		data.set('gefuel-theme', 'light');
		adoptAccount('u1', 'dark');
		expect(appearance.mode).toBe('dark');
		expect(dataset.theme).toBe('dark');
		expect(data.get('gefuel-theme')).toBe('dark');
	});

	it('another account on the same device brings its own mode', () => {
		adoptAccount('u1', 'dark');
		adoptAccount('u2', 'light');
		expect(dataset.theme).toBe('light');
	});

	it('an unknown value is the system', () => {
		adoptAccount('u1', 'light');
		system.dark = true;
		adoptAccount('u1', 'whatever');
		expect(appearance.mode).toBe('system');
		expect(dataset.theme).toBe('dark');
	});

	it('a choice that could not be saved wins, and is saved again', async () => {
		setColorMode.mockRejectedValueOnce(new Error('offline'));
		await choose('dark', 'u1');
		adoptAccount('u1', 'system');
		expect(appearance.mode).toBe('dark');
		await vi.waitFor(() => expect(data.has('gefuel-theme-unsaved')).toBe(false));
		expect(setColorMode).toHaveBeenLastCalledWith('dark');
	});

	it('but not for another account: that one has its own mode', async () => {
		setColorMode.mockRejectedValueOnce(new Error('offline'));
		await choose('dark', 'u1');
		setColorMode.mockClear();
		adoptAccount('u2', 'light');
		expect(appearance.mode).toBe('light');
		expect(setColorMode).not.toHaveBeenCalled();
	});
});
