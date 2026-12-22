/** Searches while someone types: after a short pause, and an answer that a later search overtook is dropped. */
export function latestSearch<T>(
	load: (text: string) => Promise<T>,
	done: (answer: T) => void,
	failed: (error: unknown) => void,
	pause = 250
) {
	let run = 0;
	let timer: ReturnType<typeof setTimeout> | undefined;
	const stop = () => {
		run += 1;
		clearTimeout(timer);
	};
	return {
		/** `now`: without the pause, e.g. for the list before anything is typed. */
		ask(text: string, now = false): void {
			stop();
			const mine = run;
			timer = setTimeout(
				async () => {
					try {
						const answer = await load(text);
						if (mine === run) done(answer);
					} catch (error) {
						if (mine === run) failed(error);
					}
				},
				now ? 0 : pause
			);
		},
		stop
	};
}
