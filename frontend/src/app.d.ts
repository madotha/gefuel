// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	namespace App {
		interface PageState {
			/** The user an admin opened in the administration (shallow routing, so the back gesture returns to the list). */
			user?: string;
			/** The car sheet is open (shallow routing, so the back gesture closes it). */
			carSheet?: boolean;
			/** What is open on a car's page (shallow routing, so the back gesture closes it). */
			car?: { view: 'edit' | 'delete' } | { view: 'plate'; plate: string | null };
		}
	}
}

export {};
