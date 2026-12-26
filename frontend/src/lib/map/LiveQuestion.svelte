<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Button } from '#lib/ui/index.ts';

	/** Before the first live picture on this device: who learns what. */
	interface Props {
		onagree: () => void;
		onlist: () => void;
	}

	let { onagree, onlist }: Props = $props();
</script>

<div class="live">
	<h3>{m.map_live_title()}</h3>
	<p>{m.map_live_text()}</p>
	<div class="buttons">
		<Button onclick={onagree}>{m.map_live_yes()}</Button>
		<Button variant="tinted" onclick={onlist}>{m.map_live_no()}</Button>
	</div>
</div>

<style>
	.live {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		max-width: 32rem;
		margin: var(--space-4) auto;
	}
	h3 {
		min-width: 0;
		margin: 0;
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
		overflow-wrap: anywhere;
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	.buttons > :global(button) {
		flex: 1 1 9rem;
	}
</style>
