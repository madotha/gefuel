// Single-page app: no server rendering, no prerendering; adapter-static writes the index.html fallback.
import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import {
	api,
	failureOf,
	type Vehicle,
	type Failure,
	type InstanceInfo,
	type Me
} from '#lib/api/client.ts';
import { adminPlace, adminTarget } from '#lib/admin/sections.ts';
import { gate } from '#lib/gate.ts';
import {
	cacheTicket,
	clearCache,
	dropVehicleChoice,
	saveAccount,
	savedAccount,
	unreachable,
	vehicleChosenHere
} from '#lib/offline/cache.ts';
import { settleSignOut, signOutOwed } from '#lib/offline/owed.ts';
import { pendingInvitation } from '#lib/invitations/pending.ts';
import { resume, resumeTarget } from '#lib/sso/resume.ts';
import { lookedAt, stopLooking } from '#lib/vehicles/looking.ts';
import { activeVehicle, isArchived } from '#lib/vehicles/vehicles.ts';

export const ssr = false;
export const prerender = false;

export interface LayoutData {
	instance: InstanceInfo | null;
	/** Its `default_vehicle_id` is the vehicle the app shows: also an archived one that somebody looks at. */
	me: Me | null;
	/** The default vehicle as the server has it. */
	defaultId: string | null;
	/** Why there is no account, if the reason is not "signed out" (e.g. offline). */
	failure: Failure | null;
	/** The vehicles the account can see; null when they could not be loaded, or signed out. */
	vehicles: Vehicle[] | null;
	/** The server could not be reached: account and vehicles are those of the last time, from this device. */
	offline: boolean;
}

/** Puts the archived vehicle somebody looks at in the place of the default vehicle, for the app only. */
function withLook(data: Omit<LayoutData, 'defaultId'>): LayoutData {
	const { me, vehicles } = data;
	// Archived a moment ago, and the account was asked before: the server has another one by now, or none.
	const old = isArchived(activeVehicle(vehicles, me?.default_vehicle_id));
	const defaultId = old ? null : (me?.default_vehicle_id ?? null);
	if (me === null || vehicles === null) return { ...data, defaultId };
	const looked = lookedAt(me.id);
	const there = isArchived(activeVehicle(vehicles, looked));
	// In use again, deleted, or no longer shared: it is over.
	if (looked !== null && !there) stopLooking();
	return { ...data, me: { ...me, default_vehicle_id: there ? looked : defaultId }, defaultId };
}

/** The server gave no answer: whoever used the app last on this device goes on with what is stored. */
async function withoutConnection(failure: Failure): Promise<LayoutData | null> {
	const saved = await savedAccount();
	if (saved === null) return null;
	const chosen = vehicleChosenHere(saved.me.id);
	const me = chosen === null ? saved.me : { ...saved.me, default_vehicle_id: chosen };
	return withLook({
		instance: saved.instance,
		me,
		failure,
		vehicles: saved.vehicles,
		offline: true
	});
}

/** A vehicle chosen without a connection counts on: the server hears of it now. */
async function settleChoice(me: Me, fetch: typeof globalThis.fetch): Promise<Me> {
	const chosen = vehicleChosenHere(me.id);
	if (chosen === null) return me;
	if (chosen === me.default_vehicle_id) {
		dropVehicleChoice();
		return me;
	}
	try {
		const settled = await api.setDefaultVehicle(chosen, fetch);
		dropVehicleChoice();
		return settled;
	} catch (caught) {
		if (unreachable(failureOf(caught))) return { ...me, default_vehicle_id: chosen };
		// Refused: the vehicle is gone, and what the server says counts.
		dropVehicleChoice();
		return me;
	}
}

/** Loads the account and the instance facts, and sends the browser where it belongs. */
export async function load({ url, fetch }: { url: URL; fetch: typeof globalThis.fetch }) {
	// A sign-out the server has not heard of comes first, or its session would sign somebody in again without a word.
	if (signOutOwed()) {
		const [left, facts] = await Promise.all([
			settleSignOut(),
			api.instance(fetch).catch(() => null)
		]);
		if (left !== null) {
			await clearCache();
			const target = gate(url.pathname, null, left);
			if (target !== null) redirect(307, resolve(target));
			return withLook({ instance: facts, me: null, failure: left, vehicles: null, offline: false });
		}
	}
	const ticket = cacheTicket();
	const [instance, account] = await Promise.allSettled([api.instance(fetch), api.me(fetch)]);
	let me = account.status === 'fulfilled' ? account.value : null;
	const failure = account.status === 'rejected' ? failureOf(account.reason) : null;
	if (failure !== null && unreachable(failure)) {
		const saved = await withoutConnection(failure);
		if (saved !== null) {
			const target = gate(url.pathname, saved.me, null);
			if (target !== null) redirect(307, resolve(target));
			return saved;
		}
	}
	// Signed out, here or by the server (a lost phone): nobody opens the app without a connection as this account any more.
	if (failure?.kind === 'unauthorized') await clearCache();
	const target = gate(url.pathname, me, failure);
	if (target !== null) redirect(307, resolve(target));
	if (me !== null) {
		// Signed in to accept a link to a vehicle: back to it, however the sign-in went (code, new password, provider).
		if (url.pathname === '/' && pendingInvitation.peek() !== null)
			redirect(307, resolve('/invite'));
		// Back from a step-up at the provider that started on a page of the administration, or on a vehicle's page.
		const section = adminTarget(url, adminPlace.peek());
		if (section !== null) redirect(307, `${resolve(section)}${url.search}`);
		const vehicle = resumeTarget(url, me.id, resume.peek());
		if (vehicle !== null) {
			redirect(307, `${resolve('/vehicles/[id]', { id: vehicle })}${url.search}`);
		}
	}
	// "No vehicle" and "the vehicles could not be loaded" are different things: null is the second.
	const ready = me !== null && !me.must_change_password && !me.setup_pending;
	let vehicles: Vehicle[] | null = null;
	let offline = false;
	if (me !== null && ready) {
		me = await settleChoice(me, fetch);
		try {
			vehicles = await api.vehicles(fetch);
		} catch (caught) {
			const saved = unreachable(failureOf(caught)) ? await savedAccount() : null;
			if (saved?.me.id === me.id && saved.vehicles !== null) {
				vehicles = saved.vehicles;
				offline = true;
			}
		}
	}
	const facts = instance.status === 'fulfilled' ? instance.value : null;
	if (me !== null && vehicles !== null && !offline) {
		void saveAccount({ me, instance: facts, vehicles }, ticket);
	}
	return withLook({ instance: facts, me, failure, vehicles, offline });
}
