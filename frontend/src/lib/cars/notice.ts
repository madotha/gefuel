/**
 * What just happened to a car ("Kombi was deleted"), for the page the user lands on: it takes the text once, when it
 * opens. In memory only.
 */
let text = '';

export const carNotice = {
	leave(message: string): void {
		text = message;
	},
	take(): string {
		const message = text;
		text = '';
		return message;
	}
};
