// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	namespace App {
		interface PageState {
			/** The user an admin opened in the administration (shallow routing, so the back gesture returns to the list). */
			user?: string;
			/** The vehicle sheet is open (shallow routing, so the back gesture closes it). */
			vehicleSheet?: boolean;
			/** The question whether to discard an unsaved stop is open (shallow routing, as above). */
			discardStop?: boolean;
			/** The form on a stop's page is open, or on top of it the question whether to discard the changes. */
			stop?: 'edit' | 'discard';
			/** What is open on a vehicle's page (shallow routing, so the back gesture closes it). */
			vehicle?: { view: 'edit' | 'delete' } | { view: 'plate'; plate: string | null };
		}
	}
}

export {};
