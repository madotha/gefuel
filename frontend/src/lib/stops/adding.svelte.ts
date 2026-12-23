import { goto } from '$app/navigation';
import { page } from '$app/state';

/**
 * The form for a new stop on the desktop: a sheet over whatever page is shown (AddSheet in the root layout). It is a step
 * of its own in the browser's history, on top of what is open on the page, and it is still there after a reload.
 */

let opener: HTMLElement | null = null;

export const isAdding = (): boolean => page.state.addStop === true;

let onItsWay = $state(false);

/** The form is open or about to be: nothing else may open on the page below it. */
export const addComesFirst = (): boolean => onItsWay || isAdding();

/** Opens the form over a page that is only loaded for it (`/add` opened by its address). */
export async function openAddOver(load: () => Promise<void>): Promise<void> {
	onItsWay = true;
	try {
		await load();
		await openAdd(null);
	} finally {
		onItsWay = false;
	}
}

/** What opened it gets the focus back. */
export const addOpener = (): HTMLElement | null =>
	opener?.isConnected ? opener : document.querySelector<HTMLElement>('nav a.add');

export async function openAdd(from: HTMLElement | null): Promise<void> {
	if (isAdding()) return;
	opener = from;
	// eslint-disable-next-line svelte/no-navigation-without-resolve -- the page's own address
	await goto('', {
		shallow: true,
		persistState: true,
		state: { ...page.state, addStop: true }
	});
}

let closing: Promise<void> | null = null;

/** Resolves when the page alone is there again. */
export function closeAdd(): Promise<void> {
	if (closing) return closing;
	if (!isAdding()) return Promise.resolve();
	closing = new Promise<void>((done) => {
		addEventListener('popstate', () => setTimeout(done), { once: true });
		history.back();
	}).finally(() => (closing = null));
	return closing;
}
