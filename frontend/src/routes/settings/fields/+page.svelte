<script lang="ts">
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import { api, failureOf, redirectFor } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { backTo } from '#lib/nav.ts';
	import HideSwitch from '#lib/costs/HideSwitch.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import {
		fieldKeys,
		fieldOf,
		placesFor,
		placesOf,
		standardPlaces,
		type FieldKey,
		type Place,
		type Places
	} from '#lib/stops/fields.ts';
	import { Button, Cell, desktop, Icon, ListGroup, Notice, Sheet, TopBar } from '#lib/ui/index.ts';

	/**
	 * Where the fields of the form for a fuel stop stand. A choice counts at once and is saved at once; the sheet stays open
	 * until "Done".
	 */
	let { data } = $props();

	const id = $props.id();

	/** What was chosen here, until this page's account has it. */
	let ahead = $state.raw<Partial<Places>>({});
	const places = $derived({ ...placesOf(data.me), ...ahead });
	let message = $state('');
	let notice = $state('');

	// Opened from the settings or from the form for a stop, whose draft is there again.
	const back = backTo('/settings', { from: 'any', replace: true });

	// ---- The sheet: a history entry of its own, so the back gesture closes it ----

	const open = $derived(page.state.field !== undefined);
	/** Stays while the sheet leaves. */
	let field = $state<FieldKey>('trip_a');
	let row = $state<HTMLElement | null>(null);
	let closing = false;

	$effect(() => {
		const key = fieldKeys.find((known) => known === page.state.field);
		if (key) field = key;
	});

	function show(key: FieldKey, button: HTMLElement) {
		row = button;
		message = notice = '';
		closing = false;
		pushState('', { ...page.state, field: key });
	}

	function close() {
		// Escape and a tap at the same time must not go back twice.
		if (!open || closing) return;
		closing = true;
		history.back();
	}

	// ---- Saving: one after the other, so the last choice is the one that stays ----

	let queue = Promise.resolve();
	let waiting = $state(0);
	/** Something could not be saved: what the account has counts again. */
	let failed = false;

	function save(change: Partial<Places>, send: () => Promise<unknown>, done = '') {
		ahead = { ...ahead, ...change };
		message = notice = '';
		waiting += 1;
		queue = queue.then(async () => {
			try {
				await send();
				if (waiting === 1) await refreshAll();
				// The sheet closed meanwhile may have cut that short: then `ahead` goes on counting (the effect below).
				notice = done;
			} catch (caught) {
				failed = true;
				const failure = failureOf(caught);
				const target = redirectFor(failure);
				if (target) await goto(resolve(target), { invalidateAll: true });
				else {
					message = failureMessage(failure);
					// What was saved before it, in the same go, is not in this page's data yet.
					await refreshAll();
				}
			} finally {
				waiting -= 1;
				if (waiting === 0 && failed) {
					failed = false;
					ahead = {};
				}
			}
		});
	}
	$effect(() => {
		const has = placesOf(data.me);
		if (
			waiting === 0 &&
			fieldKeys.some((key) => key in ahead) &&
			fieldKeys.every((key) => (ahead[key] ?? has[key]) === has[key])
		)
			ahead = {};
	});

	const choose = (key: FieldKey, place: Place) =>
		save({ [key]: place }, () => api.setStopFields({ [key]: place }));

	const reset = () => save(standardPlaces(), () => api.setStopFields(null), m.fields_reset_done());

	const names: Record<Place, { name: () => string; short: () => string; hint: () => string }> = {
		form: {
			name: m.fields_place_form,
			short: m.fields_place_form,
			hint: m.fields_place_form_hint
		},
		more: {
			name: m.fields_place_more,
			short: m.fields_place_more_short,
			hint: m.fields_place_more_hint
		},
		hidden: {
			name: m.fields_place_hidden,
			short: m.fields_place_hidden,
			hint: m.fields_place_hidden_hint
		}
	};
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.fields_title()} onback={back} backLabel={m.action_back()} section />
		<p class="intro">{m.fields_intro()}</p>
		<ListGroup>
			<Cell icon="lock" label={m.fields_fixed()} hint={m.fields_fixed_place()} />
		</ListGroup>
		<ListGroup>
			{#each fieldKeys as key (key)}
				<Cell
					label={fieldOf(key).name()}
					value={names[places[key]].short()}
					popup
					onclick={(event) => show(key, event.currentTarget)}
				/>
			{/each}
		</ListGroup>
		{#if message && !open}<Notice>{message}</Notice>{/if}
		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		<Button variant="tinted" size="large" onclick={reset}>{m.fields_reset()}</Button>
		<!-- On the phone it stands in the settings, right below the way to this page. -->
		{#if desktop.current}<HideSwitch me={data.me} />{/if}
	</main>

	<Sheet
		{open}
		title={fieldOf(field).name()}
		closeLabel={m.action_close()}
		onclose={close}
		returnFocus={row}
	>
		<fieldset>
			<legend>{m.fields_where()}</legend>
			<div class="places">
				{#each placesFor(field) as place (place)}
					<label>
						<input
							type="radio"
							name="{id}-place"
							value={place}
							checked={places[field] === place}
							onchange={() => choose(field, place)}
						/>
						<span class="text">
							<span class="name">{names[place].name()}</span>
							<span class="hint">{names[place].hint()}</span>
						</span>
						<span class="check"><Icon name="check" size={24} weight={3} /></span>
					</label>
				{/each}
			</div>
		</fieldset>
		{#if fieldOf(field).stays}<p class="why">{fieldOf(field).stays?.()}</p>{/if}
		{#if message}<Notice>{message}</Notice>{/if}
		<Button size="large" onclick={close}>{m.fields_done()}</Button>
	</Sheet>
{/if}

<style>
	.intro {
		padding-inline: var(--space-1);
		color: var(--text-secondary);
	}
	fieldset {
		min-width: 0;
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		margin-bottom: var(--space-2);
		padding: 0;
	}
	.places {
		border-radius: var(--radius);
		background: var(--card-sheet);
		overflow: hidden;
	}
	label {
		position: relative;
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-height: 3.5rem;
		padding: var(--space-2) var(--space-4);
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	label + label::before {
		content: '';
		position: absolute;
		top: 0;
		inset-inline: var(--space-4) 0;
		border-top: 0.5px solid var(--separator);
	}
	label:has(input:checked) {
		background: var(--tint);
	}
	label:has(input:focus-visible) {
		outline: 3px solid var(--focus);
		outline-offset: -3px;
		border-radius: var(--radius);
	}
	input {
		position: absolute;
		inset: 0;
		margin: 0;
		opacity: 0;
		cursor: pointer;
	}
	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.name {
		font-weight: 600;
	}
	.hint,
	.why {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.check {
		display: flex;
		color: var(--accent-text);
		visibility: hidden;
	}
	label:has(input:checked) .check {
		visibility: visible;
	}
</style>
