import { onDestroy } from 'svelte';

/**
 * Pulling down loads the open page again. Most pages follow the app's own data (their vehicle is a new object after every refresh) and need
 * nothing here. A page or part with data besides that names how it loads it.
 */
const loaders = new Set<() => unknown>();

/** Call it while the component is made; it ends with it. */
export function onPullRefresh(load: () => unknown): void {
	loaders.add(load);
	onDestroy(() => loaders.delete(load));
}

/** Loads what the open parts have named. A part that fails says so itself. */
export async function reloadParts(): Promise<void> {
	await Promise.allSettled([...loaders].map(async (load) => load()));
}
