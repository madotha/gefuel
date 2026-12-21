<script lang="ts">
	import { Icon } from '#lib/ui/index.ts';

	interface Props {
		/** Fuel type, whose car, default. */
		detail: string;
		/** The role on a shared car. */
		badge?: string;
	}

	let { detail, badge }: Props = $props();
</script>

<!-- The place of the car's photo, which comes later. The page's title is the car's name. -->
<div class="hero">
	<Icon name="car" size={72} weight={1.5} />
	<p>{detail}</p>
	{#if badge}<p class="badge">{badge}</p>{/if}
</div>

<style>
	div {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-5);
		text-align: center;
	}
	p {
		max-width: 100%;
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.badge {
		padding: 0.1875rem 0.75rem;
		border: 1px solid var(--on-hero-secondary);
		border-radius: var(--radius-pill);
		font-size: var(--text-footnote);
		font-weight: 700;
	}
</style>
