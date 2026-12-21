import { describe, expect, it } from 'vitest';
import type { Car } from '#lib/api/client.ts';
import { activeCar, canLog, carChoice } from './cars.ts';

const car = (overrides: Partial<Car> = {}): Car => ({
	id: 'a',
	name: 'Kombi',
	fuel_type: 'petrol',
	currency: 'CHF',
	role: 'owner',
	owner_display_name: 'Alex',
	plates: [],
	version: 1,
	created_at: '2026-12-21T00:00:00Z',
	updated_at: '2026-12-21T00:00:00Z',
	...overrides
});

describe('activeCar', () => {
	const cars = [car(), car({ id: 'b' })];

	it('is the default car', () => {
		expect(activeCar(cars, 'b')?.id).toBe('b');
	});

	it('is none without a default, never a guess', () => {
		expect(activeCar(cars, null)).toBeNull();
		expect(activeCar(cars, 'gone')).toBeNull();
		expect(activeCar([], null)).toBeNull();
		expect(activeCar(null, 'a')).toBeNull();
	});
});

describe('canLog', () => {
	it('needs a car and more than reading rights', () => {
		expect(canLog(null)).toBe(false);
		expect(canLog(car())).toBe(true);
		expect(canLog(car({ role: 'member' }))).toBe(true);
		expect(canLog(car({ role: 'read_only' }))).toBe(false);
	});
});

describe('carChoice', () => {
	it('names the role only on shared cars', () => {
		expect(carChoice(car(), 'a').badge).toBeUndefined();
		expect(carChoice(car({ role: 'member' }), null).badge).toBeTruthy();
		expect(carChoice(car({ role: 'member' }), null).detail).toContain('Alex');
	});

	it('says which car is the default', () => {
		const parts = (defaultId: string) => carChoice(car(), defaultId).detail.split(' · ').length;
		expect(parts('a')).toBe(parts('b') + 1);
	});
});
