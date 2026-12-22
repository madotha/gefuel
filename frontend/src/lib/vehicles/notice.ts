/**
 * What just happened to a vehicle ("Kombi was deleted"), for the page the user lands on: it takes the text once, when it
 * opens. In memory only.
 */
let text = '';

export const vehicleNotice = {
	leave(message: string): void {
		text = message;
	},
	take(): string {
		const message = text;
		text = '';
		return message;
	}
};
