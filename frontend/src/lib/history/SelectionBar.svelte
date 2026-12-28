<script lang="ts">
	import { onMount } from 'svelte';
	import { BATCH_MAX } from '#lib/api/client.ts';
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatDecimals, regionLocale } from '#lib/number.ts';
	import { settlePages } from '#lib/motion/index.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { desktop, Icon } from '#lib/ui/index.ts';
	import { batch } from './batch.svelte.ts';
	import { progressText } from './report.ts';
	import { nouns } from './entry.ts';
	import { stopHistory } from './history.svelte.ts';
	import { selection } from './selection.svelte.ts';
	import { sumsOf } from './selection.ts';
	import { formatLitres } from './stops.ts';

	/**
	 * What is ticked, and what can be done with it. A toolbar: one tab stop, the arrow keys inside. On the desktop it lies
	 * over the page and ends the selection; on the phone it takes the place of the tab bar, and "Done" is at the top.
	 */
	interface Props {
		/** The vehicle's. */
		currency: string;
		/** Else the bar says why there is only the export. */
		writable: boolean;
		/** The reason is the archive, not the role. */
		archived: boolean;
		offline: boolean;
		onstation: () => void;
		oncsv: () => void;
		ondelete: () => void;
		onend: () => void;
		/** The bar itself, for its movement. */
		box?: HTMLElement;
	}

	let {
		currency,
		writable,
		archived,
		offline,
		onstation,
		oncsv,
		ondelete,
		onend,
		box = $bindable()
	}: Props = $props();

	const phone = $derived(!desktop.current);

	// It is fixed to the window, which a page on its way would not let it be.
	onMount(settlePages);

	const sums = $derived(sumsOf(selection.entries, currency));
	const count = $derived(String(sums.count));
	const busy = $derived(batch.running !== null);
	const text = $derived.by(() => {
		const running = batch.running;
		// One part is over at once; a number that stands still says nothing.
		if (running && running.action !== 'restore' && running.total > BATCH_MAX && !batch.question)
			return progressText(running.action, running.count, running.total);
		const converted = new Intl.ListFormat(regionLocale(), { type: 'conjunction' }).format(
			sums.converted
		);
		return [
			sums.costs < sums.count && `${formatLitres(sums.litres)} ${m.unit_litre()}`,
			`${formatDecimals(sums.paid, currencyDecimals(currency))} ${currency}`,
			converted && m.select_converted({ currencies: converted })
		]
			.filter(Boolean)
			.join(' · ');
	});

	let toolbar = $state<HTMLElement>();
	/** The button that Tab reaches. */
	let at = $state(0);
	const buttons = () => [...(toolbar?.querySelectorAll<HTMLButtonElement>('button') ?? [])];
	// The phone has the number right above the buttons, and no room for it on them.
	const actions = $derived.by(() => {
		const station = {
			icon: 'pin',
			text: phone ? m.station_set_title() : m.select_station({ count }),
			run: onstation
		} as const;
		const csv = {
			icon: 'share',
			text: phone ? m.select_export() : m.select_csv({ count }),
			run: oncsv
		} as const;
		const remove = {
			icon: 'trash',
			text: phone ? m.select_remove() : m.select_delete({ count }),
			run: ondelete
		} as const;
		const end = { icon: 'close', text: m.select_end(), run: onend } as const;
		return [
			...(offline || sums.count === 0
				? []
				: writable
					? // A cost has no station.
						[...(sums.costs > 0 ? [] : [station]), csv, remove]
					: [csv]),
			...(phone ? [] : [end])
		];
	});
	const reached = $derived(Math.max(0, Math.min(at, actions.length - 1)));

	function keys(event: KeyboardEvent) {
		if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
		const last = actions.length - 1;
		const to = {
			ArrowRight: reached === last ? 0 : reached + 1,
			ArrowLeft: reached === 0 ? last : reached - 1,
			Home: 0,
			End: last
		}[event.key];
		if (to === undefined) return;
		event.preventDefault();
		at = to;
		buttons()[to]?.focus();
	}

	/** The end of the page and the messages keep clear of the bar, however many lines it has. */
	function room(bar: HTMLElement) {
		const root = document.documentElement;
		const size = new ResizeObserver(() =>
			root.style.setProperty('--bar-room', `${bar.offsetHeight + 12}px`)
		);
		size.observe(bar);
		return () => {
			size.disconnect();
			root.style.removeProperty('--bar-room');
		};
	}
</script>

<div class={['glass glass-footer bar', { phone }]} bind:this={box} {@attach room}>
	{#if sums.count > 0}
		<div class="sums">
			<p class="count">{m.select_count({ count })}</p>
			<p class="text">{text}</p>
		</div>
	{:else if !offline}
		<p class="count">{m.select_tap(nouns(stopHistory.mixed))}</p>
	{/if}
	{#if offline || (!writable && sums.count > 0)}
		<p class="reason" id="selection-reason">
			<Icon name={offline ? 'cloud-off' : 'lock'} size={18} weight={2.2} />
			<span>
				{offline ? m.select_no_connection() : archived ? m.select_archived() : m.select_read_only()}
			</span>
		</p>
	{/if}
	{#if actions.length > 0}
		<!-- The keys are for the buttons inside, one of which always has the focus. -->
		<!-- svelte-ignore a11y_interactive_supports_focus -->
		<div
			class="buttons"
			role="toolbar"
			aria-label={m.select_bar()}
			aria-describedby={offline || !writable ? 'selection-reason' : undefined}
			bind:this={toolbar}
			onkeydown={keys}
		>
			{#each actions as { icon, text: name, run }, index (icon)}
				<button
					type="button"
					tabindex={index === reached ? 0 : -1}
					aria-disabled={busy}
					onfocus={() => (at = index)}
					onclick={() => {
						if (!busy) run();
					}}
				>
					<Icon name={icon} size={20} weight={2.2} />
					<span class={{ 'visually-hidden': icon === 'close' }}>{name}</span>
					{#if icon === 'close'}<kbd aria-hidden="true">Esc</kbd>{/if}
				</button>
			{/each}
		</div>
	{/if}
</div>

<style>
	.bar {
		--focus: var(--on-hero);
		container-type: inline-size;
		position: fixed;
		inset: auto calc(var(--sheet-room) + var(--page-side)) 1.25rem
			calc(var(--nav-width) + var(--page-side));
		z-index: 9;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: flex-end;
		gap: var(--space-2) var(--space-4);
		max-width: 70rem;
		margin-inline: auto;
		padding: 0.75rem 0.875rem 0.75rem 1.25rem;
		border: 1px solid var(--edge-footer);
		border-radius: 1.375rem;
		color: var(--on-hero);
		box-shadow: var(--shadow-footer);
	}
	.sums {
		flex: 1 1 13rem;
		min-width: 0;
		font-variant-numeric: tabular-nums;
		overflow-wrap: anywhere;
	}
	.count {
		font-weight: 700;
	}
	.text {
		color: var(--on-hero-secondary);
		font-size: var(--text-callout);
	}
	.reason {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-width: 0;
		font-size: var(--text-callout);
		font-weight: 600;
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	button {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-width: var(--tap);
		min-height: var(--tap);
		padding: 0 0.875rem;
		border: 1px solid var(--hero-edge);
		border-radius: var(--radius-button);
		background: transparent;
		color: inherit;
		font-size: var(--text-callout);
		font-weight: 700;
		cursor: pointer;
	}
	button:hover {
		background: var(--hero-slot);
	}
	button[aria-disabled='true'] {
		opacity: 0.5;
		cursor: not-allowed;
	}
	kbd {
		padding: 0.125rem 0.375rem;
		border-radius: 0.375rem;
		background: var(--hero-slot);
		font: inherit;
		font-size: var(--text-caption);
	}
	/* In place of the tab bar: to the window's edges, and the actions share one line. */
	.phone {
		inset: auto 0 0;
		z-index: 10;
		flex-direction: column;
		flex-wrap: nowrap;
		align-items: stretch;
		max-width: none;
		padding: var(--space-3) max(var(--space-4), var(--safe-right))
			max(var(--space-3), var(--safe-bottom)) max(var(--space-4), var(--safe-left));
		border-width: 1px 0 0;
		border-radius: var(--radius-tabbar) var(--radius-tabbar) 0 0;
	}
	.phone > * {
		width: 100%;
		max-width: var(--content-max);
		margin-inline: auto;
	}
	.phone .sums {
		flex: none;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 var(--space-3);
	}
	.phone > .count {
		padding-block: var(--space-3);
		text-align: center;
	}
	.phone .buttons {
		flex-wrap: nowrap;
	}
	.phone button {
		flex: 1 1 0;
		flex-direction: column;
		justify-content: center;
		gap: 0.125rem;
		padding: var(--space-1);
		font-size: var(--text-footnote);
		line-height: 1.2;
		-webkit-tap-highlight-color: transparent;
	}
	/* Very large text on a narrow phone: the icons stay, the names are for screen readers (as in the tab bar). */
	@container (max-width: 17rem) {
		.phone button span {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
			white-space: nowrap;
		}
	}
	/* Beside a sheet in a narrow window all buttons stay on one line. */
	@container (max-width: 40rem) {
		kbd {
			display: none;
		}
	}
</style>
