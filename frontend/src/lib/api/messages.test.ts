import { expect, it } from 'vitest';
import { failureMessage } from './messages.ts';

const problem = (code: string) =>
	failureMessage({
		kind: 'problem',
		status: 403,
		code,
		requestId: null
	} as Parameters<typeof failureMessage>[0]);

it('names the setting when Gefuel is opened at an address it is not set up for', () => {
	expect(problem('cross_site')).toContain('PUBLIC_URL');
	expect(problem('cross_site')).not.toBe(problem('something_new'));
});
