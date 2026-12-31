<script lang="ts">
	import { onDestroy } from 'svelte';
	import { failureOf, redirectFor } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { outbox } from '#lib/offline/outbox.svelte.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { Button, Cell, type IconName } from '#lib/ui/index.ts';
	import { fetchExport, saveAsDownload, share, sizeText, viaShareSheet } from './download.ts';

	interface Props {
		label: string;
		hint?: string;
		/** On a tinted square, e.g. the type of the vehicle. */
		icon?: IconName;
		path: `/api/v1/${string}`;
		/** The name used when the server sends none. */
		fallbackName: string;
		/** Stops that wait on this device are missing in the file: said, unless it has none anyway. */
		stops?: boolean;
	}

	let { label, hint, icon, path, fallbackName, stops = true }: Props = $props();

	type State =
		| { step: 'idle' }
		| { step: 'loading'; bytes: number }
		| { step: 'ready'; file: File; url: string; shared: boolean }
		| { step: 'saved'; file: File; url: string }
		| { step: 'error'; message: string };

	let phase = $state<State>({ step: 'idle' });
	let message = $state('');

	function forget() {
		if (phase.step === 'ready' || phase.step === 'saved') URL.revokeObjectURL(phase.url);
	}
	onDestroy(forget);

	async function start() {
		if (phase.step === 'loading') return;
		forget();
		message = '';
		phase = { step: 'loading', bytes: 0 };
		try {
			const file = await fetchExport(path, fallbackName, (bytes) => {
				phase = { step: 'loading', bytes };
			});
			const url = URL.createObjectURL(file);
			if (viaShareSheet(file)) {
				// The share sheet needs a tap of its own: the one that started the download is
				// used up by the time the file has arrived.
				phase = { step: 'ready', file, url, shared: true };
			} else {
				saveAsDownload(url, file.name);
				phase = { step: 'saved', file, url };
			}
		} catch (error) {
			const failure = failureOf(error);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			message = failureMessage(failure);
			phase = { step: 'error', message };
		}
	}

	async function openShareSheet() {
		if (phase.step !== 'ready') return;
		try {
			await share(phase.file);
		} catch {
			message = m.export_share_failed();
		}
	}

	function saveAgain() {
		if (phase.step === 'saved') saveAsDownload(phase.url, phase.file.name);
	}

	const size = (file: File) => sizeText(file.size, getLocale());
</script>

<Cell {icon} tinted={icon !== undefined} {label} {hint} onclick={start} />
{#if phase.step === 'loading'}
	<Cell>
		<div class="status" role="status">
			<progress aria-label={m.export_preparing()}></progress>
			<span>
				{phase.bytes === 0
					? m.export_preparing()
					: m.export_loaded({ size: sizeText(phase.bytes, getLocale()) })}
			</span>
		</div>
	</Cell>
{:else if phase.step === 'ready'}
	<Cell>
		<div class="status" role="status">
			<span>{m.export_ready({ name: phase.file.name, size: size(phase.file) })}</span>
			{#if stops && outbox.entries.length > 0}<span>{m.export_waiting()}</span>{/if}
			<Button size="large" onclick={openShareSheet}>{m.export_share()}</Button>
			{#if message}<span class="problem" role="alert">{message}</span>{/if}
		</div>
	</Cell>
{:else if phase.step === 'saved'}
	<Cell>
		<div class="status" role="status">
			<span>{m.export_saved({ name: phase.file.name, size: size(phase.file) })}</span>
			{#if stops && outbox.entries.length > 0}<span>{m.export_waiting()}</span>{/if}
			<Button variant="tinted" onclick={saveAgain}>
				{m.export_again()}
			</Button>
		</div>
	</Cell>
{:else if phase.step === 'error'}
	<Cell>
		<div class="status" role="alert">
			<span class="problem">{m.export_failed()} {phase.message}</span>
		</div>
	</Cell>
{/if}

<style>
	.status {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		width: 100%;
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	progress {
		width: 100%;
		accent-color: var(--accent);
	}
	.problem {
		color: var(--danger, var(--text-primary));
	}
</style>
