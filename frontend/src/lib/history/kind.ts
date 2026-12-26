import type { HistoryKind } from '#lib/api/client.ts';

/** Fuel stops, costs or both: the choice above the history, remembered on this device for all vehicles. */
export const historyKinds: readonly HistoryKind[] = ['all', 'fuel', 'costs'];

const KEY = 'gefuel.history-kind';

export function savedKind(): HistoryKind {
	try {
		const saved = localStorage.getItem(KEY);
		return historyKinds.find((kind) => kind === saved) ?? 'all';
	} catch {
		return 'all';
	}
}

export function saveKind(kind: HistoryKind): void {
	try {
		localStorage.setItem(KEY, kind);
	} catch {
		// Then it counts until the app is closed.
	}
}
