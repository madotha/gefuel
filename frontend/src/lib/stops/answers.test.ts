import { describe, expect, it } from 'vitest';
import type { Failure } from '#lib/api/client.ts';
import { toFailure } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import { readStopFailure, savedText } from './answers.ts';
import { stop, typed } from './samples.ts';

const refused = (status: number, body: unknown) =>
	readStopFailure(toFailure(status, new Headers(), body), typed());

describe('readStopFailure', () => {
	it('puts each rejected field where it is on the screen', () => {
		const failure: Failure = {
			kind: 'validation',
			errors: [
				{ field: 'pump_price_per_l', code: 'too_large' },
				{ field: 'fx_rate', code: 'fx_rate_required' },
				{ field: 'note', code: 'too_long' }
			]
		};
		expect(readStopFailure(failure, typed())).toEqual({
			errors: {
				pump_total: m.field_too_large(),
				fx_rate: m.field_fx_rate_required(),
				note: m.field_note_too_long()
			},
			message: m.error_check_fields(),
			problem: null
		});
	});

	it('names the neighbours of an odometer that does not fit, with date and reading', () => {
		const previous = { id: 'a', occurred_at: '2026-12-12T08:10:00+01:00', odometer_km: '48215' };
		const next = { id: 'b', occurred_at: '2026-12-20T19:05:00+01:00', odometer_km: '48900.5' };
		const text = (neighbours: object) =>
			refused(409, { code: 'odometer_out_of_order', neighbours }).errors.odometer_km;
		const both = text({ previous, next });
		expect(both).toMatch(/48\D?215/);
		expect(both).toMatch(/48\D?900[.,]5/);
		expect(both).toContain('8:10');
		expect(both).toContain('12');
		expect(text({ previous, next: null })).not.toMatch(/900/);
		expect(text({ previous: null, next })).toMatch(/900/);
	});

	it('knows a lost answer from a refusal', () => {
		expect(readStopFailure({ kind: 'network' }, typed()).problem).toBe('lost');
		expect(refused(502, null)).toMatchObject({
			problem: 'lost',
			message: m.stop_lost_connection()
		});
		expect(refused(503, { code: 'busy' }).problem).toBe('lost');
		expect(refused(409, { code: 'stop_exists' }).problem).toBe('exists');
		expect(refused(409, { code: 'stop_deleted' }).problem).toBe('deleted');
		expect(refused(409, { code: 'id_taken' }).problem).toBe('taken');
		expect(refused(403, { code: 'forbidden' }).problem).toBe('access');
		expect(refused(404, { code: 'not_found' }).problem).toBe('access');
	});
});

describe('savedText', () => {
	const consumption = (state: 'none' | 'void' | 'known', l_per_100km: string | null = null) => ({
		consumption: { state, l_per_100km }
	});

	it('says the consumption, or why there is none yet', () => {
		const says = (more: Parameters<typeof stop>[0]) => savedText(stop(more));
		expect(says(consumption('known', '6.84'))).toMatch(/74[.,]10 CHF.*6[.,]8 L\/100/);
		expect(says(consumption('void'))).toContain(m.stop_saved_void());
		expect(says({ is_full: false })).toContain(m.stop_saved_partial());
		expect(says({ odometer_km: null })).toContain(m.stop_saved_no_odometer());
		expect(says({})).toContain(m.stop_saved_first());
	});
});
