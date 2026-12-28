<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type Plate } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice, TextField } from '#lib/ui/index.ts';

	interface Props {
		vehicleId: string;
		/** `null`: a new one. */
		plate: Plate | null;
		/** Done, with a sentence about what happened. */
		ondone: (notice: string) => void | Promise<void>;
		/** The server does not find the plate (or its vehicle) any more, or the vehicle is archived. */
		ongone: () => void | Promise<void>;
	}

	let { vehicleId, plate, ondone, ongone }: Props = $props();

	const existing = untrack(() => plate);
	let text = $state(existing?.plate ?? '');
	let note = $state(existing?.note ?? '');
	let busy = $state(false);
	let message = $state('');
	let errors = $state<Record<string, string>>({});

	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);

	async function run(action: () => Promise<string>) {
		if (busy) return;
		busy = true;
		message = '';
		errors = {};
		try {
			await ondone(await action());
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
			else if (
				failure.kind === 'problem' &&
				['not_found', 'vehicle_archived'].includes(failure.code)
			)
				await ongone();
			else {
				errors = fieldErrors(failure);
				message = failureMessage(failure);
			}
		} finally {
			busy = false;
		}
	}

	function save(event: SubmitEvent) {
		event.preventDefault();
		void run(async () => {
			const body = { plate: text, note: note.trim() || null };
			if (existing) {
				const saved = await api.updatePlate(vehicleId, existing.id, body);
				return m.vehicle_plate_saved({ plate: saved.plate });
			}
			const saved = await api.addPlate(vehicleId, body);
			return m.vehicle_plate_added({ plate: saved.plate });
		});
	}

	function remove() {
		if (!existing) return;
		void run(async () => {
			await api.deletePlate(vehicleId, existing.id);
			return m.vehicle_plate_removed({ plate: existing.plate });
		});
	}
</script>

<form onsubmit={save}>
	<ListGroup>
		<Cell>
			<TextField
				label={m.vehicle_plate()}
				bind:value={text}
				maxlength={20}
				autocomplete="off"
				autocapitalize="characters"
				spellcheck="false"
				error={error('plate')}
				required
			/>
		</Cell>
		<Cell>
			<TextField
				label={m.vehicle_plate_note()}
				bind:value={note}
				maxlength={100}
				autocomplete="off"
				hint={m.vehicle_plate_note_hint()}
				error={error('note')}
			/>
		</Cell>
	</ListGroup>
	{#if message}<Notice>{message}</Notice>{/if}
	<div class="actions">
		<Button type="submit" disabled={busy}>{m.action_save()}</Button>
		{#if existing}
			<Button variant="danger" onclick={remove} disabled={busy}>{m.vehicle_plate_remove()}</Button>
		{/if}
	</div>
</form>
