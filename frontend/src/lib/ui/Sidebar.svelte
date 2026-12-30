<script lang="ts" module>
	import type { VehicleChoice } from './VehicleSheet.svelte';

	/** A vehicle with a short second line: fuel type, then the role, "default" or "your vehicle". */
	export type SidebarVehicle = Pick<VehicleChoice, 'id' | 'name' | 'icon' | 'detail' | 'plate'>;
</script>

<script lang="ts">
	import type { Snippet } from 'svelte';
	import { follow } from '#lib/motion/index.ts';
	import Divider from './Divider.svelte';
	import Icon from './Icon.svelte';
	import IconSlot from './IconSlot.svelte';
	import Logo from './Logo.svelte';
	import PlateBadge from './PlateBadge.svelte';
	import { sidebar } from './sidebar.svelte.ts';
	import { RAIL } from './sidebar.ts';
	import type { Tab } from './TabBar.svelte';

	interface Props {
		/** Accessible name of the navigation. */
		label: string;
		appName: string;
		/** Beside the app's name, below it on the rail. */
		bell?: Snippet;
		tabs: Tab[];
		/** Every vehicle the user sees: the list is the switcher. */
		vehicles: SidebarVehicle[];
		activeId: string | null;
		/** A choice is on its way to the server. */
		busy?: boolean;
		onpick: (id: string) => void;
		texts: { vehicles: string; addVehicle: string; fold: string; unfold: string; edge: string };
		/** A resolved address. */
		addVehicleHref: string;
		/** The button for a new stop; without `href` it is dimmed and does nothing (no vehicle). */
		add: { label: string; href: string | null };
		/** A second, quiet button below it, for something else than a stop. `spoken`: its whole name. */
		addMore?: { label: string; spoken: string; href: string };
	}

	let {
		label,
		appName,
		bell,
		tabs,
		vehicles,
		activeId,
		busy = false,
		onpick,
		texts,
		addVehicleHref,
		add,
		addMore
	}: Props = $props();

	const id = $props.id();
	const rail = $derived(sidebar.folded);

	/** The name of the icon under the pointer or the focus, on the rail only. For the eyes: screen readers read the name itself. */
	let tip = $state.raw<{ text: string; top: number } | null>(null);

	function showTip(event: Event) {
		const target = (event.target as HTMLElement).closest<HTMLElement>('[data-tip]');
		if (!rail || !target || (event.type === 'focusin' && !target.matches(':focus-visible'))) return;
		const box = target.getBoundingClientRect();
		tip = { text: target.dataset.tip ?? '', top: box.top + box.height / 2 };
	}
	const hideTip = () => (tip = null);

	let marker: HTMLElement;
	let glideTo: ReturnType<typeof follow>;
	$effect(() => {
		void tabs.map(({ current }) => current);
		glideTo ??= follow(marker);
		glideTo(marker.parentElement?.querySelector('[aria-current]') ?? null);
	});
</script>

<svelte:window onkeydown={(event) => event.key === 'Escape' && hideTip()} />

<nav
	class={['glass', { rail }]}
	aria-label={label}
	onpointerover={showTip}
	onpointerout={hideTip}
	onfocusin={showTip}
	onfocusout={hideTip}
>
	<div class="items">
		<div class="brand">
			<Logo size={32} /><span class="wide">{appName}</span>
			{#if bell}<div class="bell">{@render bell()}</div>{/if}
		</div>

		<!-- eslint-disable svelte/no-navigation-without-resolve -- the caller resolves them -->
		<div class="places">
			<span class="marker" bind:this={marker}></span>
			{#each tabs as item (item.href)}
				<a class="place" href={item.href} aria-current={item.current} data-tip={item.label}>
					<Icon name={item.icon} weight={2.1} />
					<span class="label">{item.label}</span>
				</a>
			{/each}
		</div>

		<div class="head">
			<p class="title" id="{id}-vehicles">{texts.vehicles}</p>
			<a class="plus" href={addVehicleHref} aria-label={texts.addVehicle}>
				<Icon name="plus" size={20} weight={2.4} />
			</a>
		</div>
		<div class="vehicles" role="group" aria-labelledby="{id}-vehicles">
			{#each vehicles as vehicle (vehicle.id)}
				<button
					type="button"
					class={['vehicle', { hero: vehicle.id === activeId }]}
					aria-pressed={vehicle.id === activeId}
					aria-disabled={busy}
					data-tip="{vehicle.name} · {vehicle.detail}"
					onclick={() => {
						if (!busy) onpick(vehicle.id);
					}}
				>
					<IconSlot name={vehicle.icon} onHero={vehicle.id === activeId} />
					<span class="text">
						<span class="name">{vehicle.name}</span>
						<span class="detail">{vehicle.detail}</span>
						{#if vehicle.id === activeId && vehicle.plate}
							<span class="plate"><PlateBadge {...vehicle.plate} onHero /></span>
						{/if}
					</span>
					{#if vehicle.id === activeId}<span class="check">
							<Icon name="check" size={18} weight={3} />
						</span>{/if}
				</button>
			{/each}
		</div>

		{#if add.href === null}
			<!-- A disabled link: no address, still announced with its name and state. -->
			<a class="add" role="link" aria-disabled="true" aria-label={add.label} data-tip={add.label}>
				{@render addContent()}
			</a>
		{:else}
			<a class="add" href={add.href} aria-label={add.label} data-tip={add.label}>
				{@render addContent()}
			</a>
		{/if}
		{#if addMore}
			<a class="more" href={addMore.href} aria-label={addMore.spoken} data-tip={addMore.spoken}>
				<Icon name="plus" size={18} weight={2.6} />
				<span class="more-label" aria-hidden="true">{addMore.label}</span>
			</a>
		{/if}
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
		<button
			type="button"
			class="fold"
			data-tip={rail ? texts.unfold : texts.fold}
			onclick={() => {
				hideTip();
				sidebar.toggle();
			}}
		>
			<Icon name="panel" size={20} weight={2.1} />
			<span class="label">{rail ? texts.unfold : texts.fold}</span>
		</button>
	</div>
	<div class="edge">
		<Divider
			label={texts.edge}
			value={sidebar.width}
			min={RAIL}
			max={sidebar.most}
			step={16}
			onchange={(px, done) => sidebar.move(px, done)}
			onreset={() => sidebar.reset()}
			onenter={() => sidebar.toggle()}
		/>
	</div>
	{#if tip}<div class="tip" aria-hidden="true" style:top="{tip.top}px">{tip.text}</div>{/if}
</nav>

{#snippet addContent()}
	<span class="round"><Icon name="plus" size={28} weight={2.6} /></span>
	<span class="add-label" aria-hidden="true">{add.label}</span>
{/snippet}

<style>
	nav {
		position: fixed;
		inset: 0 auto 0 0;
		z-index: 12;
		width: var(--nav-width);
		border-inline-end: 1px solid var(--edge-bar);
		box-shadow: var(--shadow-topbar);
		color: var(--on-glass);
	}
	/* With very large text everything scrolls; else only the vehicles do. */
	.items {
		display: flex;
		flex-direction: column;
		height: 100%;
		padding: 1.125rem 0.875rem 0.875rem;
		overflow-y: auto;
	}
	a {
		color: inherit;
		text-decoration: none;
	}
	.brand {
		position: relative;
		display: flex;
		align-items: center;
		flex: none;
		gap: var(--space-2);
		padding: 0.125rem var(--space-2) var(--space-3);
		color: var(--accent-text);
		font-size: var(--text-title);
		font-weight: 800;
	}
	.bell {
		margin-inline-start: auto;
		font-size: var(--text-body);
	}
	.brand > span {
		min-width: 0;
		color: var(--text);
		overflow-wrap: anywhere;
	}
	.places {
		position: relative;
		isolation: isolate;
		display: flex;
		flex: none;
		flex-direction: column;
		gap: 0.125rem;
	}
	.place {
		position: relative;
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-height: var(--tap);
		padding: 0 var(--space-3);
		border-radius: var(--space-3);
		font-size: 1rem;
		font-weight: 600;
	}
	.place:hover {
		background: color-mix(in srgb, var(--tab-active) 55%, transparent);
	}
	.marker,
	.places:not(:global([data-gliding])) .place[aria-current] {
		background: var(--tab-active);
	}
	.places:global([data-gliding]) .place[aria-current] {
		background: none;
	}
	.marker {
		border-radius: var(--space-3);
	}
	.place[aria-current] {
		color: var(--accent-text);
		font-weight: 700;
	}
	.place:focus-visible,
	.plus:focus-visible {
		outline-offset: -3px;
	}
	.head {
		position: relative;
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex: none;
		padding: var(--space-2) 0 0 var(--space-3);
	}
	.title {
		font-size: var(--text-footnote);
		font-weight: 700;
		color: var(--text-secondary);
	}
	.plus {
		display: flex;
		align-items: center;
		justify-content: center;
		width: var(--tap);
		height: var(--tap);
		border-radius: var(--space-3);
		color: var(--accent-text);
	}
	/* The padding is room for the shadow and the focus ring, which the scrolling box would cut off. */
	.vehicles {
		display: flex;
		flex: 1 1 auto;
		flex-direction: column;
		gap: 0.125rem;
		min-height: 5.5rem;
		margin-inline: -0.875rem;
		padding: 0.25rem 0.875rem 1.25rem;
		overflow-y: auto;
	}
	.vehicle {
		position: relative;
		display: flex;
		align-items: center;
		flex: none;
		gap: 0.625rem;
		width: 100%;
		min-height: 3.25rem;
		padding: 0.4375rem var(--space-2);
		border: 1px solid transparent;
		border-radius: 0.875rem;
		background: transparent;
		text-align: start;
		cursor: pointer;
	}
	.vehicle:not(.hero):hover {
		background: color-mix(in srgb, var(--tab-active) 55%, transparent);
	}
	.vehicle.hero {
		align-items: flex-start;
		margin-block: 0.125rem;
		padding: 0.6875rem 0.625rem;
		background:
			radial-gradient(90% 70% at 100% 0%, var(--hero-sheen), transparent 60%),
			linear-gradient(165deg, var(--hero-from), var(--hero-to));
	}
	/* White on the accent surface, so inside it. */
	.vehicle.hero:focus-visible {
		outline-offset: -5px;
	}
	.vehicle > :global(.slot) {
		width: 2.25rem;
	}
	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
	}
	.name {
		overflow: hidden;
		font-size: 0.9375rem;
		font-weight: 600;
		line-height: 1.25;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* The chosen one has two lines for its name. */
	.hero .name {
		display: -webkit-box;
		font-weight: 700;
		white-space: normal;
		overflow-wrap: anywhere;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
	}
	.detail {
		overflow: hidden;
		font-size: var(--text-footnote);
		color: var(--text-secondary);
		text-overflow: ellipsis;
		white-space: nowrap;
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
	.check {
		display: flex;
		flex: none;
		padding-top: 0.125rem;
	}
	.add {
		position: relative;
		display: flex;
		align-items: center;
		flex: none;
		gap: var(--space-3);
		margin-top: auto;
		padding: var(--space-2) var(--space-3) var(--space-2) var(--space-2);
		border-radius: 1.375rem;
		background: var(--card);
		box-shadow: var(--shadow-card);
		font-size: 1rem;
		font-weight: 700;
	}
	.round {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: 56px;
		height: 56px;
		border: 4px solid var(--add-ring);
		border-radius: 50%;
		background: linear-gradient(180deg, var(--action-from), var(--action-to)) padding-box;
		color: var(--on-accent);
		box-shadow: var(--shadow-add);
	}
	.add-label {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.round {
		transition: transform var(--motion-touch-time) var(--motion-touch-curve);
	}
	.add:active:not([aria-disabled]) .round {
		transform: scale(var(--motion-press-round));
		transition-duration: var(--motion-press-time);
	}
	@media (prefers-reduced-motion: reduce) {
		.add:active:not([aria-disabled]) .round {
			transform: none;
			opacity: 0.7;
		}
	}
	.add[aria-disabled] {
		cursor: not-allowed;
	}
	.add[aria-disabled] .round {
		opacity: 0.45;
		box-shadow: none;
	}
	.add[aria-disabled] .add-label {
		opacity: 0.6;
	}
	.more {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		gap: var(--space-2);
		min-width: var(--tap);
		min-height: var(--tap);
		margin-top: var(--space-2);
		border-radius: var(--radius-pill);
		background: var(--tint);
		color: var(--accent-text);
		font-weight: 700;
	}
	.more:active {
		opacity: 0.7;
	}
	.fold {
		display: flex;
		align-items: center;
		flex: none;
		gap: var(--space-3);
		min-width: var(--tap);
		min-height: var(--tap);
		margin-top: var(--space-1);
		padding: 0 var(--space-3);
		border: 0;
		border-radius: var(--space-3);
		background: none;
		color: var(--text-secondary);
		font-size: var(--text-footnote);
		font-weight: 600;
		text-align: start;
		cursor: pointer;
	}
	.fold:hover {
		background: color-mix(in srgb, var(--tab-active) 55%, transparent);
	}
	.fold:focus-visible {
		outline-offset: -3px;
	}
	/* Mostly beside it: inside it would lie over the bar for scrolling. */
	.edge {
		--divider-at: 5px;
		position: absolute;
		inset-block: 0;
		inset-inline-end: 6px;
	}
	.tip {
		position: absolute;
		left: calc(100% + 0.5rem);
		width: max-content;
		max-width: 20rem;
		padding: 0.375rem 0.75rem;
		border: 1px solid var(--separator);
		border-radius: var(--radius-control);
		background: var(--surface);
		color: var(--text);
		box-shadow: var(--shadow-sheet);
		font-size: 0.875rem;
		font-weight: 600;
		pointer-events: none;
		transform: translateY(-50%);
	}

	/* The rail: icons only. The names stay for screen readers. */
	nav.rail {
		.items {
			align-items: center;
			padding: var(--space-4) 0.625rem var(--space-3);
		}
		.brand {
			flex-direction: column;
			padding: 0.125rem 0 0.625rem;
		}
		.bell {
			margin: 0;
		}
		.wide,
		.label,
		.title,
		.text,
		.add-label,
		.more-label {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
			white-space: nowrap;
		}
		.place {
			justify-content: center;
			width: 3rem;
			padding: 0;
		}
		.head {
			padding: var(--space-2) 0 0;
		}
		.fold {
			justify-content: center;
			padding: 0;
		}
		.vehicles {
			align-items: center;
			gap: var(--space-1);
			margin-inline: -0.625rem;
			padding-inline: 0.625rem;
		}
		.vehicle {
			width: auto;
			min-height: 0;
			padding: 0.25rem;
		}
		.vehicle.hero {
			padding: 0.375rem;
		}
		.check {
			position: absolute;
			top: -5px;
			right: -5px;
			align-items: center;
			justify-content: center;
			width: 1.25rem;
			height: 1.25rem;
			padding: 0;
			border-radius: 50%;
			background: var(--surface);
			color: var(--accent-text);
			box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
		}
		.check :global(svg) {
			width: 0.8125rem;
			height: 0.8125rem;
		}
		.add {
			padding: 0;
			border-radius: 50%;
			background: none;
			box-shadow: none;
		}
	}
</style>
