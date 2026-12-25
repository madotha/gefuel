<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';

	/** Where the person is on the way through the import. */
	let { step, file }: { step: number; file: string } = $props();

	const STEPS = 5;
</script>

<div class="head">
	<div class="bars" aria-hidden="true">
		{#each { length: STEPS }, i (i)}<i class={{ on: i < step }}></i>{/each}
	</div>
	<p>{m.import_step({ step: String(step), steps: String(STEPS), file })}</p>
</div>

<style>
	.head {
		margin-bottom: var(--space-3);
	}
	.bars {
		display: flex;
		gap: 0.375rem;
		max-width: 24rem;
	}
	i {
		flex: 1;
		height: 0.3125rem;
		border-radius: var(--radius-pill);
		background: var(--control-track);
	}
	i.on {
		background: var(--accent);
	}
	p {
		margin-top: var(--space-2);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
		overflow-wrap: anywhere;
	}
</style>
