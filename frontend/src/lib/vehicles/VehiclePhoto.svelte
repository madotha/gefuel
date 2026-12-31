<script lang="ts">
	import { onDestroy, tick, untrack } from 'svelte';
	import { refreshAll } from '$app/navigation';
	import { page } from '$app/state';
	import { api, type Failure, type Vehicle } from '#lib/api/client.ts';
	import ExportRow from '#lib/export/ExportRow.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import { pushState } from '#lib/step.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { Button, Cell, ListGroup, Notice, Sheet } from '#lib/ui/index.ts';
	import { photoPath, photoUrl, PICTURES, shrink, UnreadablePicture } from './photo.ts';

	/**
	 * The photo as a card; a tap shows all of it, with what can be done with it. Without one the owner has a row to add it, everybody else
	 * sees nothing, and so it is without a connection: the picture is not kept on the device.
	 */
	interface Props {
		vehicle: Vehicle;
		/** The owner, and the vehicle is in use. */
		editable: boolean;
	}

	let { vehicle, editable }: Props = $props();

	const url = $derived(photoUrl(vehicle));
	/** The address that could not be loaded: no connection, or it is gone meanwhile. */
	let failed = $state<string | null>(null);
	const shown = $derived(url !== null && failed !== url);
	const open = $derived(page.state.photo === true && url !== null);

	/** There is a connection again, or somebody looks at the page again: the picture gets another try. */
	const again = () => (failed = null);

	/** The page shows another vehicle by now, or another page is there: what is open belongs to that one. */
	let gone = false;
	onDestroy(() => (gone = true));

	// Removed on another device while it was open: its step in the browser's history goes, too, or "Back" would do nothing.
	$effect(() => {
		if (page.state.photo === true && url === null) untrack(() => history.back());
	});

	let root: HTMLElement;
	let input: HTMLInputElement;
	let card = $state<HTMLElement | null>(null);
	let notice = $state('');
	let unreadable = $state(false);
	/** "Remove" was pressed: it is asked once more. */
	let removing = $state(false);

	function refused(failure: Failure): boolean | string {
		if (failure.kind === 'validation') return m.photo_unreadable();
		if (failure.kind !== 'problem') return false;
		// The page is out of date: archived, handed over, deleted, or an admin has switched photos off.
		if (['vehicle_archived', 'forbidden', 'not_found', 'photos_off'].includes(failure.code)) {
			// This part of the page goes with it, so the message must stand elsewhere.
			if (failure.code === 'photos_off') toast.show({ text: m.photo_off() });
			void refreshAll();
			return failure.code === 'photos_off';
		}
		return false;
	}
	const action = new ServerAction(refused);

	function show() {
		notice = action.message = '';
		unreadable = removing = false;
		void pushState('', { ...page.state, photo: true });
	}
	function close(): Promise<void> {
		if (gone || page.state.photo !== true) return Promise.resolve();
		return new Promise((done) => {
			addEventListener('popstate', () => setTimeout(done), { once: true });
			history.back();
		});
	}

	/** The row or the card that had the focus has made room for the other one. */
	async function keepFocus() {
		await tick();
		if (gone || (document.activeElement && document.activeElement !== document.body)) return;
		root.querySelector<HTMLElement>('button')?.focus();
	}

	function choose() {
		notice = action.message = '';
		unreadable = false;
		input.click();
	}

	async function chosen() {
		const file = input.files?.[0];
		// The same file again has to be a change as well.
		input.value = '';
		if (!file) return;
		await action.run(async () => {
			let small: Blob;
			try {
				small = await shrink(file);
			} catch (caught) {
				if (!(caught instanceof UnreadablePicture)) throw caught;
				unreadable = true;
				return;
			}
			await api.setVehiclePhoto(vehicle.id, small);
			await refreshAll();
			await close();
			notice = m.photo_saved();
			await keepFocus();
		});
	}

	const remove = () =>
		action.run(async () => {
			await api.removeVehiclePhoto(vehicle.id);
			await close();
			await refreshAll();
			notice = m.photo_removed();
			await keepFocus();
		});
</script>

{#snippet messages()}
	<p class="visually-hidden" role="status">{action.busy ? m.photo_working() : ''}</p>
	{#if unreadable}<Notice>{m.photo_unreadable()}</Notice>{/if}
	{#if action.message}<Notice>{action.message}</Notice>{/if}
{/snippet}

<svelte:window ononline={again} />
<svelte:document
	onvisibilitychange={() => {
		if (document.visibilityState === 'visible') again();
	}}
/>

<input bind:this={input} type="file" accept={PICTURES} hidden onchange={chosen} />

<div bind:this={root}>
	{#if shown}
		<button
			type="button"
			class="card photo"
			aria-haspopup="dialog"
			aria-label={m.photo_open({ name: vehicle.name })}
			bind:this={card}
			onclick={show}
		>
			<img src={url} alt="" onerror={() => (failed = url)} />
		</button>
	{:else if editable && url === null}
		<ListGroup>
			<Cell
				icon="camera"
				tinted
				label={action.busy ? m.photo_working() : m.photo_add()}
				hint={m.photo_add_hint()}
				onclick={() => {
					if (!action.busy) choose();
				}}
			/>
		</ListGroup>
	{/if}
</div>
{#if !open}
	{#if notice}<Notice tone="info">{notice}</Notice>{/if}
	{@render messages()}
{/if}

<Sheet
	{open}
	title={m.photo_title()}
	closeLabel={m.action_close()}
	onclose={() => void close()}
	returnFocus={card}
>
	{#if shown}<img class="whole" src={url} alt={m.photo_alt({ name: vehicle.name })} />{/if}
	{@render messages()}
	{#if removing}
		<p>{m.photo_remove_text()}</p>
		<Button variant="danger" size="large" disabled={action.busy} onclick={remove}>
			{m.photo_remove()}
		</Button>
		<Button variant="tinted" size="large" onclick={() => (removing = false)}>
			{m.action_cancel()}
		</Button>
	{:else}
		<ListGroup footer={m.photo_note()}>
			{#if editable}
				<Cell
					icon="camera"
					tinted
					label={action.busy ? m.photo_working() : m.photo_change()}
					onclick={() => {
						if (!action.busy) choose();
					}}
				/>
			{/if}
			<ExportRow
				icon="download"
				label={m.photo_download()}
				path={photoPath(vehicle)}
				stops={false}
				fallbackName="gefuel-{m.photo_title().toLowerCase()}.jpg"
			/>
			{#if editable}
				<Cell icon="trash" tinted label={m.photo_remove()} onclick={() => (removing = true)} />
			{/if}
		</ListGroup>
	{/if}
</Sheet>

<style>
	.photo {
		display: block;
		width: 100%;
		margin-top: var(--space-4);
		padding: 0;
		overflow: hidden;
		border: 0;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	/* The place is there before the picture: nothing moves when it comes. */
	.photo img {
		display: block;
		width: 100%;
		aspect-ratio: 16 / 9;
		object-fit: cover;
		background: var(--tint);
	}
	.photo:active img {
		opacity: 0.85;
	}
	.whole {
		display: block;
		width: 100%;
		max-height: 60dvh;
		object-fit: contain;
		border-radius: var(--radius);
	}
	@media (min-width: 1100px) {
		.photo {
			margin-top: 0;
		}
	}
</style>
