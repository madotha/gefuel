import { goto } from '$app/navigation';
import { page } from '$app/state';
import type { Plan } from '#lib/api/client.ts';
import type { StationValues } from './stations.ts';

/**
 * The form for a new stop or cost: a sheet over whatever page is shown (AddSheet in the root layout). It is a step of its own in
 * the browser's history, on top of what is open on the page, and it is still there after a reload.
 */

let opener: HTMLElement | null = null;

/** What the sheet asks for: a fuel stop, as always, or another cost. */
export type AddKind = 'fuel' | 'cost';

/** The plan that a new cost completes, opened from it: the form is filled in, and the vehicle is the plan's. */
export interface Completing {
	vehicle: string;
	plan: Plan;
}

let kind = $state<AddKind>('fuel');
let station = $state.raw<StationValues | null>(null);
let completing = $state.raw<Completing | null>(null);
/** The sheet that opens now was asked for, and not brought back with "forward". */
let asked = false;
export const adding = {
	get kind(): AddKind {
		return kind;
	},
	set kind(next: AddKind) {
		kind = next;
	},
	/** Where the stop is, when the form was opened from a station. */
	get station(): StationValues | null {
		return station;
	},
	get completing(): Completing | null {
		return completing;
	},
	/** The open sheet changes to the other form, as with the switch above it. It sets this. */
	choose: null as ((next: AddKind) => void) | null
};

/** The address of the form for a cost, with `/add`. */
const QUERY = 'kind';
export const COST_QUERY = `?${QUERY}=cost`;
export const addKindOf = ({
	searchParams
}: {
	searchParams: Pick<URLSearchParams, 'get'>;
}): AddKind => (searchParams.get(QUERY) === 'cost' ? 'cost' : 'fuel');

/** The sheet has opened. Brought back it completes nothing: that plan is done, or was left. */
export function addOpened(): void {
	if (!asked) completing = null;
	asked = false;
}

export const isAdding = (): boolean => page.state.addStop === true;

let onItsWay = $state(false);

/** The form is open or about to be: nothing else may open on the page below it. */
export const addComesFirst = (): boolean => onItsWay || isAdding();

/** Opens the form over a page that is only loaded for it (`/add` opened by its address). */
export async function openAddOver(load: () => Promise<void>, wanted: AddKind): Promise<void> {
	onItsWay = true;
	try {
		await load();
		await openAdd(null, wanted);
	} finally {
		onItsWay = false;
	}
}

/** What opened it gets the focus back. */
export const addOpener = (): HTMLElement | null =>
	opener?.isConnected ? opener : document.querySelector<HTMLElement>('nav a.add');

export async function openAdd(
	from: HTMLElement | null,
	wanted: AddKind,
	at: StationValues | null = null,
	done: Completing | null = null
): Promise<void> {
	// Opened once more by something that knows no station: the form keeps the one it has.
	if (at || !isAdding()) station = at;
	if (isAdding()) {
		adding.choose?.(wanted);
		return;
	}
	kind = wanted;
	completing = done;
	asked = true;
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
