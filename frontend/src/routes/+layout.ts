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
import { gate } from '#lib/gate.ts';
import { pendingInvitation } from '#lib/invitations/pending.ts';
import { resume, resumeTarget } from '#lib/sso/resume.ts';

export const ssr = false;
export const prerender = false;

export interface LayoutData {
	instance: InstanceInfo | null;
	me: Me | null;
	/** Why there is no account, if the reason is not "signed out" (e.g. offline). */
	failure: Failure | null;
	/** The vehicles the account can see; null when they could not be loaded, or signed out. */
	vehicles: Vehicle[] | null;
}

/** Loads the account and the instance facts, and sends the browser where it belongs. */
export async function load({ url, fetch }: { url: URL; fetch: typeof globalThis.fetch }) {
	const [instance, account] = await Promise.allSettled([api.instance(fetch), api.me(fetch)]);
	const me = account.status === 'fulfilled' ? account.value : null;
	const failure = account.status === 'rejected' ? failureOf(account.reason) : null;
	const target = gate(url.pathname, me, failure);
	if (target !== null) redirect(307, resolve(target));
	if (me !== null) {
		// Signed in to accept a link to a vehicle: back to it, however the sign-in went (code, new password, provider).
		if (url.pathname === '/' && pendingInvitation.peek() !== null)
			redirect(307, resolve('/invite'));
		// Back from a step-up at the provider that started on a vehicle's page.
		const vehicle = resumeTarget(url, me.id, resume.peek());
		if (vehicle !== null) {
			redirect(307, `${resolve('/vehicles/[id]', { id: vehicle })}${url.search}`);
		}
	}
	// "No vehicle" and "the vehicles could not be loaded" are different things: null is the second.
	const vehicles =
		me !== null && !me.must_change_password && !me.setup_pending
			? await api.vehicles(fetch).catch(() => null)
			: null;
	return {
		instance: instance.status === 'fulfilled' ? instance.value : null,
		me,
		failure,
		vehicles
	} satisfies LayoutData;
}
