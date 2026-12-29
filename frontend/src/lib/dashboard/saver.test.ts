import { describe, expect, it } from 'vitest';
import { Saver } from './saver.ts';

/** A server that answers when the test says so, and remembers what it was sent. */
function server(failOn: number[] = []) {
	const received: number[][] = [];
	const events: string[] = [];
	let open = 0;
	let most = 0;
	const saver = new Saver<number[]>({
		async send(value) {
			open += 1;
			most = Math.max(most, open);
			await new Promise((done) => setTimeout(done, 1));
			open -= 1;
			if (failOn.includes(received.length + 1)) {
				received.push(value);
				throw new Error('refused');
			}
			received.push(value);
		},
		failed: () => void events.push('failed'),
		settled: () => void events.push('settled')
	});
	return { saver, received, events, most: () => most };
}

describe('Saver', () => {
	it('sends quick taps one after the other, in order, the last state last', async () => {
		const { saver, received, events, most } = server();
		for (const list of [[1], [1, 2], [2, 1], [2, 1, 3]]) saver.save(list);
		expect(saver.busy).toBe(4);
		await saver.done;
		expect(received).toEqual([[1], [1, 2], [2, 1], [2, 1, 3]]);
		expect(most()).toBe(1);
		expect(saver.busy).toBe(0);
		// One "settled" when everything is through, not one for each tap.
		expect(events).toEqual(['settled']);
	});

	it('drops the taps behind a failure, tells it, and works again afterwards', async () => {
		const { saver, received, events } = server([2]);
		saver.save([1]);
		saver.save([1, 2]);
		saver.save([1, 2, 3]);
		await saver.done;
		// The second was refused; the third was made on a state that did not come about.
		expect(received).toEqual([[1], [1, 2]]);
		expect(events).toEqual(['failed', 'settled']);
		saver.save([9]);
		await saver.done;
		expect(received.at(-1)).toEqual([9]);
	});

	it('goes on sending when telling a failure or the end of a row fails itself', async () => {
		const received: number[] = [];
		const failures: unknown[] = [];
		const saver = new Saver<number>({
			send: async (value) => void received.push(value),
			failed: (error) => {
				failures.push(error);
				throw new Error('cannot tell');
			},
			settled: () => {
				if (received.length === 1) throw new Error('cannot read the account');
			}
		});
		saver.save(1);
		await saver.done;
		expect(failures).toHaveLength(1);
		expect(saver.busy).toBe(0);
		saver.save(2);
		await saver.done;
		expect(received).toEqual([1, 2]);
		expect(failures).toHaveLength(1);
	});
});
