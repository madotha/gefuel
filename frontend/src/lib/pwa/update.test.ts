import { describe, expect, it, vi } from 'vitest';
import { SKIP_WAITING, watchForUpdate, type RegistrationLike, type WorkerLike } from './update.ts';

function worker(state = 'installing'): WorkerLike & { fire: () => void } {
	let listener: () => void = () => undefined;
	return {
		state,
		postMessage: vi.fn(),
		addEventListener: (_type, fn) => (listener = fn),
		fire: () => listener()
	};
}

function registration(parts: Partial<RegistrationLike> = {}) {
	let found: () => void = () => undefined;
	const value: RegistrationLike & { found: () => void } = {
		waiting: null,
		installing: null,
		addEventListener: (_type, fn) => (found = fn),
		found: () => found(),
		...parts
	};
	return value;
}

describe('watchForUpdate', () => {
	it('reports a worker that already waits', () => {
		const waiting = worker('installed');
		const seen = vi.fn();
		watchForUpdate(registration({ waiting }), () => true, seen);
		expect(seen).toHaveBeenCalledWith(waiting);
	});

	it('reports a worker that finishes installing while the app is open', () => {
		const installing = worker();
		const reg = registration({ installing });
		const seen = vi.fn();
		watchForUpdate(reg, () => true, seen);
		reg.found();
		expect(seen).not.toHaveBeenCalled();
		installing.state = 'installed';
		reg.waiting = installing;
		installing.fire();
		expect(seen).toHaveBeenCalledWith(installing);
	});

	it('reports a worker that was loading already when the watch began', () => {
		const installing = worker();
		const reg = registration({ installing });
		const seen = vi.fn();
		watchForUpdate(reg, () => true, seen);
		installing.state = 'installed';
		reg.waiting = installing;
		installing.fire();
		expect(seen).toHaveBeenCalledExactlyOnceWith(installing);
	});

	it('stays quiet at the very first install (nothing controls the page yet)', () => {
		const installing = worker();
		const reg = registration({ installing });
		const seen = vi.fn();
		watchForUpdate(reg, () => false, seen);
		reg.found();
		installing.state = 'installed';
		installing.fire();
		expect(seen).not.toHaveBeenCalled();
	});

	it('stays quiet when the first worker has taken over before its event arrives', () => {
		const installing = worker();
		const reg = registration({ installing });
		const seen = vi.fn();
		let controlled = false;
		watchForUpdate(reg, () => controlled, seen);
		installing.state = 'installed';
		reg.waiting = installing;
		controlled = true;
		installing.fire();
		expect(seen).not.toHaveBeenCalled();
	});

	it('ignores states other than installed', () => {
		const installing = worker();
		const reg = registration({ installing });
		const seen = vi.fn();
		watchForUpdate(reg, () => true, seen);
		reg.found();
		installing.state = 'activating';
		installing.fire();
		expect(seen).not.toHaveBeenCalled();
	});

	it('names the message the worker understands', () => {
		expect(SKIP_WAITING).toEqual({ type: 'SKIP_WAITING' });
	});
});
