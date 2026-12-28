import { refreshAll } from '$app/navigation';
import {
	api,
	failureOf,
	refusals,
	writes,
	type InstanceInfo,
	type Me,
	type Vehicle
} from '#lib/api/client.ts';
import { savedAccount, unreachable } from '#lib/offline/cache.ts';

/**
 * Who is signed in, and what every page needs. With weak reception a page must not wait for this: a change of the page goes on with
 * what the app has, and the server is asked again behind it (`lookAgain`). Only if it says something else is the page drawn anew.
 */

/** Signed in and through with the first steps: only then are there vehicles to ask for. */
export const isReady = (me: Me | null): me is Me =>
	me !== null && !me.must_change_password && !me.setup_pending;

export interface Answers {
	instance: PromiseSettledResult<InstanceInfo>;
	me: PromiseSettledResult<Me>;
	/** Only asked for when somebody is ready. */
	vehicles: PromiseSettledResult<Vehicle[]> | null;
}

const settled = async <T>(asked: Promise<T>): Promise<PromiseSettledResult<T>> =>
	(await Promise.allSettled([asked]))[0];

/** Counts the times the server was asked: whoever changes the page sees whether a load has just done it. */
let asked = 0;
export const timesAsked = (): number => asked;

async function ask(fetchFn: typeof fetch): Promise<Answers> {
	asked += 1;
	const [instance, me] = await Promise.all([
		settled(api.instance(fetchFn)),
		settled(api.me(fetchFn))
	]);
	const ready = me.status === 'fulfilled' && isReady(me.value);
	const vehicles = ready ? await settled(api.vehicles(fetchFn)) : null;
	// The session ended between the two: nobody is signed in, whatever the first one said.
	if (vehicles?.status === 'rejected' && failureOf(vehicles.reason).kind === 'unauthorized')
		return { instance, me: vehicles, vehicles: null };
	return { instance, me, vehicles };
}

const lost = (answer: PromiseSettledResult<unknown> | null): boolean =>
	answer?.status === 'rejected' && unreachable(failureOf(answer.reason));

/** The wording without an answer: what is on the device stands in. */
export const UNREACHABLE = 'unreachable';
/** The wording while a vehicle chosen without a connection has not reached the server: the next page tries again. */
export const CHOICE = 'choice';

/** What the answers say, as one text to compare. */
export function wording({ instance, me, vehicles }: Answers): string {
	if (lost(me) || lost(vehicles)) return UNREACHABLE;
	const of = (answer: PromiseSettledResult<unknown> | null) =>
		answer === null
			? null
			: answer.status === 'fulfilled'
				? answer.value
				: failureOf(answer.reason);
	return JSON.stringify([
		instance.status === 'fulfilled' ? instance.value : null,
		of(me),
		of(vehicles)
	]);
}

/** Found by `lookAgain`, for the load that it starts: not asked a second time. */
let found: { answers: Answers; at: number; writes: number; refusals: number } | null = null;
/** Long enough for a load that begins at once, short enough for "Try again" to mean it. */
const FOUND_MS = 2_000;

/**
 * The answers for a load: those just found, or the server's. Nothing found is used after a change was
 * sent, or after the server has turned somebody away: a page on its way to the login must not come back.
 */
export async function answers(fetchFn: typeof fetch): Promise<Answers> {
	const last = found;
	if (
		last &&
		last.writes === writes() &&
		last.refusals === refusals() &&
		Math.abs(Date.now() - last.at) < FOUND_MS
	)
		return last.answers;
	found = null;
	return ask(fetchFn);
}

let looking: Promise<void> | null = null;
/** An answer can be overtaken by a change or by another page. After so many in a row the next page asks again. */
const MOST = 3;

/**
 * Asks behind the page whether anything has changed. `shown`: the wording of the answers behind the page as it is then. One question
 * at a time: whoever comes while one is on its way waits for that one, which goes on until its answer counts.
 */
export function lookAgain(shown: () => string | null): Promise<void> {
	looking ??= (async () => {
		for (let round = 0; round < MOST; round += 1) if (await look(shown)) return;
	})().finally(() => (looking = null));
	return looking;
}

/** False: the answer did not reach the page, and has to be asked for again. */
async function look(shown: () => string | null): Promise<boolean> {
	const before = writes();
	const answers = await ask(fetch);
	const said = wording(answers);
	const was = shown();
	// Signed out meanwhile.
	if (was === null) return true;
	// Something was changed meanwhile: this answer may be older than that.
	if (before !== writes()) return false;
	if (said === was) return true;
	// Nothing on this device could stand in: the page would only lose what it shows, and what is typed there.
	if (said === UNREACHABLE && (await savedAccount()) === null) return true;
	found = { answers, at: Date.now(), writes: before, refusals: refusals() };
	await refreshAll();
	// The same page as before: another page came first, and the refresh was dropped.
	return shown() !== was || was === CHOICE;
}
