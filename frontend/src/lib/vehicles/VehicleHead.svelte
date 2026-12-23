<script lang="ts">
	import type { Snippet } from 'svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { Icon, PlateBadge, type IconName, type PlateSummary } from '#lib/ui/index.ts';

	interface Props {
		/** The kind of vehicle. */
		icon: IconName;
		/** Fuel type, whose vehicle, default. */
		detail: string;
		plate?: PlateSummary;
		/** The role on a shared vehicle. */
		badge?: string;
		/** The desktop's wide card: with the name as the page's title, every plate and the action. */
		wide?: { name: string; plates: string[]; action?: Snippet };
	}

	let { icon, detail, plate, badge, wide }: Props = $props();
</script>

<!-- The page's title is the vehicle's name. A photo, which comes later, is added on this page and never replaces the icon. -->
{#if wide}
	<div class="hero wide">
		<span class="slot"><Icon name={icon} size={52} /></span>
		<div class="text">
			<h1>{wide.name}</h1>
			<p>{detail}</p>
			{#if wide.plates.length > 0}
				<div class="plates">
					{#each wide.plates as text, index (index)}
						<PlateBadge plate={text} label={m.vehicle_plate_spoken({ plate: text })} large onHero />
					{/each}
				</div>
			{/if}
		</div>
		{#if badge}<p class="badge">{badge}</p>{/if}
		{@render wide.action?.()}
	</div>
{:else}
	<div class="hero phone">
		<Icon name={icon} size={72} />
		{#if plate}<PlateBadge {...plate} large onHero />{/if}
		<p>{detail}</p>
		{#if badge}<p class="badge">{badge}</p>{/if}
	</div>
{/if}

<style>
	.phone {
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
	.wide {
		display: flex;
		align-items: center;
		gap: 1.25rem;
		margin-bottom: var(--space-4);
		padding: 1.75rem;
	}
	.slot {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: 5.25rem;
		height: 5.25rem;
		border-radius: 1.375rem;
		background: var(--hero-slot);
	}
	.text {
		flex: 1;
		min-width: 0;
	}
	h1 {
		font-size: var(--text-large-title);
		font-weight: 800;
		line-height: 1.15;
		letter-spacing: -0.02em;
		overflow-wrap: anywhere;
	}
	.wide p {
		max-width: none;
	}
	.text > p {
		color: var(--on-hero-secondary);
	}
	.plates {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		margin-top: var(--space-2);
	}
</style>
