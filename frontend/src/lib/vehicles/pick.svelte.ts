import { goto, refreshAll } from '$app/navigation';
import { resolve } from '$app/paths';
import { page } from '$app/state';
import { api, failureOf, redirectFor } from '#lib/api/client.ts';
import { failureMessage } from '#lib/api/messages.ts';
import { chooseVehicleHere, unreachable } from '#lib/offline/cache.ts';
import { m } from '#lib/paraglide/messages.js';
import { lookAt, stopLooking } from './looking.ts';

let busy = $state(false);

/** Another vehicle for the whole app, from the vehicle sheet or the sidebar. */
export const vehiclePick = {
	get busy(): boolean {
		return busy;
	},
	/** Resolves when the app shows the vehicle: null, or the reason why it does not. */
	async choose(id: string): Promise<string | null> {
		if (busy) return null;
		busy = true;
		try {
			await api.setDefaultVehicle(id).catch((caught) => {
				// Without a connection the choice counts on this device until the server hears of it.
				const offline = page.data.offline === true && unreachable(failureOf(caught));
				if (!offline || !chooseVehicleHere(page.data.me.id, id)) throw caught;
			});
			stopLooking();
			// Keeps page.state: what is open stays open.
			await refreshAll();
			return null;
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
			return m.vehicle_switch_failed({ reason: failureMessage(failure) });
		} finally {
			busy = false;
		}
	},
	/** The whole app shows an archived vehicle, only to look at, until another one is chosen. */
	async look(id: string): Promise<void> {
		lookAt(page.data.me.id, id);
		await goto(resolve('/history'), { invalidateAll: true });
	},
	async endLook(): Promise<void> {
		stopLooking();
		await refreshAll();
	}
};
