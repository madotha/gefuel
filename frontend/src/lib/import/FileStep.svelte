<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, desktop, Icon, ListGroup, Notice } from '#lib/ui/index.ts';

	/** Step 1: the file is chosen here and read on the device. */
	interface Props {
		reading: boolean;
		message: string;
		/** The file that is open already, after a way back. */
		opened: string | null;
		onpick: (file: File) => void;
		oncontinue: () => void;
	}

	let { reading, message, opened, onpick, oncontinue }: Props = $props();

	let input: HTMLInputElement;

	function chosen() {
		const file = input.files?.[0];
		// The same file again, after it was corrected, has to be a change as well.
		input.value = '';
		if (file) onpick(file);
	}
</script>

<!-- XLS and Numbers can be chosen, too: then the page can say what to do with them. -->
<input
	bind:this={input}
	type="file"
	accept=".csv,.tsv,.txt,.xlsx,.xlsm,.ods,.xls,.numbers"
	hidden
	onchange={chosen}
/>
<div class="card choose">
	<span class="icon"><Icon name="upload" size={28} /></span>
	<div>
		<h2>{opened ?? m.import_file_title()}</h2>
		<p>{m.import_file_hint()}</p>
	</div>
	{#if opened}
		<Button size="large" disabled={reading} onclick={oncontinue}>{m.action_continue()}</Button>
	{/if}
	<Button
		size="large"
		variant={opened ? 'outline' : 'filled'}
		disabled={reading}
		onclick={() => input.click()}
	>
		{reading ? m.import_file_reading() : opened ? m.import_file_other() : m.import_file_choose()}
	</Button>
</div>
<p class="visually-hidden" role="status">{reading ? m.import_file_reading() : ''}</p>
{#if message}<Notice>{message}</Notice>{/if}
<ListGroup>
	<Cell icon="lock" label={m.import_local_title()} hint={m.import_local_text()} />
	<Cell icon="search" label={m.import_first_title()} hint={m.import_first_text()} />
	<Cell icon="vehicle" label={m.import_sheets_title()} hint={m.import_sheets_text()} />
</ListGroup>
{#if !desktop.current}<Notice tone="info">{m.import_desktop_hint()}</Notice>{/if}

<style>
	.choose {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--space-3);
		padding: var(--space-5) var(--space-4);
		text-align: center;
	}
	h2 {
		font-size: var(--text-heading);
		overflow-wrap: anywhere;
	}
	p {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.icon {
		display: flex;
		color: var(--accent-text);
	}
	@media (min-width: 1100px) {
		.choose > :global(button) {
			max-width: 20rem;
		}
	}
</style>
