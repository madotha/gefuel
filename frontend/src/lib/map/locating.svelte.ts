import { locate, type LocateProblem } from '#lib/history/position.ts';
import { setAsking } from './asking.ts';
import type { Point } from './spots.ts';

/** The device's location: only here, and only as long as what asked for it is open. */
export class Locating {
	here = $state.raw<Point | null>(null);
	/** How exactly it is known, in metres. */
	accuracy = $state<number | null>(null);
	busy = $state(false);

	/** `asked`: on a tap. Without one a refusal is remembered on the device, and it is not asked for again by itself. */
	async find(asked: boolean): Promise<'found' | LocateProblem> {
		this.busy = true;
		if (!asked) setAsking(false);
		const answer = await locate();
		this.busy = false;
		if (typeof answer === 'string') {
			setAsking(answer !== 'denied');
			return answer;
		}
		setAsking(true);
		this.here = { lat: answer.lat, lon: answer.lon };
		this.accuracy = answer.accuracy;
		return 'found';
	}
}
