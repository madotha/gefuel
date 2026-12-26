/**
 * Downloads of the exports (CSV of a vehicle, JSON backup).
 *
 * The file is fetched with the session cookie (same origin, like every API call) and handed
 * to the person afterwards, so there is never a navigation to the file: a page that was opened
 * for a download has no way back in an app installed on the iPhone's home screen. Where the
 * app is installed and the device can share files, the share sheet offers "Save to Files";
 * in a browser the file is saved like any download.
 */
import { isStandalone } from '#lib/pwa/device.ts';
import { ApiError, toFailure } from '#lib/api/client.ts';

const vehiclePath = (id: string) => `/api/v1/vehicles/${encodeURIComponent(id)}` as const;

/** The API path of a vehicle's CSV. */
export const csvPath = (vehicleId: string) => `${vehiclePath(vehicleId)}/export.csv` as const;

/** The same for its costs, a file of its own. */
export const costsCsvPath = (vehicleId: string) =>
	`${vehiclePath(vehicleId)}/export-costs.csv` as const;

/** The API path of the JSON backup. */
export const BACKUP_PATH = '/api/v1/me/export.json' as const;

/** The name from a `Content-Disposition` header; `fallback` when it is missing or odd. */
export function fileNameFrom(disposition: string | null, fallback: string): string {
	const found = /filename="([A-Za-z0-9._-]{1,100})"/.exec(disposition ?? '');
	return found ? found[1] : fallback;
}

/** `1.2 MB`, `340 KB`, `12 B`, in the locale's number format. */
export function sizeText(bytes: number, locale?: string): string {
	const number = (value: number, digits: number) =>
		new Intl.NumberFormat(locale, { maximumFractionDigits: digits }).format(value);
	if (bytes < 1000) return `${number(bytes, 0)} B`;
	if (bytes < 1_000_000) return `${number(bytes / 1000, 0)} KB`;
	return `${number(bytes / 1_000_000, 1)} MB`;
}

/**
 * Fetches an export into memory (a vehicle's CSV or a backup is a few megabytes at most),
 * reporting the bytes received. Throws `ApiError` like every API call.
 */
export async function fetchExport(
	path: `/api/v1/${string}`,
	fallbackName: string,
	onProgress: (bytes: number) => void,
	fetchFn: typeof fetch = fetch
): Promise<File> {
	return (await fetchFile(path, {}, fallbackName, onProgress, fetchFn)).file;
}

/** Most stops and costs one selection may have. */
export const SELECTION_MAX = 5000;

/**
 * Fetches the CSV of some stops of a vehicle, or with `costs` of some costs (up to `SELECTION_MAX`). `missing`: how many of them are not in the
 * file, because they were deleted since they were selected.
 */
export async function fetchSelection(
	vehicleId: string,
	ids: string[],
	fallbackName: string,
	onProgress: (bytes: number) => void,
	fetchFn: typeof fetch = fetch,
	costs = false
): Promise<{ file: File; missing: number }> {
	const init = {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({ ids })
	};
	const { file, headers } = await fetchFile(
		(costs ? costsCsvPath : csvPath)(vehicleId),
		init,
		fallbackName,
		onProgress,
		fetchFn
	);
	const written = Number(
		headers.get(costs ? 'x-exported-costs' : 'x-exported-stops') ?? ids.length
	);
	return { file, missing: Math.max(0, new Set(ids).size - written) };
}

async function fetchFile(
	path: `/api/v1/${string}`,
	init: RequestInit,
	fallbackName: string,
	onProgress: (bytes: number) => void,
	fetchFn: typeof fetch
): Promise<{ file: File; headers: Headers }> {
	let response: Response;
	try {
		response = await fetchFn(path, {
			...init,
			credentials: 'same-origin',
			cache: 'no-store',
			redirect: 'error'
		});
	} catch {
		throw new ApiError({ kind: 'network' });
	}
	if (!response.ok) {
		let parsed: unknown = null;
		try {
			parsed = await response.json();
		} catch {
			// Not JSON: the status alone decides.
		}
		throw new ApiError(toFailure(response.status, response.headers, parsed));
	}
	const parts: Uint8Array[] = [];
	let received = 0;
	try {
		if (response.body) {
			const reader = response.body.getReader();
			for (;;) {
				const { done, value } = await reader.read();
				if (done) break;
				parts.push(value);
				received += value.length;
				onProgress(received);
			}
		} else {
			const bytes = new Uint8Array(await response.arrayBuffer());
			parts.push(bytes);
			onProgress(bytes.length);
		}
	} catch {
		// The server aborts a response it could not finish: a broken file is no file.
		throw new ApiError({ kind: 'network' });
	}
	const type = (response.headers.get('content-type') ?? '').split(';')[0].trim();
	const file = new File(
		parts as BlobPart[],
		fileNameFrom(response.headers.get('content-disposition'), fallbackName),
		{ type: type || 'application/octet-stream' }
	);
	return { file, headers: response.headers };
}

interface ShareEnvironment {
	standalone: boolean;
	canShare?: (data: ShareData) => boolean;
	share?: (data: ShareData) => Promise<void>;
}

/** What the browser tells about the app being installed and sharing files. */
export function environment(): ShareEnvironment {
	if (typeof navigator === 'undefined') return { standalone: false };
	const nav = navigator;
	return {
		standalone: isStandalone(),
		canShare: typeof nav.canShare === 'function' ? nav.canShare.bind(nav) : undefined,
		share: typeof nav.share === 'function' ? nav.share.bind(nav) : undefined
	};
}

/**
 * Whether the file goes through the share sheet: only in the installed app, where a saved
 * file or a file page would leave no way back, and only if the device can share this file.
 * A browser saves the file as a download.
 */
export function viaShareSheet(file: File, env: ShareEnvironment = environment()): boolean {
	return env.standalone && !!env.canShare && !!env.share && env.canShare({ files: [file] });
}

/** Opens the share sheet; `false` when the person closed it without choosing. */
export async function share(file: File, env: ShareEnvironment = environment()): Promise<boolean> {
	try {
		await env.share!({ files: [file], title: file.name });
		return true;
	} catch (error) {
		if (error instanceof DOMException && error.name === 'AbortError') return false;
		throw error;
	}
}

/** Saves the file like a download link would (an anchor click; the page stays where it is). */
export function saveAsDownload(url: string, name: string): void {
	const link = document.createElement('a');
	link.href = url;
	link.download = name;
	link.rel = 'noopener';
	link.style.display = 'none';
	document.body.append(link);
	link.click();
	link.remove();
}
