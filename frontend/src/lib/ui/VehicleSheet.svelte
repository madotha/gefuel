<script lang="ts" module>
	import type { IconName } from './icons.ts';
	import type { PlateSummary } from './PlateBadge.svelte';

	export interface VehicleChoice {
		id: string;
		name: string;
		/** The kind of vehicle. */
		icon: IconName;
		/** Second line: fuel type, whose vehicle, default. */
		detail: string;
		/** Its first plate; a vehicle without one has no such line. */
		plate?: PlateSummary;
		/** The role on a shared vehicle. */
		badge?: string;
	}
</script>

<script lang="ts">
	import Icon from './Icon.svelte';
	import IconSlot from './IconSlot.svelte';
	import Notice from './Notice.svelte';
	import PlateBadge from './PlateBadge.svelte';
	import Sheet from './Sheet.svelte';
	import StatusPill from './StatusPill.svelte';

	interface Props {
		open: boolean;
		vehicles: VehicleChoice[];
		activeId: string | null;
		busy?: boolean;
		error?: string;
		texts: { title: string; close: string; none: string; add: string; manage: string };
		/** Resolved addresses. */
		addHref: string;
		/** Left out without any vehicle, also an archived one. */
		manageHref?: string;
		onpick: (id: string) => void;
		/** A plain click on one of the links: the caller closes the sheet, then goes there. */
		onlink: (event: MouseEvent, href: string) => void;
		onclose: () => void;
		returnFocus?: HTMLElement | null;
	}

	let {
		open,
		vehicles,
		activeId,
		busy = false,
		error = '',
		texts,
		addHref,
		manageHref,
		onpick,
		onlink,
		onclose,
		returnFocus = null
	}: Props = $props();
</script>

<Sheet {open} title={texts.title} closeLabel={texts.close} {onclose} {returnFocus}>
	{#if error}<Notice>{error}</Notice>{/if}
	{#each vehicles as vehicle (vehicle.id)}
		<button
			type="button"
			class={['row', 'vehicle', vehicle.id === activeId ? 'hero' : 'card']}
			aria-pressed={vehicle.id === activeId}
			aria-disabled={busy}
			onclick={() => {
				if (!busy) onpick(vehicle.id);
			}}
		>
			<IconSlot name={vehicle.icon} onHero={vehicle.id === activeId} />
			<span class="text">
				<span class="name">{vehicle.name}</span>
				<span class="detail">{vehicle.detail}</span>
				{#if vehicle.plate}
					<span class="plate">
						<PlateBadge {...vehicle.plate} onHero={vehicle.id === activeId} />
					</span>
				{/if}
			</span>
			{#if vehicle.id === activeId}
				<Icon name="check" size={26} weight={3} />
			{:else if vehicle.badge}
				<StatusPill kind="value">{vehicle.badge}</StatusPill>
			{/if}
		</button>
	{:else}
		{#if !error}<p class="none">{texts.none}</p>{/if}
	{/each}
	<!-- eslint-disable svelte/no-navigation-without-resolve -- the caller resolves them -->
	<a class="row card add" href={addHref} onclick={(event) => onlink(event, addHref)}>
		<Icon name="plus" weight={2.4} />
		<span>{texts.add}</span>
	</a>
	{#if manageHref !== undefined}
		<a class="manage" href={manageHref} onclick={(event) => onlink(event, manageHref)}>
			{texts.manage}
		</a>
	{/if}
	<!-- eslint-enable svelte/no-navigation-without-resolve -->
</Sheet>

<style>
	.row {
		display: flex;
		align-items: center;
		gap: 0.875rem;
		width: 100%;
		min-height: 3.5rem;
		padding: var(--space-3) 1.125rem;
		text-align: start;
		text-decoration: none;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.vehicle {
		gap: var(--space-3);
		min-height: 4.5rem;
		padding: 0.625rem var(--space-4);
	}
	.card {
		border: 0;
		background: var(--card-sheet);
		color: var(--text);
	}
	.hero {
		border-radius: var(--radius);
	}
	/* White on the accent surface, so inside it. */
	.hero:focus-visible {
		outline-offset: -6px;
	}
	.text {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.name {
		font-weight: 700;
	}
	.detail {
		font-size: 0.875rem;
		font-weight: 500;
		color: var(--text-secondary);
	}
	.hero .detail {
		color: var(--on-hero-secondary);
		font-weight: 600;
	}
	.plate {
		display: flex;
		min-width: 0;
		margin-top: 0.3125rem;
	}
	.none {
		color: var(--text);
	}
	.add {
		color: var(--accent-text);
		font-weight: 600;
	}
	.manage {
		display: flex;
		align-items: center;
		justify-content: center;
		min-height: var(--tap);
		color: var(--accent-text-glass);
		font-weight: 600;
		text-align: center;
		text-decoration: none;
	}
</style>
