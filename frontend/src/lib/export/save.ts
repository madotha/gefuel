import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { failureOf, redirectFor } from '#lib/api/client.ts';
import { failureMessage } from '#lib/api/messages.ts';
import { nouns } from '#lib/history/entry.ts';
import { outbox } from '#lib/offline/outbox.svelte.ts';
import { m } from '#lib/paraglide/messages.js';
import { getLocale } from '#lib/paraglide/runtime.js';
import { toast } from '#lib/toast.svelte.ts';
import { saveAsDownload, share, sizeText, viaShareSheet } from './download.ts';

const LONG_MS = 60_000;

/**
 * An export that starts from a button without a place of its own for what happens: the message at the bottom tells it.
 * `missing`: entries that are not in the file any more. Null: it was given up, and `load` has said why.
 */
export async function saveFile(
	load: () => Promise<{ file: File; missing: number } | null>,
	/** The file holds costs: none of them waits on this device. */
	costs = false
): Promise<void> {
	const preparing = { text: m.export_preparing(), ms: Infinity };
	toast.show(preparing);
	try {
		const answer = await load();
		toast.dismiss(preparing);
		if (answer === null) return;
		const { file, missing } = answer;
		const size = sizeText(file.size, getLocale());
		const notes = [
			missing === 1 ? m.export_missing_one(nouns(costs)) : '',
			missing > 1 ? m.export_missing({ count: String(missing), ...nouns(costs) }) : '',
			!costs && outbox.entries.length > 0 ? m.export_waiting() : ''
		];
		const text = (first: string) => [first, ...notes].filter(Boolean).join(' ');
		if (viaShareSheet(file)) {
			// The share sheet needs a click of its own.
			toast.show({
				text: text(m.export_ready({ name: file.name, size })),
				action: {
					label: m.export_share(),
					run: async () => {
						await share(file).catch(() => toast.show({ text: m.export_share_failed() }));
					}
				},
				ms: LONG_MS
			});
			return;
		}
		const url = URL.createObjectURL(file);
		saveAsDownload(url, file.name);
		setTimeout(() => URL.revokeObjectURL(url), LONG_MS);
		toast.show({ text: text(m.export_saved({ name: file.name, size })), ms: 10_000 });
	} catch (caught) {
		toast.dismiss(preparing);
		const failure = failureOf(caught);
		const target = redirectFor(failure);
		if (target) await goto(resolve(target), { invalidateAll: true });
		else toast.show({ text: `${m.export_failed()} ${failureMessage(failure)}`, ms: 12_000 });
	}
}
