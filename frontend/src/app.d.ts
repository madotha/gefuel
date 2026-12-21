// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	namespace App {
		interface PageState {
			/** The user an admin opened in the administration (shallow routing, so the back gesture returns to the list). */
			user?: string;
		}
	}
}

export {};
