<script lang="ts">
	import { Icon, PlateBadge, type IconName, type PlateSummary } from '#lib/ui/index.ts';

	interface Props {
		/** The kind of vehicle. */
		icon: IconName;
		/** Fuel type, whose vehicle, default. */
		detail: string;
		plate?: PlateSummary;
		/** The role on a shared vehicle. */
		badge?: string;
	}

	let { icon, detail, plate, badge }: Props = $props();
</script>

<!-- The page's title is the vehicle's name. A photo, which comes later, is added on this page and never replaces the icon. -->
<div class="hero">
	<Icon name={icon} size={72} />
	{#if plate}<PlateBadge {...plate} large onHero />{/if}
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
