// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	namespace App {
		interface PageState {
			/** The user an admin opened in the administration (shallow routing, so the back gesture returns to the list). */
			user?: string;
			/** The vehicle sheet is open (shallow routing, so the back gesture closes it). */
			vehicleSheet?: boolean;
			/** The kinds of vehicles are open in the form for a vehicle (shallow routing, as above). */
			vehicleKinds?: boolean;
			/** The form for a new stop is open in its sheet, over the page. */
			addStop?: boolean;
			/** The plan that is open in its sheet, over the page: to look at, to put off, or in its form (as above). */
			plan?: import('#lib/plans/open.svelte.ts').PlanStep;
			/** The question whether to discard what is typed in the form of a plan is open (as above). */
			discardPlan?: boolean;
			/** The inbox is open beside the page, on the desktop (as above). */
			inbox?: boolean;
			/** The search for a station on the map, by the ID of the field it belongs to (as above). */
			stationMap?: string;
			/** What is open on the page for finding stations: one of them, or on top of it the choice of a map app (as above). */
			finder?: 'station' | 'apps';
			/** The question whether to discard an unsaved stop is open (shallow routing, as above). */
			discardStop?: boolean;
			/** The question whether to discard a stop that waits to be sent is open (shallow routing, as above). */
			discardWaiting?: boolean;
			/** The question whether to sign out although stops wait is open (shallow routing, as above). */
			signOut?: boolean;
			/** The form on a stop's page is open, or on top of it the question whether to discard the changes. */
			stop?: 'edit' | 'discard';
			/** The question whether a stop to delete was a real one is open (shallow routing, as above). */
			deleteStop?: boolean;
			/** On the phone the history is there to select stops (as above). The questions below lie on top of it. */
			selecting?: boolean;
			/** What is open about the selected stops: the question before deleting, or the station (as above). */
			selection?: 'gap' | 'station';
			/** The question which file is meant, of the selected or of all matching entries, is open (as above). */
			csv?: 'selected' | 'matching';
			/** The columns of the table are being chosen (as above). */
			columns?: boolean;
			/** What is open on a vehicle's page (shallow routing, so the back gesture closes it). */
			vehicle?:
				| { view: 'edit' | 'delete' | 'archive' | 'reactivate' }
				| { view: 'plate'; plate: string | null };
			/** The photo on a vehicle's page is open, with what can be done with it (as above). */
			photo?: boolean;
			/** The open sheet about sharing on a vehicle's page (shallow routing, as above). */
			sharing?: { view: 'add' | 'link' | 'leave' } | { view: 'member'; user: string };
			/** The place of a field of the form is being chosen, by the key of the field (shallow routing, as above). */
			field?: string;
			/**
			 * The step of the import, how many of its steps lie below it in the history, and the open row (shallow routing: the back
			 * gesture goes one step back).
			 */
			import?: { step: string; depth: number; row?: string };
			/** The question whether to undo this import is open (as above). */
			importUndo?: string;
			/** The question about a sharing switch in the administration is open (shallow routing, as above). */
			sharingSwitch?: boolean;
		}
	}
}

export {};
