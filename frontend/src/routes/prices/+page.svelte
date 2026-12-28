<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { backTo } from '#lib/nav.ts';
	import { m } from '#lib/paraglide/messages.js';
	import LookingStrip from '#lib/vehicles/LookingStrip.svelte';
	import { activeVehicle } from '#lib/vehicles/vehicles.ts';
	import { countryNow, priceCountry } from '#lib/prices/choice.svelte.ts';
	import { copyText } from '#lib/prices/copy.ts';
	import { pricesEnabled } from '#lib/prices/enabled.ts';
	import {
		countries,
		hostOf,
		servicesOf,
		type Country,
		type Service
	} from '#lib/prices/services.ts';
	import {
		checkedText,
		countText,
		countryName,
		kindName,
		noteOf,
		operatorName,
		serviceName,
		servicesLine
	} from '#lib/prices/texts.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { Cell, Icon, ListGroup, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	// Also from a station: its country is chosen then.
	const back = backTo('/more', { from: ['/stations'] });

	// Switched off: nothing to see here, the way back is "More".
	$effect(() => {
		if (data.me && !pricesEnabled(data.me)) void goto(resolve('/more'), { replaceState: true });
	});

	const vehicle = $derived(activeVehicle(data.vehicles, data.me?.default_vehicle_id));
	const guess = $derived(countryNow(vehicle?.currency));
	const top = $derived(guess?.country ?? null);
	const others = $derived(countries.filter((country) => country !== top));
	const shown = $derived(top === null ? [] : servicesOf(top));

	const reason = $derived.by(() => {
		switch (guess?.reason) {
			case 'chosen':
				return m.prices_why_chosen();
			case 'currency':
				return m.prices_why_currency({ currency: vehicle?.currency ?? '' });
			case 'language':
				return m.prices_why_language();
			case 'time-zone':
				return m.prices_why_time_zone();
			default:
				return m.prices_pick_text();
		}
	});

	function choose(country: Country) {
		priceCountry.choose(country);
		// The new country stands on top: show it.
		window.scrollTo({ top: 0 });
	}

	async function copy(service: Service) {
		const ok = await copyText(service.url);
		toast.show({ text: ok ? m.prices_copied() : m.prices_copy_failed() });
	}
</script>

{#if data.me && pricesEnabled(data.me)}
	<main class="page">
		<TopBar title={m.prices_title()} onback={back} backLabel={m.more_title()} section />
		<LookingStrip {vehicle} />

		<div class="columns">
			<div class="stack">
				<section class="hero box" aria-labelledby="top-country">
					<p class="top">
						<span class="title">
							<Icon name="pin" size={16} weight={2.3} />{m.prices_check_in()}
						</span>
						{#if top !== null}<span class="count">{countText(shown.length)}</span>{/if}
					</p>
					<h2 id="top-country">{top === null ? m.prices_pick_title() : countryName(top)}</h2>
					<p class="why">{reason}</p>
				</section>

				{#if top !== null}
					{#if shown.length > 0}
						<ul class="card services">
							{#each shown as service (service.id)}
								<li>
									{#if service.link}
										<!-- eslint-disable svelte/no-navigation-without-resolve -- an address of the provider, not of the app -->
										<a class="service" href={service.url} target="_blank" rel="noopener noreferrer">
											{@render details(service)}
											<span class="visually-hidden">{m.prices_opens()}</span>
											<span class="out"><Icon name="external" size={22} weight={2.4} /></span>
										</a>
										<!-- eslint-enable svelte/no-navigation-without-resolve -->
									{:else}
										<div class="service">
											{@render details(service)}
											<button type="button" class="copy" onclick={() => copy(service)}>
												<Icon name="copy" size={20} weight={2.3} />
												<span class="visually-hidden">{m.prices_copy()}</span>
											</button>
										</div>
									{/if}
								</li>
							{/each}
						</ul>
					{:else}
						<p class="card none">{m.prices_none()}</p>
					{/if}

					<p class="fine">
						<Icon name="lock" size={16} weight={2.2} />
						<span>{m.prices_privacy()}</span>
					</p>
					<p class="fine plain">{m.prices_independent()}</p>
				{/if}
			</div>

			<ListGroup header={m.prices_others()} footer={m.prices_others_hint()}>
				{#each others as country (country)}
					<Cell
						label={countryName(country)}
						hint={servicesLine(country)}
						onclick={() => choose(country)}
					/>
				{/each}
			</ListGroup>
		</div>
	</main>
{/if}

{#snippet details(service: Service)}
	<span class="text">
		<span class="name">
			<span class="name-text">{serviceName(service)}</span>
			<span
				class={[
					'kind',
					service.kind === 'official' || service.kind === 'list' ? 'strong' : 'plain-kind'
				]}
			>
				{kindName(service.kind)}
			</span>
		</span>
		<span class="small">{operatorName(service)}</span>
		<span class="small">{noteOf(service)}</span>
		{#if !service.link}
			<span class="small">{m.prices_no_link()}</span>
			<span class="small address">{hostOf(service.url)}</span>
		{/if}
		<span class="small meta">
			{service.link ? `${hostOf(service.url)} · ` : ''}{checkedText(service)}
		</span>
	</span>
{/snippet}

<style>
	.box {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		padding: var(--space-4) 1.125rem;
	}
	.box p,
	.box h2 {
		margin: 0;
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
		color: var(--on-hero-secondary);
		font-size: var(--text-callout);
		font-weight: 700;
	}
	.title {
		display: flex;
		align-items: center;
		gap: 0.375rem;
	}
	.count {
		color: var(--on-hero);
	}
	h2 {
		font-family: var(--font-number);
		font-size: 2.125rem;
		font-weight: 800;
		line-height: 1.15;
		letter-spacing: -0.02em;
		overflow-wrap: anywhere;
	}
	.why {
		color: var(--on-hero-secondary);
		font-size: var(--text-callout);
		font-weight: 600;
	}
	.services {
		margin: 0;
		padding: 0;
		list-style: none;
		overflow: hidden;
	}
	.services li + li {
		border-top: 0.5px solid var(--separator);
	}
	.service {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-3) var(--space-4);
		color: var(--text);
		text-decoration: none;
	}
	a.service:active {
		background: var(--tint);
	}
	a.service:focus-visible {
		outline-offset: -3px;
		border-radius: var(--radius);
	}
	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}
	.name {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-1) var(--space-2);
	}
	.name-text {
		font-size: var(--text-body);
		font-weight: 700;
		overflow-wrap: anywhere;
	}
	.kind {
		padding: 0.125rem 0.5625rem;
		border: 1.5px solid transparent;
		border-radius: var(--radius-pill);
		font-size: var(--text-caption);
		font-weight: 700;
	}
	.strong {
		background: var(--tint);
		color: var(--accent-text);
	}
	.plain-kind {
		border-color: var(--outline);
		color: var(--text-secondary);
	}
	.small {
		color: var(--text-secondary);
		font-size: var(--text-callout);
		overflow-wrap: anywhere;
	}
	.meta {
		font-size: var(--text-footnote);
		font-variant-numeric: tabular-nums;
	}
	.address {
		color: var(--text);
		font-weight: 600;
		user-select: all;
	}
	.out {
		display: flex;
		color: var(--accent-text);
	}
	.copy {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: var(--tap);
		height: var(--tap);
		border: 0;
		border-radius: var(--radius-pill);
		background: var(--tint);
		color: var(--accent-text);
		cursor: pointer;
	}
	.none {
		margin: 0;
		padding: var(--space-4);
		color: var(--text-secondary);
	}
	.fine {
		display: flex;
		gap: var(--space-2);
		margin: 0 var(--space-1);
		color: var(--text-secondary);
		font-size: var(--text-footnote);
		line-height: 1.4;
	}
	.fine :global(svg) {
		flex: none;
		margin-top: 1px;
	}
	.plain {
		display: block;
	}
</style>
