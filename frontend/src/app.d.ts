// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	namespace App {
		interface PageState {
			/** The user an admin opened in the administration (shallow routing, so the back gesture returns to the list). */
			user?: string;
			/** The vehicle sheet is open (shallow routing, so the back gesture closes it). */
			vehicleSheet?: boolean;
			/** What is open on a vehicle's page (shallow routing, so the back gesture closes it). */
			vehicle?: { view: 'edit' | 'delete' } | { view: 'plate'; plate: string | null };
		}
	}
}

export {};
