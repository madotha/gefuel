<script lang="ts">
	import { api, type KeyKind, type NewAccessKey, type Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { copyText } from '#lib/prices/copy.ts';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import Reauthenticate from '#lib/sso/Reauthenticate.svelte';
	import {
		Button,
		Cell,
		ListGroup,
		Notice,
		SegmentedControl,
		SelectField,
		SwitchRow,
		TextField
	} from '#lib/ui/index.ts';
	import { homepageEntry, KEY_VARIABLE } from './homepage.ts';

	/** Inside the sheet: what the new key may read, and then the key itself, shown this once. */
	interface Props {
		vehicles: Vehicle[];
		onmade: () => void;
		onclose: () => void;
	}
	let { vehicles, onmade, onclose }: Props = $props();

	const ALL = 'all';
	// One in use before one in the archive.
	const first = (list: Vehicle[]) => (list.find(({ archived }) => !archived) ?? list[0])?.id ?? '';

	// svelte-ignore state_referenced_locally
	const none = vehicles.length === 0;
	let name = $state('');
	let kind = $state<KeyKind>(none ? 'read' : 'widget');
	// svelte-ignore state_referenced_locally
	let vehicle = $state(first(vehicles));
	/** For a key that reads everything. */
	let reach = $state(ALL);
	let due = $state(false);
	let days = $state('365');
	/** In memory only, while the sheet is open: the server keeps just a hash. */
	let made = $state.raw<NewAccessKey | null>(null);
	let copied = $state<'key' | 'entry' | null>(null);
	let refused = $state(false);

	const action = new ServerAction((failure) =>
		failure.kind === 'network' ? m.program_offline() : false
	);

	const options = $derived(vehicles.map(({ id, name }) => ({ value: id, label: name })));
	// Not on this very machine: what goes to localhost leaves it for nobody to read.
	const unsafe = typeof isSecureContext !== 'undefined' && !isSecureContext;
	const entry = $derived(
		made?.info.kind === 'widget'
			? homepageEntry(
					location.origin,
					{
						days: m.program_label_days(),
						litres: m.program_label_litres(),
						paid: m.program_label_paid(),
						consumption: m.program_label_consumption(),
						due: m.program_label_due()
					},
					vehicles.find(({ id }) => id === made?.info.vehicle_id)?.currency ?? '',
					made.info.show_due
				)
			: null
	);

	const create = () =>
		action.run(async () => {
			const widget = kind === 'widget';
			made = await api.createAccessKey({
				name,
				kind,
				vehicle_id: widget ? vehicle : reach === ALL ? null : reach,
				show_due: widget && due,
				valid_days: Number(days)
			});
			onmade();
		});

	async function copy(what: 'key' | 'entry', text: string) {
		const done = await copyText(text);
		copied = done ? what : null;
		refused = !done;
	}
</script>

{#if action.retry}
	<Reauthenticate returnTo="settings" ondone={action.retry} oncancel={action.reset} />
{:else if made}
	{const key = $derived(made.key)}
	<p>{m.program_made_text()}</p>
	<output class="key" aria-label={m.program_key()}>{key}</output>
	<Button size="large" onclick={() => copy('key', key)}>
		{copied === 'key' ? m.program_copied() : m.program_copy()}
	</Button>
	{#if entry}
		<h3>{m.program_homepage()}</h3>
		<p class="small">{m.program_homepage_text({ variable: KEY_VARIABLE })}</p>
		<!-- It scrolls sideways, also with the keyboard. -->
		<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
		<pre tabindex="0" role="region" aria-label={m.program_homepage()}>{entry}</pre>
		<Button variant="tinted" size="large" onclick={() => copy('entry', entry)}>
			{copied === 'entry' ? m.program_copied() : m.program_copy_entry()}
		</Button>
	{:else}
		<p class="small">{m.program_read_text()}</p>
	{/if}
	{#if refused}<Notice>{m.program_copy_refused()}</Notice>{/if}
	<Button variant="tinted" size="large" onclick={onclose}>{m.program_done()}</Button>
{:else}
	<form
		onsubmit={(event) => {
			event.preventDefault();
			void create();
		}}
	>
		<ListGroup footer={kind === 'widget' ? m.program_widget_hint() : m.program_read_hint()}>
			<Cell>
				<TextField
					label={m.program_name()}
					hint={m.program_name_hint()}
					bind:value={name}
					maxlength={60}
					autocomplete="off"
					required
				/>
			</Cell>
			{#if !none}
				<Cell>
					<SegmentedControl
						label={m.program_kind()}
						options={[
							{ value: 'widget', label: m.program_kind_widget() },
							{ value: 'read', label: m.program_kind_read() }
						]}
						bind:value={() => kind, (value) => (kind = value as KeyKind)}
					/>
				</Cell>
				<Cell>
					{#if kind === 'widget'}
						<SelectField label={m.program_vehicle()} {options} bind:value={vehicle} />
					{:else}
						<SelectField
							label={m.program_vehicle()}
							options={[{ value: ALL, label: m.program_all_vehicles() }, ...options]}
							bind:value={reach}
						/>
					{/if}
				</Cell>
			{/if}
			<Cell>
				<SegmentedControl
					label={m.program_valid()}
					options={[
						{ value: '90', label: m.program_days() },
						{ value: '365', label: m.program_year() }
					]}
					bind:value={days}
				/>
			</Cell>
		</ListGroup>
		{#if kind === 'widget'}
			<ListGroup>
				<Cell>
					<SwitchRow label={m.program_due()} hint={m.program_due_hint()} bind:checked={due} />
				</Cell>
			</ListGroup>
		{/if}
		{#if unsafe}<Notice tone="info">{m.program_unsafe()}</Notice>{/if}
		{#if action.message}<Notice>{action.message}</Notice>{/if}
		<Button type="submit" size="large" disabled={action.busy}>{m.program_create()}</Button>
	</form>
{/if}

<style>
	.key {
		display: block;
		padding: var(--space-3);
		border-radius: var(--radius-control);
		background: var(--tint);
		font-family: ui-monospace, monospace;
		font-size: var(--text-footnote);
		overflow-wrap: anywhere;
		user-select: all;
	}
	h3 {
		margin-top: var(--space-4);
		font-size: var(--text-body);
		font-weight: 700;
	}
	.small {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	pre {
		max-width: 100%;
		margin: 0;
		padding: var(--space-3);
		border-radius: var(--radius-control);
		background: var(--tint);
		font-family: ui-monospace, monospace;
		font-size: var(--text-caption);
		overflow-x: auto;
	}
</style>
