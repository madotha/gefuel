import { describe, expect, it, vi } from 'vitest';
import {
	fetchExport,
	fetchSelection,
	fileNameFrom,
	share,
	sizeText,
	viaShareSheet
} from './download.ts';
import { ApiError } from '#lib/api/client.ts';

const file = new File(['a'], 'x.csv', { type: 'text/csv' });

describe('fileNameFrom', () => {
	it('takes the plain name of the header', () => {
		expect(fileNameFrom('attachment; filename="gefuel-golf-2026-12-22.csv"', 'f.csv')).toBe(
			'gefuel-golf-2026-12-22.csv'
		);
	});
	it('falls back for a missing or odd header, never trusting a path', () => {
		expect(fileNameFrom(null, 'f.csv')).toBe('f.csv');
		expect(fileNameFrom('attachment', 'f.csv')).toBe('f.csv');
		expect(fileNameFrom('attachment; filename="../../x.csv"', 'f.csv')).toBe('f.csv');
	});
});

describe('sizeText', () => {
	it('counts in B, KB and MB', () => {
		expect(sizeText(12, 'en')).toBe('12 B');
		expect(sizeText(2_400, 'en')).toBe('2 KB');
		expect(sizeText(1_250_000, 'en')).toBe('1.3 MB');
		expect(sizeText(1_250_000, 'de')).toBe('1,3 MB');
	});
});

describe('the way out of the installed app', () => {
	const canShare = () => true;
	const shareFn = async () => {};
	it('uses the share sheet in the installed app only, and only where files can be shared', () => {
		expect(viaShareSheet(file, { standalone: true, canShare, share: shareFn })).toBe(true);
		expect(viaShareSheet(file, { standalone: false, canShare, share: shareFn })).toBe(false);
		expect(viaShareSheet(file, { standalone: true, share: shareFn })).toBe(false);
		expect(viaShareSheet(file, { standalone: true, canShare: () => false, share: shareFn })).toBe(
			false
		);
	});
	it('treats closing the sheet as no error', async () => {
		const abort = async () => {
			throw new DOMException('closed', 'AbortError');
		};
		expect(await share(file, { standalone: true, share: abort })).toBe(false);
		const fail = async () => {
			throw new DOMException('no', 'NotAllowedError');
		};
		await expect(share(file, { standalone: true, share: fail })).rejects.toThrow();
		expect(await share(file, { standalone: true, share: shareFn })).toBe(true);
	});
});

describe('fetchSelection', () => {
	it('sends the IDs and says how many are missing in the file', async () => {
		const fetchFn = vi.fn(
			async () => new Response('a\r\n', { headers: { 'x-exported-stops': '1' } })
		);
		const ids = ['1', '2', '2', '3'];
		const { file, missing } = await fetchSelection('v', ids, 'f.csv', () => {}, fetchFn);
		expect(await file.text()).toBe('a\r\n');
		expect(missing).toBe(2);
		expect(fetchFn).toHaveBeenCalledWith(
			'/api/v1/vehicles/v/export.csv',
			expect.objectContaining({ method: 'POST', body: JSON.stringify({ ids }) })
		);
	});
});

describe('fetchExport', () => {
	it('collects the body, reports progress and names the file', async () => {
		const response = new Response('a,b\r\n1,2\r\n', {
			headers: {
				'content-type': 'text/csv; charset=utf-8',
				'content-disposition': 'attachment; filename="gefuel-x-2026-12-22.csv"'
			}
		});
		const progress = vi.fn();
		const result = await fetchExport(
			'/api/v1/vehicles/x/export.csv',
			'f.csv',
			progress,
			async () => response
		);
		expect(result.name).toBe('gefuel-x-2026-12-22.csv');
		expect(result.type).toBe('text/csv');
		expect(await result.text()).toBe('a,b\r\n1,2\r\n');
		expect(progress).toHaveBeenLastCalledWith(10);
	});
	it('turns an error answer into the usual failure', async () => {
		const body = JSON.stringify({ code: 'not_found' });
		await expect(
			fetchExport(
				'/api/v1/vehicles/x/export.csv',
				'f.csv',
				() => {},
				async () => new Response(body, { status: 404 })
			)
		).rejects.toMatchObject({ failure: { kind: 'problem', status: 404, code: 'not_found' } });
	});
	it('counts a cut-off or unreachable answer as a network failure', async () => {
		const broken = new ReadableStream({
			start(controller) {
				controller.enqueue(new Uint8Array([1]));
				controller.error(new Error('aborted'));
			}
		});
		const error = await fetchExport(
			'/api/v1/me/export.json',
			'f.json',
			() => {},
			async () => new Response(broken)
		).catch((e) => e);
		expect(error).toBeInstanceOf(ApiError);
		expect(error.failure).toEqual({ kind: 'network' });
		await expect(
			fetchExport(
				'/api/v1/me/export.json',
				'f.json',
				() => {},
				async () => {
					throw new TypeError('offline');
				}
			)
		).rejects.toMatchObject({ failure: { kind: 'network' } });
	});
});
