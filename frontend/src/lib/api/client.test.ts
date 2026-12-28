import { describe, expect, it, vi } from 'vitest';
import {
	ApiError,
	api,
	failureOf,
	fieldErrors,
	parseRetryAfter,
	redirectFor,
	request,
	toFailure,
	type Failure
} from './client.ts';

const problem = (status: number, code: string, extra: Record<string, unknown> = {}) => ({
	type: 'about:blank',
	title: 'x',
	status,
	code,
	...extra
});
const headers = (init: Record<string, string> = {}) => new Headers(init);

describe('toFailure', () => {
	it('401 means "log in", except a wrong login', () => {
		expect(toFailure(401, headers(), problem(401, 'unauthorized'))).toEqual({
			kind: 'unauthorized',
			code: 'unauthorized'
		});
		expect(toFailure(401, headers(), null)).toEqual({ kind: 'unauthorized', code: 'unauthorized' });
		expect(toFailure(401, headers(), problem(401, 'totp_attempts_used_up'))).toEqual({
			kind: 'unauthorized',
			code: 'totp_attempts_used_up'
		});
		expect(toFailure(401, headers(), problem(401, 'invalid_credentials'))).toEqual({
			kind: 'problem',
			status: 401,
			code: 'invalid_credentials',
			requestId: null
		});
	});

	it('403 password_change_required sends to the password page, other 403s do not', () => {
		const required = toFailure(403, headers(), problem(403, 'password_change_required'));
		expect(required).toEqual({ kind: 'password_change_required' });
		expect(redirectFor(required)).toBe('/password');
		const forbidden = toFailure(403, headers(), problem(403, 'forbidden'));
		expect(forbidden.kind).toBe('problem');
		expect(redirectFor(forbidden)).toBeNull();
		expect(redirectFor(toFailure(401, headers(), null))).toBe('/login');
	});

	it('429 and 503 carry the seconds from Retry-After', () => {
		expect(
			toFailure(429, headers({ 'retry-after': '60' }), problem(429, 'too_many_requests'))
		).toEqual({ kind: 'retry', status: 429, code: 'too_many_requests', seconds: 60 });
		expect(toFailure(503, headers({ 'retry-after': '5' }), problem(503, 'busy'))).toEqual({
			kind: 'retry',
			status: 503,
			code: 'busy',
			seconds: 5
		});
		expect(toFailure(503, headers(), problem(503, 'unavailable'))).toEqual({
			kind: 'retry',
			status: 503,
			code: 'unavailable',
			seconds: null
		});
		// A proxy's HTML error page: no body to read, the status decides.
		expect(toFailure(503, headers(), null)).toEqual({
			kind: 'retry',
			status: 503,
			code: '',
			seconds: null
		});
	});

	it('422 validation lists the fields', () => {
		const failure = toFailure(
			422,
			headers(),
			problem(422, 'validation', {
				errors: [{ field: 'new_password', code: 'too_short' }, { field: 'broken' }, 'nonsense']
			})
		);
		expect(failure).toEqual({
			kind: 'validation',
			errors: [{ field: 'new_password', code: 'too_short' }]
		});
		expect(fieldErrors(failure)).toEqual({ new_password: 'too_short' });
		expect(fieldErrors({ kind: 'network' })).toEqual({});
	});

	it('anything else keeps status, code and request ID', () => {
		expect(toFailure(500, headers(), problem(500, 'internal', { request_id: 'abc-123' }))).toEqual({
			kind: 'problem',
			status: 500,
			code: 'internal',
			requestId: 'abc-123'
		});
		expect(toFailure(404, headers(), 'not an object')).toEqual({
			kind: 'problem',
			status: 404,
			code: '',
			requestId: null
		});
	});
});

describe('parseRetryAfter', () => {
	it('reads seconds and HTTP dates', () => {
		const now = Date.parse('2026-12-20T12:00:00Z');
		expect(parseRetryAfter('120')).toBe(120);
		expect(parseRetryAfter(' 7 ')).toBe(7);
		expect(parseRetryAfter('Sun, 20 Dec 2026 12:00:30 GMT', now)).toBe(30);
		expect(parseRetryAfter('Sun, 20 Dec 2026 11:00:00 GMT', now)).toBe(0);
		expect(parseRetryAfter('soon')).toBeNull();
		expect(parseRetryAfter('-5')).toBeNull();
		expect(parseRetryAfter(null)).toBeNull();
	});
});

describe('request', () => {
	const json = (status: number, body: unknown, init: Record<string, string> = {}) =>
		new Response(JSON.stringify(body), {
			status,
			headers: { 'content-type': 'application/problem+json', ...init }
		});

	it('sends JSON to the same origin and returns the parsed answer', async () => {
		const fetchFn = vi.fn(async () => json(200, { username: 'admin' }));
		const result = await request('POST', '/api/v1/auth/login', { username: 'a' }, fetchFn);
		expect(result).toEqual({ username: 'admin' });
		expect(fetchFn).toHaveBeenCalledWith('/api/v1/auth/login', {
			method: 'POST',
			headers: { accept: 'application/json', 'content-type': 'application/json' },
			body: '{"username":"a"}',
			credentials: 'same-origin',
			cache: 'no-store',
			redirect: 'error'
		});
	});

	it('returns nothing for 204 and sends no body when there is none', async () => {
		const fetchFn = vi.fn(async () => new Response(null, { status: 204 }));
		await expect(request('POST', '/api/v1/auth/logout', undefined, fetchFn)).resolves.toBe(
			undefined
		);
		expect(fetchFn).toHaveBeenCalledWith(
			'/api/v1/auth/logout',
			expect.objectContaining({ headers: { accept: 'application/json' }, body: undefined })
		);
	});

	it('throws the mapped failure', async () => {
		const fetchFn = vi.fn(async () =>
			json(429, problem(429, 'too_many_requests'), { 'retry-after': '42' })
		);
		const error = await request('GET', '/api/v1/me', undefined, fetchFn).catch((e) => e);
		expect(error).toBeInstanceOf(ApiError);
		expect(failureOf(error)).toEqual<Failure>({
			kind: 'retry',
			status: 429,
			code: 'too_many_requests',
			seconds: 42
		});
	});

	it('turns a failed fetch or a non-JSON error page into a failure', async () => {
		const offline = vi.fn(async () => {
			throw new TypeError('Failed to fetch');
		});
		expect(
			failureOf(await request('GET', '/api/v1/me', undefined, offline).catch((e) => e))
		).toEqual({ kind: 'network' });
		const html = vi.fn(async () => new Response('<h1>Bad gateway</h1>', { status: 502 }));
		expect(failureOf(await request('GET', '/api/v1/me', undefined, html).catch((e) => e))).toEqual({
			kind: 'problem',
			status: 502,
			code: '',
			requestId: null
		});
		expect(failureOf(new Error('anything else'))).toEqual({ kind: 'network' });
	});

	it('refuses anything but a relative API path', async () => {
		const fetchFn = vi.fn();
		for (const path of ['https://evil.example/api/v1/me', '/api/v1//evil.example/x']) {
			await expect(request('GET', path as `/api/v1/${string}`, undefined, fetchFn)).rejects.toThrow(
				'not an API path'
			);
		}
		expect(fetchFn).not.toHaveBeenCalled();
	});
});

describe('several fuel stops', () => {
	const stop = { id: 'a', version: 3 };
	const next = { id: 'b', version: 1, local_date: '2026-03-07' };

	/** The path and the body of what `run` sends. */
	async function sent(answer: unknown, run: () => Promise<unknown>) {
		const fetchFn = vi.fn<typeof fetch>(async () => Response.json(answer));
		vi.stubGlobal('fetch', fetchFn);
		try {
			const result = await run();
			const [path, init] = fetchFn.mock.calls[0];
			return { result, path, body: init?.body ? JSON.parse(init.body as string) : undefined };
		} finally {
			vi.unstubAllGlobals();
		}
	}

	it('sends only the filters that are set', async () => {
		expect((await sent({}, () => api.fuelStops('v'))).path).toBe('/api/v1/vehicles/v/fuel-stops');
		const filter = { year: 2026, text: ' 100% & mehr ' };
		expect((await sent({}, () => api.fuelStops('v', 'c', filter, 200))).path).toBe(
			'/api/v1/vehicles/v/fuel-stops?year=2026&q=100%25+%26+mehr&before=c&limit=200'
		);
		const empty = { year: null, text: ' ' };
		expect((await sent([], () => api.historyMonths('v', 'fuel', empty))).path).toBe(
			'/api/v1/vehicles/v/history/months?kind=fuel'
		);
	});
	it('asks, marks or just deletes', async () => {
		const results = [{ id: 'a', outcome: 'done' }];
		const ask = await sent({ results }, () => api.deleteFuelStops('v', [stop], 'ask'));
		expect(ask.path).toBe('/api/v1/vehicles/v/fuel-stops/batch');
		expect(ask.body).toEqual({ action: 'delete', stops: [stop], on_gap: 'ask' });
		expect(ask.result).toEqual(results);
		const mark = await sent({ results }, () => api.deleteFuelStops('v', [stop], [next]));
		expect(mark.body).toEqual({
			action: 'delete',
			stops: [stop],
			on_gap: 'mark',
			next_stops: [{ id: 'b', version: 1 }]
		});
		const just = await sent({ results }, () => api.deleteFuelStops('v', [stop], 'just_delete'));
		expect(just.body).toEqual({ action: 'delete', stops: [stop] });
	});
	it('names every stop to mark', () => {
		const failure = toFailure(
			409,
			headers(),
			problem(409, 'consumption_gap', { next_stops: [next] })
		);
		expect(failure).toMatchObject({ code: 'consumption_gap', nextStops: [next] });
	});
});

describe('what the screens ask for', () => {
	const reads: [string, () => Promise<unknown>][] = [
		['the summary', () => api.vehicleSummary('v', '2026-12-28')],
		['the history', () => api.history('v', 'all')],
		['the months', () => api.historyMonths('v', 'all')],
		['the stops', () => api.fuelStops('v')],
		['the parts', () => api.parts('v')],
		['the stations', () => api.stations('v', '', 5)],
		['the years', () => api.costYears('v')]
	];
	it.each(reads)('%s: a network that hangs counts as none after 10 seconds', async (_, read) => {
		const limit = new AbortController();
		const timeout = vi.spyOn(AbortSignal, 'timeout').mockReturnValue(limit.signal);
		// Never answers by itself.
		const hangs: typeof fetch = (_path, init) =>
			new Promise((_done, reject) =>
				init?.signal?.addEventListener('abort', () => reject(new Error('aborted')))
			);
		vi.stubGlobal('fetch', hangs);
		try {
			const asked = read();
			expect(timeout).toHaveBeenCalledWith(10_000);
			limit.abort();
			await expect(asked).rejects.toMatchObject({ failure: { kind: 'network' } });
		} finally {
			vi.unstubAllGlobals();
			timeout.mockRestore();
		}
	});
});
