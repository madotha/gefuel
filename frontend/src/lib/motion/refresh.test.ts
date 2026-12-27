import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { pullToRefresh } from './refresh.ts';

class Part extends EventTarget {
	scrollTop = 0;
	touchAction = 'auto';
	parentElement: Part | null = null;
}

let page: EventTarget;
let under: Part;
let stop: () => void;
const allowed = vi.fn(() => true);
const move = vi.fn();
const release = vi.fn();

beforeEach(() => {
	page = new EventTarget();
	under = new Part();
	for (const name of ['addEventListener', 'removeEventListener'] as const)
		vi.stubGlobal(name, page[name].bind(page));
	vi.stubGlobal('Element', Part);
	vi.stubGlobal('document', { body: new Part() });
	vi.stubGlobal('getComputedStyle', (part: Part) => part);
	vi.stubGlobal('scrollY', 0);
	allowed.mockReset().mockReturnValue(true);
	move.mockReset();
	release.mockReset();
	stop = pullToRefresh({ enabled: allowed, far: () => 100, move, release });
});
afterEach(() => vi.unstubAllGlobals());

function send(type: string, ...fingers: [number, number][]) {
	const event = Object.assign(new Event(type), {
		touches: fingers.map(([clientX, clientY]) => ({ clientX, clientY }))
	});
	Object.defineProperty(event, 'target', { value: under });
	page.dispatchEvent(event);
}
const pull = (...way: [number, number][]) => {
	send('touchstart', [50, 100]);
	for (const at of way) send('touchmove', at);
};

it('refreshes when it is let go far enough', () => {
	pull([50, 160], [50, 215]);
	expect(move.mock.calls).toEqual([[0.5], [1.05]]);
	send('touchend');
	expect(release.mock.calls).toEqual([[true]]);
});

it('goes back after a short way, also when it was longer before', () => {
	pull([50, 230], [50, 150]);
	send('touchend');
	expect(release.mock.calls).toEqual([[false]]);
});

it('ends without refreshing when the system takes the finger or a second one comes', () => {
	pull([50, 230]);
	send('touchcancel');
	pull([50, 230]);
	send('touchstart', [50, 230], [90, 230]);
	send('touchend');
	expect(release.mock.calls).toEqual([[false], [false]]);
});

it.each<[string, [number, number]]>([
	['a tap that was not quite still', [54, 106]],
	['a way across', [110, 140]],
	['a way up', [50, 40]]
])('leaves %s alone, and what follows it', (_, first) => {
	pull(first);
	send('touchend');
	send('touchmove', [50, 300]);
	expect(move).not.toHaveBeenCalled();
	expect(release).not.toHaveBeenCalled();
});

it.each<[string, () => unknown]>([
	['the page is scrolled down', () => vi.stubGlobal('scrollY', 5)],
	['the app says no', () => allowed.mockReturnValue(false)],
	['a list under the finger is scrolled down', () => (under.scrollTop = 20)],
	[
		'something around it takes the finger itself',
		() => {
			under.parentElement = new Part();
			under.parentElement.touchAction = 'none';
		}
	],
	['it has ended', () => stop()]
])('does nothing when %s', (_, given) => {
	given();
	pull([50, 300]);
	send('touchend');
	expect(move).not.toHaveBeenCalled();
	expect(release).not.toHaveBeenCalled();
});
