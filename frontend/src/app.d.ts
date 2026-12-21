// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	/** The version in package.json, filled in by vite.config.ts at build time. */
	const __APP_VERSION__: string;

	namespace App {
		interface PageState {
			/** The user an admin opened in the administration (shallow routing, so the back gesture returns to the list). */
			user?: string;
			/** The car sheet is open (shallow routing, so the back gesture closes it). */
			carSheet?: boolean;
		}
	}
}

export {};
