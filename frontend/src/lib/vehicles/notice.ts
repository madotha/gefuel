/**
 * What just happened to a vehicle ("Kombi was deleted"), for the page the user lands on: it takes the text once, when it
 * opens. In memory only.
 */
let text = '';
let gone: string | null = null;

export const vehicleNotice = {
	/** `without`: the vehicle that is no longer there; the list may open before the server has said so. */
	leave(message: string, without: string | null = null): void {
		text = message;
		gone = without;
	},
	/** Look before `take`. */
	gone: (): string | null => gone,
	take(): string {
		const message = text;
		text = '';
		gone = null;
		return message;
	}
};
